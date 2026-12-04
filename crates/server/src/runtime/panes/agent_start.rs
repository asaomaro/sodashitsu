//! One reserved, two-stage launch into a current local shell.
use super::super::{Hub, queue_error};
use super::{Job, Result, State, owner::BindingRun};
use crate::runtime::{Error, agents, caller::CallerGrant, lifecycle::ConnectionGrant};
use sodashitsu_agent_observation::Request as Observation;
use sodashitsu_protocol::{
    agent_keys::Outcome,
    agent_start::{self, Stage},
};
use sodashitsu_pty::{InputGate, InputWrite, ObservationProbe, ProcessDirectory, ProcessImage};
use sodashitsu_tasks::{Cancellation, InitialLaunch};
use std::{
    ffi::OsString,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::{Semaphore, oneshot};

static WORKERS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(4)));

#[derive(Clone, Copy)]
struct Receipt {
    possible: bool,
    expected: Option<usize>,
    result: Option<Outcome>,
}
impl Default for Receipt {
    fn default() -> Self {
        Self {
            possible: false,
            expected: None,
            result: None,
        }
    }
}
#[derive(Default)]
pub(in crate::runtime) struct Receipts(Mutex<[Receipt; 2]>);
impl Receipts {
    pub(in crate::runtime) fn possible(&self, phase: usize, expected: usize) {
        if let Ok(mut state) = self.0.lock() {
            state[phase].possible = true;
            state[phase].expected = Some(expected);
        }
    }
    pub(in crate::runtime::panes) fn rejected(&self, phase: usize) {
        if let Ok(mut state) = self.0.lock() {
            state[phase] = Receipt::default();
        }
    }
    pub(in crate::runtime) fn finish(&self, phase: usize, result: Outcome) {
        if let Ok(mut state) = self.0.lock() {
            state[phase].result = Some(result);
        }
    }
    pub(in crate::runtime) fn snapshot(&self) -> (Stage, Stage) {
        let state = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let stage = |v: Receipt| Stage {
            expected_bytes: v.expected,
            write: v.result.unwrap_or(if v.possible {
                Outcome::Unknown
            } else {
                Outcome::Unwritten
            }),
        };
        (stage(state[0]), stage(state[1]))
    }
}

pub(in crate::runtime::panes) struct Reservation {
    target: agent_start::Target,
    binding: super::super::BindingScope,
    grant: ConnectionGrant,
    master: Arc<InputGate>,
    deadline: Instant,
    reply: oneshot::Sender<Result<(BindingRun, ObservationProbe, u64)>>,
}
impl State {
    pub(in crate::runtime::panes) fn agent_start(&mut self, input: Reservation) {
        let valid = input.grant.check().is_ok()
            && !input.reply.is_closed()
            && Instant::now() < input.deadline
            && input.master.is_current()
            && input.binding.check_run().is_ok();
        if !valid {
            let _ = input.reply.send(Err(Error::Conflict));
            return;
        }
        let Some(slot) = self
            .slots
            .get_mut(&input.target.pane_id)
            .filter(|s| s.active_run(input.target.run_id))
        else {
            let _ = input.reply.send(Err(Error::Conflict));
            return;
        };
        if slot
            .active_prompt
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .is_some_and(|g| g.is_current())
        {
            let _ = input.reply.send(Err(Error::Busy));
            return;
        }
        let Some(owner) = slot.handle.as_ref() else {
            let _ = input.reply.send(Err(Error::Conflict));
            return;
        };
        let run = owner.binding_run();
        let generation = run.manual_input_generation();
        let probe = owner.directory_probe();
        slot.active_prompt = Some(Arc::downgrade(&input.master));
        let _ = input.reply.send(Ok((run, probe, generation)));
    }
}

pub(in crate::runtime::panes) struct Proof {
    pub(in crate::runtime::panes) binding: super::super::BindingScope,
    pub(in crate::runtime::panes) grant: ConnectionGrant,
    pub(in crate::runtime::panes) master: Arc<InputGate>,
    pub(in crate::runtime::panes) run: BindingRun,
    pub(in crate::runtime::panes) generation: u64,
    pub(in crate::runtime::panes) probe: ObservationProbe,
    pub(in crate::runtime::panes) deadline: Instant,
    directory: ProcessDirectory,
    image: ProcessImage,
    launcher: InitialLaunch,
    search: OsString,
}
impl Proof {
    pub(in crate::runtime::panes) fn current<T>(&self, action: impl FnOnce() -> T) -> Option<T> {
        self.binding
            .publish_run(&self.grant, None, || {
                Ok(self
                    .master
                    .while_current(|| {
                        (Instant::now() < self.deadline
                            && self.generation == self.run.manual_input_generation()
                            && self.probe.has_root_foreground())
                        .then(action)
                    })
                    .flatten())
            })
            .ok()
            .flatten()
    }
    pub(in crate::runtime::panes) async fn prepare(self: Arc<Self>) -> Option<Instant> {
        let permit = WORKERS.clone().try_acquire_owned().ok()?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let checked = Instant::now();
            let (dir, image) = self.probe.root_shell_evidence(self.deadline).ok()?;
            if !dir.same_directory(&self.directory) || !image.same_image(&self.image) {
                return None;
            }
            let budget = self.deadline.checked_duration_since(Instant::now())?;
            let cancel = Cancellation::new(budget).ok()?;
            self.launcher.revalidate(&self.search, &cancel).ok()?;
            Some(checked)
        })
        .await
        .ok()
        .flatten()
    }
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}
async fn initial(
    probe: ObservationProbe,
    engine: sodashitsu_protocol::agent_kind::AgentKind,
    argv: Vec<String>,
    search: OsString,
    deadline: Instant,
) -> Option<(
    ProcessDirectory,
    ProcessImage,
    InitialLaunch,
    OsString,
    Vec<u8>,
)> {
    let permit = WORKERS.clone().try_acquire_owned().ok()?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let (directory, image) = probe.root_shell_evidence(deadline).ok()?;
        let cancel = Cancellation::new(deadline.checked_duration_since(Instant::now())?).ok()?;
        let launcher =
            InitialLaunch::interactive(directory.path(), engine, &search, &cancel).ok()?;
        let program = launcher.program().to_str()?;
        if !launcher.program().is_absolute() || program.chars().any(char::is_control) {
            return None;
        }
        let mut line = quote(program);
        for arg in argv {
            line.push(' ');
            line.push_str(&quote(&arg));
        }
        if line.len() > agent_start::MAX_LINE_BYTES {
            return None;
        }
        Some((directory, image, launcher, search, line.into_bytes()))
    })
    .await
    .ok()
    .flatten()
}

struct NameAttempt {
    context: Arc<agents::Context>,
    operation_id: uuid::Uuid,
}
impl Drop for NameAttempt {
    fn drop(&mut self) {
        self.context.names.start_cancel_unwritten(self.operation_id);
    }
}

impl Hub {
    pub(in crate::runtime) async fn agent_start(
        &self,
        grant: ConnectionGrant,
        caller: CallerGrant,
        request: agent_start::Request,
        search: OsString,
        master: Arc<InputGate>,
        deadline: Instant,
        receipts: Arc<Receipts>,
        named: Option<(uuid::Uuid, Instant)>,
    ) -> Result<()> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        grant.check_session(&caller.session())?;
        let target = request.target;
        let observation = Observation::new(target.workspace_id, target.pane_id, target.run_id)
            .map_err(|_| Error::InvalidInput)?;
        let bound = self
            .agents
            .bind(caller, observation)
            .map_err(super::agent_keys::observation_error)?;
        let binding = self
            .binding_scope(bound)
            .await
            .map_err(super::agent_keys::observation_error)?;
        let _name_attempt = if let Some((operation_id, name_deadline)) = named {
            let initial = request.initial_name.ok_or(Error::InvalidInput)?;
            self.agents.names.prune_expired_starts();
            self.agents.names.prune_closed();
            let record = agents::StartReservation {
                operation_id,
                name: initial.name,
                target,
                kind: request.engine.into(),
                deadline: name_deadline,
                grant: agents::StartGrant::Connection(grant.clone()),
                run: Some(binding.run().clone()),
                state: agents::StartState::Reserved,
            };
            binding
                .publish_run(&grant, None, || self.agents.names.reserve_start(&record))
                .map_err(|error| {
                    if error == agents::Failure::Busy {
                        Error::NameConflict
                    } else {
                        super::agent_keys::observation_error(error)
                    }
                })?;
            Some(NameAttempt {
                context: self.agents.clone(),
                operation_id,
            })
        } else {
            None
        };
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::AgentStart(Reservation {
                target,
                binding: binding.clone(),
                grant: grant.clone(),
                master: master.clone(),
                deadline,
                reply,
            }))
            .map_err(queue_error)?;
        let (run, probe, generation) = receive.await.map_err(|_| Error::Closed)??;
        let Some((directory, image, launcher, search, line)) = initial(
            probe.clone(),
            request.engine,
            request.argv,
            search,
            deadline,
        )
        .await
        else {
            return Ok(());
        };
        let proof = Arc::new(Proof {
            binding,
            grant,
            master,
            run: run.clone(),
            generation,
            probe: probe.clone(),
            deadline,
            directory,
            image,
            launcher,
            search,
        });
        let sequence = match probe.output_sequence() {
            Ok(v) => v,
            Err(_) => return Ok(()),
        };
        let first = run
            .start_input(proof.clone(), sequence, vec![3], 0, receipts.clone())
            .await;
        if !matches!(first, Some(Outcome::Written { bytes: 1 })) {
            return Ok(());
        }
        let started = Instant::now();
        let mut sequence = 0;
        let mut quiet = started;
        while Instant::now() < deadline {
            if proof.current(|| ()).is_none() {
                return Ok(());
            }
            if let Ok(now) = probe.output_sequence() {
                if now != sequence {
                    sequence = now;
                    quiet = Instant::now();
                }
                if started.elapsed() >= Duration::from_millis(200)
                    && quiet.elapsed() >= Duration::from_millis(200)
                {
                    if proof.clone().prepare().await.is_none() {
                        return Ok(());
                    }
                    if probe.output_sequence() == Ok(sequence) {
                        let result = run.start_input(proof, sequence, line, 1, receipts).await;
                        if matches!(result, Some(Outcome::Written { .. }))
                            && let Some((operation_id, _)) = named
                        {
                            self.agents
                                .names
                                .start_written(operation_id, Instant::now());
                        }
                        return Ok(());
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shell_start_receipts_keep_first_across_second_stage_timeout() {
        let receipts = Receipts::default();
        receipts.possible(0, 1);
        receipts.finish(0, Outcome::Written { bytes: 1 });
        let (interrupt, command) = receipts.snapshot();
        assert_eq!(interrupt.write, Outcome::Written { bytes: 1 });
        assert_eq!(command.write, Outcome::Unwritten);
        assert_eq!(command.expected_bytes, None);
        receipts.possible(1, 17);
        let (interrupt, command) = receipts.snapshot();
        assert_eq!(interrupt.write, Outcome::Written { bytes: 1 });
        assert_eq!(command.write, Outcome::Unknown);
        assert_eq!(command.expected_bytes, Some(17));
        receipts.finish(1, Outcome::Partial { bytes: 3 });
        assert_eq!(receipts.snapshot().1.write, Outcome::Partial { bytes: 3 });
    }
    #[test]
    fn shell_start_quotes_each_argument() {
        assert_eq!(quote(""), "''");
        assert_eq!(quote("a'b $x"), "'a'\\''b $x'");
    }
}
