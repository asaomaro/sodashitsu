use super::{Actor, Broker, Error, Records, Result, project_read::ProjectAccess};
use crate::runtime::files::{self as local, Failure as FileFailure};
use crate::runtime::lifecycle::Status;
use sodashitsu_persist::{
    Kind as PersistKind,
    operation::{Operation as OwnedOperation, Outcome},
};
use sodashitsu_tasks::machine_operator::project_edit::{Operation, Reply, Request};
use sodashitsu_workspace_files::{
    self as files, Effect, FilePath, ScopedReadTicket, State, Text, Version, WriteStatus,
};
use std::{
    path::Path,
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};
use tokio::runtime::Handle;

const EDITS_PER_REQUEST: usize = 16;
const EDITS_TOTAL: usize = 128;
const WRITE_TIMEOUT: Duration = Duration::from_secs(8);

pub(in crate::runtime::tasks::operator) struct Document {
    issued_at: u64,
    original: Version,
    ticket: Option<ScopedReadTicket>,
    submitted: Option<Version>,
    status: WriteStatus,
}

impl Broker {
    #[cfg(test)]
    pub(in crate::runtime) fn pause_next_edit_response(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (entered, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = tokio::sync::oneshot::channel();
        let previous = self
            .operator_edit_response_pause
            .lock()
            .unwrap()
            .replace(super::super::super::tests::EditResponsePause { entered, release });
        assert!(previous.is_none());
        (observed, resume)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_next_edit_permission(
        &self,
        stage: State,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = std::sync::mpsc::channel();
        assert!(matches!(stage, State::Writing | State::Committed));
        let previous = self
            .operator_edit_permission_pause
            .lock()
            .unwrap()
            .replace((
                stage,
                super::super::super::tests::OperatorPause { entered, release },
            ));
        assert!(previous.is_none());
        (observed, resume)
    }

    pub(in crate::runtime) async fn machine_operator_edit(
        self: &Arc<Self>,
        actor: &Actor,
        request: &Request,
    ) -> Result<Reply> {
        let requested_at = Instant::now();
        let scope = request.scope;
        let mut access = self.project_file_access(
            actor,
            scope.workspace_id,
            scope.request_id,
            scope.run_id,
            &request.claim,
        )?;
        match &request.operation {
            Operation::Read { read_id, path } => {
                let read_id = *read_id;
                let path = path.clone();
                let input_path = path.clone();
                self.observe_and_publish_operator_file(
                    access,
                    Duration::ZERO,
                    move |context, root, project| {
                        files::read_scoped_bounded(
                            context,
                            root,
                            project,
                            &input_path,
                            files::limits::TEXT_BYTES,
                        )
                    },
                    move |broker, access, records, canonical_root, observation| {
                        let version = observation.ticket.version().clone();
                        let document_id = if observation.ticket.writable()
                            && !files::managed_edit_path(canonical_root)
                        {
                            let id = new_document_id()?;
                            reserve_document(records, access)?;
                            access
                                .current_record(broker, records)?
                                .edits
                                .push_back(Document {
                                    issued_at: broker.now(),
                                    original: version.clone(),
                                    ticket: Some(observation.ticket),
                                    submitted: None,
                                    status: pending_status(id, &path, State::Idle)?,
                                });
                            Some(id)
                        } else {
                            None
                        };
                        Ok(Reply::Read {
                            scope,
                            read_id,
                            path,
                            text: observation.text,
                            version,
                            document_id,
                        })
                    },
                )
                .await
            }
            Operation::Status { document_id, path } => {
                let document_id = *document_id;
                let path = path.clone();
                self.in_project_file_access(
                    access,
                    |_, _| Ok(()),
                    move |broker, access, records, _| {
                        let doc = document(broker, access, records, document_id, &path)?;
                        Ok(Reply::Status {
                            scope,
                            status: doc.status.clone(),
                        })
                    },
                )
                .await
            }
            Operation::Save {
                document_id,
                path,
                version,
                text,
            } => {
                if files::managed_edit_path(Path::new(&access.check.target.binding.project))
                    || files::managed_edit_path(Path::new(path.as_str()))
                {
                    return Err(Error::InvalidInput);
                }
                let document_id = *document_id;
                let path = path.clone();
                let original = version.clone();
                let text = text.clone();
                let submitted = Version::of(text.as_str().as_bytes());
                access.deadline = requested_at + WRITE_TIMEOUT;
                let owner = self.clone();
                let runtime = Handle::current();
                let result = self
                    .in_project_file_access(
                        access,
                        |_, _| Ok(()),
                        move |broker, access, records, canonical_root| {
                            if files::managed_edit_path(canonical_root) {
                                return Err(Error::InvalidInput);
                            }
                            let doc = document(broker, access, records, document_id, &path)?;
                            if doc.original != original {
                                return Err(Error::Conflict);
                            }
                            if let Some(previous) = &doc.submitted {
                                if previous != &submitted {
                                    return Err(Error::Conflict);
                                }
                                return Ok(Reply::Status {
                                    scope,
                                    status: doc.status.clone(),
                                });
                            }
                            let status = pending_status(document_id, &path, State::Queued)?;
                            let ticket = doc.ticket.as_ref().ok_or(Error::Internal)?.clone();
                            let _entered = runtime.enter();
                            let worker = owner.start_operator_edit(
                                access.clone(),
                                document_id,
                                path.clone(),
                                ticket,
                                text,
                            )?;
                            doc.ticket = None;
                            doc.submitted = Some(submitted);
                            doc.status = status.clone();
                            runtime.spawn(async move {
                                owner.settle_operator_edit(worker, document_id, &path).await;
                            });
                            Ok(Reply::Status { scope, status })
                        },
                    )
                    .await;
                #[cfg(test)]
                if result.is_ok() {
                    let pause = self.operator_edit_response_pause.lock().unwrap().take();
                    if let Some(pause) = pause {
                        let _ = pause.entered.send(());
                        let _ = pause.release.await;
                    }
                }
                result
            }
        }
    }

    fn start_operator_edit(
        self: &Arc<Self>,
        access: ProjectAccess,
        id: files::Id,
        path: FilePath,
        ticket: ScopedReadTicket,
        text: Text,
    ) -> Result<RunningEdit> {
        let remaining = access.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero()
            || self.operator_io.closing.load(Ordering::Acquire)
            || self.clients.status() != Status::Running
        {
            return Err(Error::Unavailable);
        }
        let writer = self
            .files
            .workspace_write
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let slot = Arc::new(
            self.operator_io
                .slots
                .clone()
                .try_acquire_owned()
                .map_err(|_| Error::Busy)?,
        );
        let owned_slot = slot.clone();
        let owner = self.clone();
        let worker_access = access.clone();
        let operation = self
            .operator_io
            .pool
            .start(remaining, move |context| {
                let _slot = owned_slot;
                let _writer = writer;
                let saved = (|| {
                    owner.advance_edit(&worker_access, id, &path, State::Queued, State::Writing)?;
                    files::save_scoped(context, &ticket, &text, || {
                        #[cfg(test)]
                        let after_permission = {
                            let pause = owner.operator_edit_permission_pause.lock().unwrap().take();
                            match pause {
                                Some((State::Writing, pause)) => {
                                    pause.wait();
                                    None
                                }
                                other => other.map(|(_, pause)| pause),
                            }
                        };
                        owner.advance_edit(
                            &worker_access,
                            id,
                            &path,
                            State::Writing,
                            State::Committed,
                        )?;
                        #[cfg(test)]
                        if let Some(pause) = after_permission {
                            pause.wait();
                        }
                        Ok(())
                    })
                })();
                if saved == Err(files::Error::Stale) {
                    let observed = std::slice::from_ref(&worker_access.check);
                    if owner.retire_observed_projects(observed, None).is_err() {
                        owner.clients.fault();
                    }
                }
                Ok(saved)
            })
            .map_err(|error| match error.kind {
                PersistKind::PoolFull => Error::Busy,
                _ => Error::Unavailable,
            })?;
        Ok(RunningEdit {
            access,
            operation,
            _slot: slot,
        })
    }

    fn advance_edit(
        &self,
        access: &ProjectAccess,
        id: files::Id,
        path: &FilePath,
        before: State,
        after: State,
    ) -> files::Result<()> {
        if Instant::now() >= access.deadline {
            return Err(files::Error::TimedOut);
        }
        self.with_target(&access.check.target, |records| {
            let doc = document(self, access, records, id, path)?;
            if Instant::now() >= access.deadline {
                return Err(Error::Unavailable);
            }
            if *doc.status.state() != before {
                return Err(Error::NotFound);
            }
            doc.status = pending_status(id, path, after)?;
            Ok(())
        })
        .map_err(|error| match error {
            Error::Busy => files::Error::Busy,
            Error::Unavailable => files::Error::TimedOut,
            Error::Unauthorized | Error::Closed | Error::NotFound => files::Error::Cancelled,
            _ => files::Error::Internal,
        })
    }

    async fn settle_operator_edit(&self, edit: RunningEdit, id: files::Id, path: &FilePath) {
        let RunningEdit {
            access,
            operation,
            _slot,
        } = edit;
        let monitor = operation.cancellation();
        let result = match operation.wait().await {
            Outcome::Finished(result) => worker_result(result),
            Outcome::TimedOut(_) => Err(FileFailure::Timeout),
            Outcome::Cancelled(_) => Err(FileFailure::Cancelled),
            Outcome::CommitInProgress(pending) => worker_result(pending.wait().await),
        };
        let actual = monitor.settled().await;
        let outcome = local::settled_write_status(id, path.clone(), result, actual);
        match (outcome, self.records.lock()) {
            (Ok(status), Ok(mut records)) => {
                // A settled effect never reacquires permission. The original record
                // may already be gone, in which case no receipt is published.
                if let Some(record) = records.operators.get_mut(&access.check.id)
                    && access.check.matches(record)
                    && let Some(doc) = record
                        .edits
                        .iter_mut()
                        .find(|doc| doc.status.document_id() == &id)
                    && !doc.status.state().terminal()
                {
                    doc.status = status;
                }
            }
            _ => self.clients.fault(),
        }
    }
}

struct RunningEdit {
    access: ProjectAccess,
    operation: OwnedOperation<files::Result<Version>>,
    _slot: Arc<tokio::sync::OwnedSemaphorePermit>,
}

fn worker_result(
    result: sodashitsu_persist::Result<files::Result<Version>>,
) -> std::result::Result<Version, FileFailure> {
    result
        .map_err(|error| match error.kind {
            PersistKind::TimedOut => FileFailure::Timeout,
            PersistKind::Cancelled => FileFailure::Cancelled,
            PersistKind::WorkerPanic | PersistKind::WorkerLost => FileFailure::Internal,
            _ => FileFailure::Io,
        })?
        .map_err(local::core_error)
}

fn new_document_id() -> Result<files::Id> {
    let id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
    files::Id::parse(&id.to_string()).map_err(|_| Error::Internal)
}

fn pending_status(id: files::Id, path: &FilePath, state: State) -> Result<WriteStatus> {
    WriteStatus::new(id, path.clone(), state, Effect::None, false, None, None)
        .map_err(|_| Error::Internal)
}

fn document<'a>(
    broker: &Broker,
    access: &ProjectAccess,
    records: &'a mut Records,
    id: files::Id,
    path: &FilePath,
) -> Result<&'a mut Document> {
    access
        .current_record(broker, records)?
        .edits
        .iter_mut()
        .find(|doc| doc.status.document_id() == &id && doc.status.path() == path)
        .ok_or(Error::NotFound)
}

fn reserve_document(records: &mut Records, access: &ProjectAccess) -> Result<()> {
    let row = records
        .operators
        .get_mut(&access.check.id)
        .ok_or(Error::NotFound)?;
    if row.edits.len() >= EDITS_PER_REQUEST {
        let oldest = row
            .edits
            .iter()
            .position(|doc| doc.status.state().terminal())
            .ok_or(Error::Busy)?;
        row.edits.remove(oldest);
    }
    if records
        .operators
        .values()
        .map(|row| row.edits.len())
        .sum::<usize>()
        < EDITS_TOTAL
    {
        return Ok(());
    }
    let (row, index, _) = records
        .operators
        .iter()
        .flat_map(|(row, record)| {
            record
                .edits
                .iter()
                .enumerate()
                .filter(|(_, doc)| doc.status.state().terminal())
                .map(move |(index, doc)| (*row, index, doc.issued_at))
        })
        .min_by_key(|(_, _, issued_at)| *issued_at)
        .ok_or(Error::Busy)?;
    records
        .operators
        .get_mut(&row)
        .ok_or(Error::Internal)?
        .edits
        .remove(index);
    Ok(())
}
