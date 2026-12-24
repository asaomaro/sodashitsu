//! Own reads from an authenticated current pane's agent record.
mod account_cost;
pub(in crate::runtime) mod accounts;
#[cfg(target_os = "linux")]
pub(in crate::runtime) mod codex_children;
#[cfg(target_os = "linux")]
pub(in crate::runtime) mod codex_control;
#[cfg(target_os = "linux")]
pub(in crate::runtime) mod codex_selected;
#[cfg(target_os = "linux")]
pub(in crate::runtime) mod cursor_children;
mod history;
mod insights;
#[cfg(target_os = "linux")]
mod muse_metadata;
#[cfg(target_os = "linux")]
pub(in crate::runtime) mod provider_children;

#[cfg(target_os = "linux")]
use super::panes::BindingScope;
use super::{
    agents::{self, Failure, Result},
    lifecycle::{Clients, Status},
};
use sodashitsu_agent_usage::Sources;
use sodashitsu_persist::{
    Kind,
    operation::{Context, Operation, OperationPool, Outcome},
};
use sodashitsu_protocol::{
    agent_conversation::{Cursor, Page},
    agent_report::{ReportedEngine, SessionId, State as Parent},
    agent_usage::{Reading, State},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot, watch};

const CAPACITY: u32 = 2;
const TIME: Duration = Duration::from_secs(4);
pub(super) const REQUEST_BYTES: usize = 1024;

#[cfg(target_os = "linux")]
type RecordRead<T> = Result<(T, BindingScope)>;

pub(super) fn deadline() -> Instant {
    Instant::now() + TIME
}

pub(super) struct Broker {
    clients: Arc<Clients>,
    agents: Arc<agents::Context>,
    sources: Arc<Sources>,
    pool: OperationPool,
    slots: Arc<Semaphore>,
    history: history::Cache,
    accounts: accounts::Cache,
    insights: insights::Reader,
    account_cost: account_cost::Cache,
    #[cfg(target_os = "linux")]
    codex_children: codex_children::Cache,
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) codex_control: Arc<codex_control::Ledger>,
    #[cfg(test)]
    fixture: std::sync::Mutex<Option<Arc<Sources>>>,
    #[cfg(test)]
    test_adoption: std::sync::Mutex<Option<Arc<TestAdoption>>>,
    #[cfg(test)]
    test_publication: std::sync::Mutex<Option<(bool, Arc<TestAdoption>)>>,
    #[cfg(test)]
    test_read: std::sync::Mutex<Option<Arc<TestRead>>>,
}

impl Broker {
    pub(super) fn new(clients: Arc<Clients>, agents: Arc<agents::Context>) -> Arc<Self> {
        Arc::new(Self {
            clients,
            agents,
            sources: Arc::new(Sources::from_environment()),
            pool: OperationPool::new(),
            slots: Arc::new(Semaphore::new(CAPACITY as usize)),
            history: history::Cache::new(),
            accounts: accounts::Cache::new(),
            insights: insights::Reader::new(),
            account_cost: account_cost::Cache::new(),
            #[cfg(target_os = "linux")]
            codex_children: codex_children::Cache::new(),
            #[cfg(target_os = "linux")]
            codex_control: Arc::new(codex_control::Ledger::default()),
            #[cfg(test)]
            fixture: std::sync::Mutex::new(None),
            #[cfg(test)]
            test_adoption: std::sync::Mutex::new(None),
            #[cfg(test)]
            test_publication: std::sync::Mutex::new(None),
            #[cfg(test)]
            test_read: std::sync::Mutex::new(None),
        })
    }

    pub(super) async fn drain(&self) -> super::Result<()> {
        let _all = self
            .slots
            .acquire_many(CAPACITY)
            .await
            .map_err(|_| super::Error::ShutdownIncomplete)?;
        self.slots.close();
        Ok(())
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn read(
        self: &Arc<Self>,
        scope: BindingScope,
        deadline: Instant,
    ) -> Result<Reading> {
        self.read_current(scope, deadline)
            .await
            .map(|(reading, _)| reading)
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn read_current(
        self: &Arc<Self>,
        scope: BindingScope,
        deadline: Instant,
    ) -> RecordRead<Reading> {
        if !scope.is_for(&self.agents) {
            return Err(Failure::Unauthorized);
        }
        if self.clients.status() != Status::Running || Instant::now() >= deadline {
            return Err(Failure::Cancelled);
        }
        if !matches!(scope.check_report()?, Parent::Reported { .. }) {
            return Ok((
                Reading {
                    state: State::Unreported,
                    partial: false,
                },
                scope,
            ));
        }
        if matches!(
            scope.check_report()?,
            Parent::Reported {
                engine: ReportedEngine::Cursor,
                ..
            }
        ) {
            let reading = Reading {
                state: State::Cursor {
                    usage: scope.cursor_usage(),
                },
                partial: true,
            };
            return Ok((reading, scope));
        }
        self.read_record(
            scope,
            deadline,
            |sources, context, engine, session| match engine {
                ReportedEngine::Core(engine) => sources.read(context, engine, session),
                ReportedEngine::Copilot => sources.read_copilot(context, session),
                ReportedEngine::Agy => sources.read_agy(context, session),
                ReportedEngine::Muse => sources.read_muse(context, session),
                ReportedEngine::Grok => sources.read_grok(context, session),
                ReportedEngine::Cursor => Ok(Reading {
                    state: State::Unavailable,
                    partial: false,
                }),
            },
        )
        .await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn conversation(
        self: &Arc<Self>,
        scope: BindingScope,
        engine: ReportedEngine,
        session: SessionId,
        cursor: Option<Cursor>,
        deadline: Instant,
    ) -> RecordRead<Page> {
        if !scope.is_for(&self.agents) {
            return Err(Failure::Unauthorized);
        }
        let Parent::Reported {
            engine: current_engine,
            session: current_session,
            ..
        } = scope.check_report()?
        else {
            return Err(Failure::NotFound);
        };
        if *current_engine != engine || *current_session != session {
            return Err(Failure::Changed);
        }
        let (page, scope) = self
            .read_record(scope, deadline, move |sources, context, engine, session| {
                sources.conversation(context, engine, session, cursor.as_ref())
            })
            .await?;
        Ok((page.ok_or(Failure::NotFound)?, scope))
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn child_transcript(
        self: &Arc<Self>,
        scope: BindingScope,
        id: sodashitsu_protocol::subagent_report::Id,
        selection: [u8; 16],
        cursor: Option<Cursor>,
        deadline: Instant,
    ) -> RecordRead<sodashitsu_protocol::child_transcript::Page> {
        self.read_record(scope, deadline, move |sources, context, engine, session| {
            if engine != ReportedEngine::Core(sodashitsu_protocol::agent_report::Engine::Claude) {
                return Err(sodashitsu_persist::Error::new(
                    sodashitsu_persist::Kind::Unsupported,
                    sodashitsu_persist::Stage::Read,
                ));
            }
            sources.child_transcript(context, session, &id, selection, cursor.as_ref())
        })
        .await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn child_usage(
        self: &Arc<Self>,
        scope: BindingScope,
        id: sodashitsu_protocol::subagent_report::Id,
        started_at: u64,
        scan: sodashitsu_agent_usage::ChildUsageScan,
        deadline: Instant,
    ) -> RecordRead<(
        sodashitsu_agent_usage::ChildUsageScan,
        Option<sodashitsu_protocol::child_usage::Usage>,
    )> {
        self.read_record(scope, deadline, move |sources, context, engine, session| {
            if engine != ReportedEngine::Core(sodashitsu_protocol::agent_report::Engine::Claude) {
                return Err(sodashitsu_persist::Error::new(
                    sodashitsu_persist::Kind::Unsupported,
                    sodashitsu_persist::Stage::Read,
                ));
            }
            sources.child_usage(context, session, &id, started_at, scan)
        })
        .await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn todos(
        self: &Arc<Self>,
        scope: BindingScope,
        deadline: Instant,
    ) -> RecordRead<sodashitsu_protocol::session_tools::TodoContent> {
        if !scope.is_for(&self.agents) {
            return Err(Failure::Unauthorized);
        }
        self.read_record(scope, deadline, |sources, context, engine, session| {
            sources.todos(context, engine, session)
        })
        .await
    }

    /// Read a source already captured by a pane invocation proof. The caller
    /// must validate that proof before invoking this and at every publication.
    pub(super) async fn todos_source(
        self: &Arc<Self>,
        source: sodashitsu_protocol::session_tools::ReportRef,
        deadline: Instant,
    ) -> Result<sodashitsu_protocol::session_tools::TodoContent> {
        let engine = ReportedEngine::parse(&source.kind).ok_or(Failure::Invalid)?;
        let session = engine
            .parse_session(&source.session_id)
            .ok_or(Failure::Invalid)?;
        if source.report_revision.is_nil() {
            return Err(Failure::Invalid);
        }
        let permit = self.reserve_read()?;
        let op = self.start_io(deadline, move |sources, context| {
            let _permit = permit;
            sources.todos(context, engine, &session)
        })?;
        match op.wait().await {
            Outcome::Finished(value) => value.map_err(persist_failure),
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => Err(Failure::Cancelled),
            Outcome::CommitInProgress(pending) => {
                let _ = pending.wait().await;
                Err(Failure::Internal)
            }
        }
    }

    #[cfg(target_os = "linux")]
    async fn read_record<T: Send + 'static>(
        self: &Arc<Self>,
        scope: BindingScope,
        deadline: Instant,
        read: impl FnOnce(
            &Sources,
            &Context,
            ReportedEngine,
            &SessionId,
        ) -> sodashitsu_persist::Result<T>
        + Send
        + 'static,
    ) -> RecordRead<T> {
        let (receive, _) = self.start_record_read(scope, deadline, read)?;
        receive.await.map_err(|_| Failure::Internal)?
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn read_summary_record<T: Send + 'static>(
        self: &Arc<Self>,
        scope: BindingScope,
        deadline: Instant,
        ended: impl std::future::Future<Output = ()> + Send,
        read: impl FnOnce(
            &Sources,
            &Context,
            ReportedEngine,
            &SessionId,
        ) -> sodashitsu_persist::Result<T>
        + Send
        + 'static,
    ) -> RecordRead<T> {
        let (mut receive, worker) = self.start_record_read(scope, deadline, read)?;
        let result = tokio::select! { biased;
            _ = ended => {
                receive.close();
                Err(Failure::Cancelled)
            }
            result = &mut receive => result.unwrap_or(Err(Failure::Internal)),
        };
        worker.await.map_err(|_| Failure::Internal)?;
        result
    }

    #[cfg(target_os = "linux")]
    fn start_record_read<T: Send + 'static>(
        self: &Arc<Self>,
        scope: BindingScope,
        deadline: Instant,
        read: impl FnOnce(
            &Sources,
            &Context,
            ReportedEngine,
            &SessionId,
        ) -> sodashitsu_persist::Result<T>
        + Send
        + 'static,
    ) -> Result<(
        oneshot::Receiver<RecordRead<T>>,
        tokio::task::JoinHandle<()>,
    )> {
        let slot = self.reserve_read()?;
        let (send, receive) = oneshot::channel();
        let worker = tokio::spawn(self.clone().run(scope, deadline, slot, send, read));
        Ok((receive, worker))
    }

    pub(in crate::runtime) fn sources(&self) -> Arc<Sources> {
        #[cfg(test)]
        if let Some(sources) = self.fixture.lock().unwrap().as_ref() {
            return sources.clone();
        }
        self.sources.clone()
    }

    fn reserve_read(&self) -> Result<OwnedSemaphorePermit> {
        self.slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)
    }

    fn start_io<T: Send + 'static>(
        &self,
        deadline: Instant,
        read: impl FnOnce(&Sources, &Context) -> sodashitsu_persist::Result<T> + Send + 'static,
    ) -> Result<Operation<T>> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if self.clients.status() != Status::Running || remaining.is_zero() {
            return Err(Failure::Cancelled);
        }
        let sources = self.sources();
        #[cfg(test)]
        let gate = self.test_read.lock().unwrap().take();
        self.pool
            .start(remaining, move |context| {
                #[cfg(test)]
                if let Some(gate) = gate {
                    gate.ready.notify_one();
                    let result = context.wait(Duration::from_secs(30));
                    gate.exited.notify_one();
                    result?;
                }
                read(&sources, context)
            })
            .map_err(persist_failure)
    }

    #[cfg(target_os = "linux")]
    async fn run<T: Send + 'static>(
        self: Arc<Self>,
        scope: BindingScope,
        deadline: Instant,
        _slot: OwnedSemaphorePermit,
        mut reply: oneshot::Sender<RecordRead<T>>,
        read: impl FnOnce(
            &Sources,
            &Context,
            ReportedEngine,
            &SessionId,
        ) -> sodashitsu_persist::Result<T>
        + Send
        + 'static,
    ) {
        let mut shutdown = self.clients.subscribe();
        let mut revocations = self.clients.revocations();
        if reply.is_closed() {
            return;
        }
        let operation = scope.check_report().cloned().and_then(|state| {
            let Parent::Reported {
                engine, session, ..
            } = state
            else {
                return Err(Failure::Changed);
            };
            self.start_io(deadline, move |sources, context| {
                read(sources, context, engine, &session)
            })
        });
        let operation = match operation {
            Ok(operation) => operation,
            Err(error) => {
                let _ = reply.send(Err(error));
                return;
            }
        };

        let cancellation = operation.cancellation();
        let wait = operation.wait();
        tokio::pin!(wait);
        let output = tokio::select! { biased;
            _ = reply.closed() => { cancellation.cancel(); wait.await },
            _ = shutdown.changed() => { cancellation.cancel(); wait.await },
            _ = stale(&mut revocations, &scope) => { cancellation.cancel(); wait.await },
            _ = scope.report_ended() => { cancellation.cancel(); wait.await },
            _ = tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)) => { cancellation.cancel(); wait.await },
            result = &mut wait => result,
        };
        let reading = match output {
            Outcome::Finished(result) => result.map_err(persist_failure),
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => Err(Failure::Cancelled),
            Outcome::CommitInProgress(pending) => {
                let _ = pending.wait().await;
                Err(Failure::Internal)
            }
        };
        #[cfg(test)]
        self.before_adoption(deadline).await;
        let result = scope.check_report().and_then(|_| {
            if self.clients.status() != Status::Running || Instant::now() >= deadline {
                return Err(Failure::Cancelled);
            }
            reading
        });
        let _ = reply.send(result.map(|reading| (reading, scope)));
        cancellation.settled().await;
    }
}

#[cfg(target_os = "linux")]
async fn stale(revocations: &mut watch::Receiver<()>, scope: &BindingScope) {
    while scope.check_report().is_ok() {
        if revocations.changed().await.is_err() {
            break;
        }
    }
}

fn persist_failure(error: sodashitsu_persist::Error) -> Failure {
    match error.kind {
        Kind::PoolFull => Failure::Busy,
        Kind::InvalidLimit => Failure::Invalid,
        Kind::Cancelled | Kind::TimedOut | Kind::InvalidTimeout => Failure::Cancelled,
        Kind::ParentChanged | Kind::IdentityChanged | Kind::ConditionChanged => Failure::Changed,
        _ => Failure::Internal,
    }
}

#[cfg(test)]
pub(super) struct TestAdoption {
    pub(super) ready: tokio::sync::Notify,
    pub(super) resume: tokio::sync::Notify,
}

#[cfg(test)]
pub(super) struct TestRead {
    pub(super) ready: tokio::sync::Notify,
    pub(super) exited: tokio::sync::Notify,
}

#[cfg(test)]
impl Broker {
    pub(super) fn read_fixture(&self) -> Arc<TestRead> {
        let gate = Arc::new(TestRead {
            ready: tokio::sync::Notify::new(),
            exited: tokio::sync::Notify::new(),
        });
        *self.test_read.lock().unwrap() = Some(gate.clone());
        gate
    }

    pub(super) async fn wait_for_read_capacity(&self) {
        let _all = self.slots.acquire_many(CAPACITY).await.unwrap();
    }

    pub(super) fn fixture_sources(&self, sources: Sources) {
        *self.fixture.lock().unwrap() = Some(Arc::new(sources));
    }

    pub(super) fn adoption_fixture(&self) -> Arc<TestAdoption> {
        let gate = Arc::new(TestAdoption {
            ready: tokio::sync::Notify::new(),
            resume: tokio::sync::Notify::new(),
        });
        *self.test_adoption.lock().unwrap() = Some(gate.clone());
        gate
    }

    pub(super) fn publication_fixture(&self) -> Arc<TestAdoption> {
        self.reply_fixture(false)
    }

    pub(super) fn flush_fixture(&self) -> Arc<TestAdoption> {
        self.reply_fixture(true)
    }

    fn reply_fixture(&self, before_flush: bool) -> Arc<TestAdoption> {
        let gate = Arc::new(TestAdoption {
            ready: tokio::sync::Notify::new(),
            resume: tokio::sync::Notify::new(),
        });
        assert!(
            self.test_publication
                .lock()
                .unwrap()
                .replace((before_flush, gate.clone()))
                .is_none()
        );
        gate
    }

    pub(super) async fn before_publication(&self, deadline: Instant) {
        self.before_reply(false, deadline).await;
    }

    pub(super) async fn before_flush(&self, deadline: Instant) {
        self.before_reply(true, deadline).await;
    }

    async fn before_reply(&self, before_flush: bool, deadline: Instant) {
        let gate = {
            let mut slot = self.test_publication.lock().unwrap();
            if slot
                .as_ref()
                .is_some_and(|(phase, _)| *phase == before_flush)
            {
                slot.take()
            } else {
                None
            }
        };
        if let Some((_, gate)) = gate {
            gate.ready.notify_one();
            let _ = tokio::time::timeout_at(deadline.into(), gate.resume.notified()).await;
        }
    }

    async fn before_adoption(&self, deadline: Instant) {
        let gate = self.test_adoption.lock().unwrap().take();
        if let Some(gate) = gate {
            gate.ready.notify_one();
            let _ = tokio::time::timeout_at(deadline.into(), gate.resume.notified()).await;
        }
    }
}

#[cfg(target_os = "linux")]
impl Broker {
    /// The operation owns the guard and launcher until process-group cleanup.
    pub(in crate::runtime) async fn muse_fork(
        &self,
        guard: super::panes::ForkMspWrite,
        launcher: sodashitsu_tasks::InitialLaunch,
        search: std::ffi::OsString,
        parent: String,
        deadline: Instant,
    ) -> Result<Option<(super::muse_msp::ForkResult, sodashitsu_tasks::InitialLaunch)>> {
        let operation = self.start_io(deadline, move |sources, ctx| {
            if !guard.prepare(&launcher, &search) {
                return Ok((super::muse_msp::ForkResult::NotStarted, launcher));
            }
            let Some(home) = sources.muse_data_home() else {
                return Ok((super::muse_msp::ForkResult::NotStarted, launcher));
            };
            let result = super::muse_msp::fork_once(
                ctx,
                launcher.program(),
                home,
                launcher.cwd(),
                &parent,
                |write| {
                    if !guard.prepare(&launcher, &search) {
                        return Err(std::io::Error::other("fork preparation changed"));
                    }
                    guard
                        .with_current(write)
                        .ok_or_else(|| std::io::Error::other("fork authority changed"))?
                },
            );
            Ok((result, launcher))
        })?;
        match operation.wait().await {
            Outcome::Finished(Ok(value)) => Ok(Some(value)),
            Outcome::Finished(Err(_))
            | Outcome::Cancelled(_)
            | Outcome::TimedOut(_)
            | Outcome::CommitInProgress(_) => Ok(None),
        }
    }
}

#[cfg(target_os = "linux")]
impl Broker {
    /// Copilot uses the same owned IO pool, reservation and physical cleanup
    /// boundary as Muse, with a closed provider-specific RPC sequence.
    pub(in crate::runtime) async fn copilot_fork(
        &self,
        guard: super::panes::ForkMspWrite,
        launcher: sodashitsu_tasks::InitialLaunch,
        search: std::ffi::OsString,
        target: std::path::PathBuf,
        parent: String,
        deadline: Instant,
    ) -> Result<Option<(super::copilot_fork::Result, sodashitsu_tasks::InitialLaunch)>> {
        let operation = self.start_io(deadline, move |sources, ctx| {
            if !guard.prepare(&launcher, &search) {
                return Ok((super::copilot_fork::Result::NotStarted, launcher));
            }
            let Some(home) = sources.copilot_home() else {
                return Ok((super::copilot_fork::Result::NotStarted, launcher));
            };
            let result = super::copilot_fork::fork_once(
                ctx,
                launcher.program(),
                home,
                launcher.cwd(),
                &target,
                &parent,
                deadline,
                |write| {
                    if !guard.prepare(&launcher, &search) {
                        return Err(std::io::Error::other("fork preparation changed"));
                    }
                    guard
                        .with_current(write)
                        .ok_or_else(|| std::io::Error::other("fork authority changed"))?
                },
            );
            Ok((result, launcher))
        })?;
        match operation.wait().await {
            Outcome::Finished(Ok(value)) => Ok(Some(value)),
            Outcome::Finished(Err(_))
            | Outcome::Cancelled(_)
            | Outcome::TimedOut(_)
            | Outcome::CommitInProgress(_) => Ok(None),
        }
    }
}
