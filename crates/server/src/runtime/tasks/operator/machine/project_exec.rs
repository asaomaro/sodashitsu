use super::{Actor, Broker, Error, Id, Records, Result, project_read::ProjectAccess};
use crate::runtime::{lifecycle::Status, project_exec as local};
use sha2::{Digest, Sha256};
use sodashitsu_persist::{Kind as PersistKind, operation::Cancellation};
use sodashitsu_tasks::machine_operator::{project_exec as wire, project_read};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const IDS_PER_REQUEST: usize = 16;
const DETAILS_TOTAL: usize = 16;
const ACTIVE: usize = 2;
const PROJECT_CHECK_INTERVAL: Duration = Duration::from_millis(500);
const PROJECT_PROOF_MAX_AGE: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    request: Id,
    exec: Id,
}

pub(in crate::runtime::tasks) struct Jobs {
    executor: local::Executor,
    live: Mutex<Live>,
    #[cfg(test)]
    before_launch: Mutex<Option<super::super::super::tests::OperatorPause>>,
    #[cfg(test)]
    before_publication: Mutex<Option<super::super::super::tests::EditResponsePause>>,
}

#[derive(Default)]
struct Live {
    closed: bool,
    jobs: BTreeMap<Key, Cancellation>,
}

impl Jobs {
    pub(in crate::runtime::tasks) fn new(path: OsString, home: PathBuf) -> Self {
        Self {
            executor: local::Executor::new(path, home),
            live: Mutex::new(Live::default()),
            #[cfg(test)]
            before_launch: Mutex::new(None),
            #[cfg(test)]
            before_publication: Mutex::new(None),
        }
    }

    #[cfg(test)]
    pub(in crate::runtime::tasks) fn pause_before_launch(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = std::sync::mpsc::channel();
        let previous = self
            .before_launch
            .lock()
            .unwrap()
            .replace(super::super::super::tests::OperatorPause { entered, release });
        assert!(previous.is_none());
        (observed, resume)
    }

    #[cfg(test)]
    pub(in crate::runtime::tasks) fn active_for_test(&self) -> usize {
        self.live.lock().unwrap().jobs.len()
    }

    fn start(&self, key: Key, request: local::Request) -> Result<local::Execution> {
        let mut live = self.live.lock().map_err(|_| Error::Internal)?;
        if live.closed {
            return Err(Error::Closed);
        }
        if live.jobs.len() >= ACTIVE {
            return Err(Error::Busy);
        }
        if live.jobs.contains_key(&key) {
            return Err(Error::Conflict);
        }
        let execution = self.executor.start(request).map_err(|error| match error {
            local::Failure::Pool(error) if error.kind == PersistKind::PoolFull => Error::Busy,
            local::Failure::InvalidTimeout => Error::InvalidInput,
            _ => Error::Unavailable,
        })?;
        live.jobs.insert(key, execution.control());
        Ok(execution)
    }

    fn finished(&self, key: Key) -> Result<()> {
        self.live
            .lock()
            .map_err(|_| Error::Internal)?
            .jobs
            .remove(&key);
        Ok(())
    }

    pub(in crate::runtime::tasks) async fn drain(&self) -> Result<()> {
        let active = {
            let mut live = self.live.lock().map_err(|_| Error::ShutdownIncomplete)?;
            live.closed = true;
            live.jobs.values().cloned().collect::<Vec<_>>()
        };
        for job in &active {
            job.cancel();
        }
        for job in active {
            job.settled().await;
        }
        if !self.executor.cleanup_confirmed() {
            return Err(Error::ShutdownIncomplete);
        }
        Ok(())
    }
}

pub(in crate::runtime::tasks::operator) struct Entry {
    id: Id,
    digest: [u8; 32],
    state: EntryState,
}

enum EntryState {
    Executing(StopOnDrop),
    Finished {
        order: u64,
        detail: Arc<wire::State>,
    },
    Expired,
}

struct StopOnDrop(Cancellation);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

impl Entry {
    fn status(&self) -> Arc<wire::State> {
        match &self.state {
            EntryState::Executing(_) => Arc::new(wire::State::Accepted),
            EntryState::Finished { detail, .. } => detail.clone(),
            EntryState::Expired => Arc::new(wire::State::ResultExpired),
        }
    }

    fn stop(&self) {
        if let EntryState::Executing(control) = &self.state {
            control.0.cancel();
        }
    }
}

enum RequestAction {
    Start {
        script: wire::CommandText,
        directory: sodashitsu_workspace_files::RelativePath,
        timeout: wire::Timeout,
    },
    Status,
    Cancel,
}

impl Broker {
    #[cfg(test)]
    pub(in crate::runtime) fn pause_next_exec_publication(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (entered, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = tokio::sync::oneshot::channel();
        let previous = self
            .operator_exec
            .before_publication
            .lock()
            .unwrap()
            .replace(super::super::super::tests::EditResponsePause { entered, release });
        assert!(previous.is_none());
        (observed, resume)
    }

    #[cfg(test)]
    pub(in crate::runtime::tasks) fn hold_operator_project_io_for_exec_test(
        &self,
    ) -> tokio::sync::OwnedSemaphorePermit {
        self.operator_io
            .slots
            .clone()
            .try_acquire_many_owned(2)
            .unwrap()
    }

    pub(in crate::runtime) async fn machine_operator_exec(
        self: &Arc<Self>,
        actor: &Actor,
        request: &wire::Request,
    ) -> Result<wire::Reply> {
        let scope = request.scope;
        let access = self.project_file_access(
            actor,
            scope.workspace_id,
            scope.request_id,
            scope.run_id,
            &request.claim,
        )?;
        let key = Key {
            request: scope.request_id,
            exec: request.exec_id,
        };
        let action = match &request.operation {
            wire::Operation::Start {
                command,
                directory,
                timeout,
            } => RequestAction::Start {
                script: command.clone(),
                directory: directory.clone(),
                timeout: *timeout,
            },
            wire::Operation::Status => RequestAction::Status,
            wire::Operation::Cancel => RequestAction::Cancel,
        };
        let owner = self.clone();
        let runtime = tokio::runtime::Handle::current();
        let state = self
            .in_project_file_access(
                access,
                |_, _| Ok(()),
                move |broker, access, records, _| {
                    let record = access.current_record(broker, records)?;
                    let known = record.executions.iter().find(|entry| entry.id == key.exec);
                    let RequestAction::Start {
                        script,
                        directory,
                        timeout,
                    } = action
                    else {
                        let known = known.ok_or(Error::NotFound)?;
                        if matches!(action, RequestAction::Cancel) {
                            known.stop();
                        }
                        return Ok(known.status());
                    };
                    let digest = fingerprint(&script, directory.as_str(), timeout);
                    if let Some(known) = known {
                        return if known.digest == digest {
                            Ok(known.status())
                        } else {
                            Err(Error::Conflict)
                        };
                    }
                    if record.executions.len() >= IDS_PER_REQUEST
                        || broker.clients.status() != Status::Running
                    {
                        return Err(Error::Busy);
                    }
                    let check_owner = Arc::downgrade(&owner);
                    let check = access.clone();
                    let _entered = runtime.enter();
                    let execution = broker.operator_exec.start(
                        key,
                        local::Request {
                            project: PathBuf::from(&access.check.target.binding.project),
                            expected: access.check.project.clone(),
                            directory,
                            script,
                            timeout: timeout.duration(),
                            before_launch: Some(Box::new(move || {
                                let broker = check_owner.upgrade().ok_or(Error::Closed)?;
                                #[cfg(test)]
                                {
                                    let pause =
                                        broker.operator_exec.before_launch.lock().unwrap().take();
                                    if let Some(pause) = pause {
                                        pause.wait();
                                    }
                                }
                                broker.authorized_execution(&check, key)
                            })),
                            #[cfg(test)]
                            before_spawn: None,
                            #[cfg(test)]
                            after_collect: None,
                        },
                    )?;
                    record.executions.push(Entry {
                        id: key.exec,
                        digest,
                        state: EntryState::Executing(StopOnDrop(execution.control())),
                    });
                    let access = access.clone();
                    runtime.spawn(async move {
                        owner.settle_execution(access, key, execution).await;
                    });
                    Ok(Arc::new(wire::State::Accepted))
                },
            )
            .await?;
        Ok(wire::Reply {
            scope,
            exec_id: key.exec,
            result: state.as_ref().clone(),
        })
    }

    pub(in crate::runtime) async fn confirm_operator_exec_reply(
        self: &Arc<Self>,
        actor: &Actor,
        request: &wire::Request,
        deadline: Instant,
    ) -> Result<()> {
        #[cfg(test)]
        {
            let pause = self.operator_exec.before_publication.lock().unwrap().take();
            if let Some(pause) = pause {
                let _ = pause.entered.send(());
                let _ = pause.release.await;
            }
        }
        let scope = request.scope;
        let mut access = self.project_file_access(
            actor,
            scope.workspace_id,
            scope.request_id,
            scope.run_id,
            &request.claim,
        )?;
        access.deadline = access.deadline.min(deadline);
        let exec = request.exec_id;
        self.in_project_file_access(
            access,
            |_, _| Ok(()),
            move |broker, access, records, _| {
                let record = access.current_record(broker, records)?;
                if record.executions.iter().any(|entry| entry.id == exec) {
                    Ok(())
                } else {
                    Err(Error::NotFound)
                }
            },
        )
        .await
    }

    fn authorized_execution(&self, access: &ProjectAccess, key: Key) -> Result<()> {
        self.with_target(&access.check.target, |records| {
            let record = access.current_record(self, records)?;
            if record.executions.iter().any(|entry| {
                entry.id == key.exec && matches!(entry.state, EntryState::Executing(_))
            }) {
                Ok(())
            } else {
                Err(Error::NotFound)
            }
        })
    }

    async fn settle_execution(
        self: Arc<Self>,
        access: ProjectAccess,
        key: Key,
        execution: local::Execution,
    ) {
        let stop = execution.control();
        let mut wait = std::pin::pin!(execution.wait());
        let outcome = tokio::select! {
            biased;
            outcome = &mut wait => outcome,
            () = self.watch_execution(&access, key) => {
                stop.cancel();
                wait.await
            }
        };
        let detail = wire_state(outcome);
        let recorded = self.record_execution(&access, key, detail);
        let released = self.operator_exec.finished(key);
        if recorded.is_err() || released.is_err() {
            self.clients.fault();
        }
    }

    async fn watch_execution(self: &Arc<Self>, access: &ProjectAccess, key: Key) {
        let mut proof_until = Instant::now() + PROJECT_PROOF_MAX_AGE;
        loop {
            let next_probe = (Instant::now() + PROJECT_CHECK_INTERVAL).min(proof_until);
            tokio::time::sleep_until(next_probe.into()).await;
            if Instant::now() >= proof_until {
                return;
            }
            if !matches!(
                self.authorized_execution(access, key),
                Ok(()) | Err(Error::Busy)
            ) {
                return;
            }
            let mut current = access.clone();
            current.deadline = (Instant::now() + project_read::IO_TIMEOUT).min(proof_until);
            let check = self
                .in_project_file_access(current, |_, _| Ok(()), |_, _, _, _| Ok(()))
                .await;
            match check {
                Ok(()) => proof_until = Instant::now() + PROJECT_PROOF_MAX_AGE,
                // A missed probe does not attest the current name or extend
                // the bounded time during which its previous proof is valid.
                Err(Error::Busy | Error::Unavailable) => {}
                Err(_) => return,
            }
        }
    }

    fn record_execution(
        &self,
        access: &ProjectAccess,
        key: Key,
        detail: wire::State,
    ) -> Result<()> {
        let mut records = self.records.lock().map_err(|_| Error::Internal)?;
        let order = records
            .operator_exec_order
            .checked_add(1)
            .ok_or(Error::Internal)?;
        let Ok(record) = access.current_record(self, &mut records) else {
            return Ok(());
        };
        let Some(entry) = record
            .executions
            .iter_mut()
            .find(|entry| entry.id == key.exec)
        else {
            return Ok(());
        };
        if !matches!(entry.state, EntryState::Executing(_)) {
            return Err(Error::Internal);
        }
        entry.state = EntryState::Finished {
            order,
            detail: Arc::new(detail),
        };
        records.operator_exec_order = order;
        expire_oldest(&mut records);
        Ok(())
    }
}

fn fingerprint(script: &wire::CommandText, directory: &str, timeout: wire::Timeout) -> [u8; 32] {
    let mut hash = Sha256::new();
    for part in [script.as_str(), directory] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    hash.update(timeout.duration().as_millis().to_be_bytes());
    hash.finalize().into()
}

fn expire_oldest(records: &mut Records) {
    let mut count = 0;
    let oldest = records
        .operators
        .values_mut()
        .flat_map(|record| &mut record.executions)
        .filter_map(|entry| match entry.state {
            EntryState::Finished { order, .. } => {
                count += 1;
                Some((order, entry))
            }
            _ => None,
        })
        .min_by_key(|(order, _)| *order);
    if count > DETAILS_TOTAL
        && let Some((_, oldest)) = oldest
    {
        oldest.state = EntryState::Expired;
    }
}

fn wire_state(result: std::result::Result<local::Completion, local::Failure>) -> wire::State {
    let completion = match result {
        Ok(completion) => completion,
        Err(local::Failure::Process(local::ProcessFailure::Cleanup)) => {
            return wire::State::CleanupFailed;
        }
        Err(
            local::Failure::Process(
                local::ProcessFailure::Capture | local::ProcessFailure::Context(_),
            )
            | local::Failure::Worker(_),
        ) => return wire::State::CaptureFailed,
        Err(_) => return wire::State::StartFailed,
    };
    let output = wire::Output {
        stdout: completion.stdout.text,
        stderr: completion.stderr.text,
        stdout_truncated: completion.stdout.truncated,
        stderr_truncated: completion.stderr.truncated,
    };
    match completion.termination {
        local::Termination::Exited(code) => {
            u8::try_from(code).map_or(wire::State::CaptureFailed, |code| wire::State::Exited {
                code,
                output,
            })
        }
        local::Termination::Signalled(signal) if (1..=64).contains(&signal) => {
            wire::State::Signalled {
                signal: signal as u8,
                output,
            }
        }
        local::Termination::Signalled(_) => wire::State::CaptureFailed,
        local::Termination::Cancelled => wire::State::Cancelled { output },
        local::Termination::TimedOut => wire::State::TimedOut { output },
    }
}
