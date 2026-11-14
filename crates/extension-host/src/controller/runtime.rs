//! Serialized management with an independently revocable process admission fence.
use super::{
    model::*,
    reconcile::{CheckError, Desired, Files},
};
use crate::{
    launch::{self, Environment, PrepareError},
    process::{self, LaunchSpec, Process, ReadLimits, SharedInput, StartError},
};
use sodashitsu_persist::operation::{OperationPool, Outcome};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fmt,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Semaphore;

#[derive(Debug)]
pub enum Error {
    Busy,
    Stale,
    Limit,
    Scope,
    Unsupported,
    Check(CheckError),
    Prepare(PrepareError),
    Spawn(StartError),
    InvalidOptions,
    NotFound,
    Internal,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "extension controller rejected: {self:?}")
    }
}
impl std::error::Error for Error {}
impl From<CheckError> for Error {
    fn from(e: CheckError) -> Self {
        Self::Check(e)
    }
}
pub enum Executable {
    Legacy,
    Javascript {
        script: PathBuf,
        args: Vec<OsString>,
        node: Option<PathBuf>,
    },
    Native {
        program: PathBuf,
        args: Vec<OsString>,
    },
}
/// Trusted registry adapter: selects an executable, never executes it. All modes
/// still pass identical file/approval/disabled/epoch admission checks.
pub trait LaunchResolver: Send + Sync {
    fn select(&self, entry: &Desired) -> Result<Executable, PrepareError>;
}
pub struct Legacy;
impl LaunchResolver for Legacy {
    fn select(&self, _: &Desired) -> Result<Executable, PrepareError> {
        Ok(Executable::Legacy)
    }
}
#[derive(Clone)]
pub struct Options {
    pub state_dir: PathBuf,
    pub session_root: PathBuf,
    pub home_dir: PathBuf,
    pub base_env: Environment,
    pub server_url: Option<OsString>,
    pub resolver: Arc<dyn LaunchResolver>,
}
impl Options {
    pub fn new(state_dir: PathBuf, session_root: PathBuf, home_dir: PathBuf) -> Self {
        Self {
            state_dir,
            session_root,
            home_dir,
            base_env: Environment::new(),
            server_url: None,
            resolver: Arc::new(Legacy),
        }
    }
}
impl fmt::Debug for Options {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Options").finish_non_exhaustive()
    }
}
struct Run {
    process: Arc<Process>,
    authority: Authority,
    started: Instant,
}
#[derive(Default)]
struct State {
    desired: Vec<Desired>,
    status: BTreeMap<String, Status>,
    active: BTreeMap<String, Arc<Run>>,
}
struct Shared {
    registry: Registry,
    files: Files,
    options: Options,
    operations: Semaphore,
    input: SharedInput,
    state: Mutex<State>,
    clock: Instant,
    users: AtomicUsize,
}
/// User handles are counted independently of worker/monitor Arcs. Last user
/// drop revokes the registry even while a monitor still owns Shared.
pub struct Controller {
    shared: Arc<Shared>,
}
impl Clone for Controller {
    fn clone(&self) -> Self {
        self.shared.users.fetch_add(1, Ordering::Relaxed);
        Self {
            shared: self.shared.clone(),
        }
    }
}
impl Drop for Controller {
    fn drop(&mut self) {
        if self.shared.users.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.shared.stop_all();
        }
    }
}
#[derive(Clone, Debug)]
pub struct View {
    pub key: String,
    pub decision: Decision,
    pub state: RunState,
    pub failures: u32,
    pub run_id: Option<RunId>,
    pub digest: crate::approval::Digest,
}
#[derive(Debug)]
pub struct StopReport {
    pub complete: bool,
    pub reports: Vec<process::ExitReport>,
}
impl Controller {
    pub fn new(options: Options) -> Result<Self, Error> {
        if !cfg!(target_os = "linux") {
            return Err(Error::Unsupported);
        }
        if !options.state_dir.is_absolute()
            || !options.session_root.is_absolute()
            || !options.home_dir.is_absolute()
        {
            return Err(Error::InvalidOptions);
        }
        let registry = Registry::new();
        let files = Files::new(
            registry.clone(),
            OperationPool::new(),
            options.state_dir.clone(),
            options.session_root.clone(),
        )?;
        Ok(Self {
            shared: Arc::new(Shared {
                registry,
                files,
                options,
                operations: Semaphore::new(1),
                input: SharedInput::new(),
                state: Mutex::default(),
                clock: Instant::now(),
                users: AtomicUsize::new(1),
            }),
        })
    }
    pub fn publish_snapshot(&self, snapshot: SessionSnapshot) -> Result<(), Error> {
        self.shared
            .registry
            .publish_checked(snapshot)
            .map_err(|(_, epoch)| {
                self.shared.retire_through(epoch);
                Error::Scope
            })
    }
    pub fn completion(&self, key: &str) -> Option<process::Completion> {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .active
            .get(key)
            .map(|r| r.process.completion())
    }
    pub fn stop_now(&self) {
        self.shared.stop_all();
    }
    pub async fn stop(&self) -> StopReport {
        let cut = self.shared.stop_all();
        let completions = cut.completions;
        let mut reports = Vec::new();
        let wait = async {
            for c in completions {
                reports.push(c.wait().await);
            }
        };
        let complete = tokio::time::timeout(Duration::from_secs(3), wait)
            .await
            .is_ok()
            && reports.iter().all(process_complete);
        StopReport { complete, reports }
    }
    pub fn snapshot(&self) -> Vec<View> {
        let s = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
        s.desired
            .iter()
            .map(|d| {
                let st = s.status.get(&d.key);
                let run = s.active.get(&d.key).filter(|r| r.authority.is_current());
                View {
                    key: d.key.clone(),
                    decision: d.decision,
                    state: if run.is_some() {
                        RunState::Running
                    } else {
                        st.map_or(RunState::Exited, |s| s.state)
                    },
                    failures: st.map_or(0, |s| s.failures),
                    run_id: run.map(|r| r.authority.run_id().clone()),
                    digest: d.digest,
                }
            })
            .collect()
    }
    pub async fn start(&self) -> Result<(), Error> {
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        let epoch = self.shared.registry.begin().map_err(|_| Error::Stale)?;
        self.shared.reconcile(epoch, false).await
    }
    pub async fn reload(&self) -> Result<(), Error> {
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        let epoch = self.shared.registry.epoch();
        if !self.shared.registry.is_live(epoch) {
            return Ok(());
        }
        {
            let mut s = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
            s.status
                .retain(|_, s| !matches!(s.state, RunState::Failed | RunState::Exited));
        }
        self.shared.reconcile(epoch, true).await
    }
    pub async fn restart(&self, key: &str) -> Result<(), Error> {
        if key.len() > 640 {
            return Err(Error::NotFound);
        }
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        let epoch = self.shared.registry.epoch();
        if !self.shared.registry.is_live(epoch) {
            return Ok(());
        }
        let run = {
            let mut s = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
            let d = s
                .desired
                .iter()
                .find(|d| d.key == key)
                .cloned()
                .ok_or(Error::NotFound)?;
            let r = s.active.remove(key);
            if let Some(run) = &r
                && let Some(st) = s.status.get_mut(key)
            {
                st.last_exit = Some(stopped_exit(run.authority.run_id().clone()));
            }
            s.status
                .entry(key.into())
                .or_insert_with(|| Status::new(d.digest))
                .reset(d.digest);
            r
        };
        if let Some(run) = run {
            self.shared.registry.revoke(key, run.authority.run_id());
            run.process.request_stop();
            let report = run.process.wait().await;
            if process_complete(&report) {
                self.shared.registry.child_finished(run.authority.run_id());
            }
        }
        self.shared.start_one(epoch, key).await
    }
    pub fn live_children(&self) -> usize {
        self.shared.registry.live_children()
    }
}
impl Shared {
    fn stop_all(&self) -> super::model::StopCapture {
        let cut = self.registry.stop_cut();
        self.retire_through(cut.epoch);
        cut
    }
    fn retire_through(&self, epoch: u64) {
        let mut s = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let keys: Vec<_> = s
            .active
            .iter()
            .filter(|(_, run)| run.authority.epoch() <= epoch)
            .map(|(key, _)| key.clone())
            .collect();
        for key in keys {
            let run = s.active.remove(&key).expect("selected active run");
            if let Some(st) = s.status.get_mut(&key) {
                st.state = RunState::Backoff;
                st.next_retry_at = None;
                st.last_exit = Some(stopped_exit(run.authority.run_id().clone()));
            }
        }
        let current = self.registry.epoch();
        if current <= epoch && !self.registry.is_live(current) {
            for st in s.status.values_mut() {
                st.next_retry_at = None;
            }
        }
    }
    fn now(&self) -> u64 {
        self.clock.elapsed().as_millis().min(u64::MAX as u128) as u64
    }
    async fn reconcile(self: &Arc<Self>, epoch: u64, force: bool) -> Result<(), Error> {
        let pass = self.files.collect(epoch, force).await?;
        let (stop, keys) = {
            let mut s = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if !self.registry.is_live(epoch) {
                return Err(Error::Stale);
            }
            let desired = pass.effective_desired(&s.desired);
            let mut stop = Vec::new();
            let old: Vec<_> = s.active.keys().cloned().collect();
            for key in old {
                let run = s.active[&key].clone();
                let matches = run.authority.is_current()
                    && desired.iter().any(|d| {
                        d.key == key
                            && d.decision == Decision::Eligible
                            && s.status.get(&key).is_some_and(|st| st.digest == d.digest)
                    });
                if !matches {
                    s.active.remove(&key);
                    if let Some(st) = s.status.get_mut(&key) {
                        st.last_exit = Some(stopped_exit(run.authority.run_id().clone()));
                    }
                    self.registry.revoke(&key, run.authority.run_id());
                    stop.push(run);
                }
            }
            s.status
                .retain(|key, _| desired.iter().any(|d| &d.key == key));
            for d in &desired {
                let st = s
                    .status
                    .entry(d.key.clone())
                    .or_insert_with(|| Status::new(d.digest));
                if st.digest != d.digest || d.decision != Decision::Eligible {
                    st.reset(d.digest);
                }
                if pass.transient
                    && d.decision == Decision::Eligible
                    && !s.active.contains_key(&d.key)
                {
                    s.status.get_mut(&d.key).unwrap().state = RunState::Waiting;
                }
            }
            let keys = if pass.transient {
                Vec::new()
            } else {
                desired
                    .iter()
                    .filter(|d| d.decision == Decision::Eligible)
                    .map(|d| d.key.clone())
                    .collect()
            };
            s.desired = desired;
            (stop, keys)
        };
        // Revocation already happened. Parallel transport managers stop independently;
        // await completions only, with their existing bounded manager deadlines.
        for run in stop {
            run.process.request_stop();
            let report = run.process.wait().await;
            if process_complete(&report) {
                self.registry.child_finished(run.authority.run_id());
            }
        }
        for key in keys {
            if !self.registry.is_live(epoch) {
                return Err(Error::Stale);
            }
            let _ = self.start_one(epoch, &key).await;
        }
        if self.registry.is_live(epoch) {
            Ok(())
        } else {
            Err(Error::Stale)
        }
    }
    async fn prepare(&self, epoch: u64, d: &Desired, id: &RunId) -> Result<LaunchSpec, Error> {
        let d = d.clone();
        let options = self.options.clone();
        let run_id = id.as_str().to_owned();
        let operation = self
            .files
            .pool()
            .start(Duration::from_secs(2), move |ctx| {
                ctx.ensure_live()?;
                let result = (|| {
                    let e = d.entry.entry();
                    let cwd = if d.scope == crate::config::Scope::Project {
                        PathBuf::from(
                            d.root
                                .as_deref()
                                .ok_or(PrepareError::AbsolutePathRequired)?,
                        )
                    } else {
                        e.cwd
                            .as_ref()
                            .map(|s| {
                                s.to_string_strict()
                                    .map(PathBuf::from)
                                    .map_err(|_| PrepareError::AbsolutePathRequired)
                            })
                            .transpose()?
                            .unwrap_or(options.home_dir)
                    };
                    let context = launch::Context {
                        id: e.id.clone(),
                        scope: d.scope,
                        root: d.root.as_ref().map(PathBuf::from),
                        run_id,
                        server_url: options.server_url,
                    };
                    match options.resolver.select(&d)? {
                        Executable::Legacy => launch::prepare_legacy(
                            &OsString::from(
                                e.command
                                    .to_string_strict()
                                    .map_err(|_| PrepareError::AbsolutePathRequired)?,
                            ),
                            &cwd,
                            &options.base_env,
                            &context,
                        ),
                        Executable::Native { program, args } => launch::prepare_native(
                            &program,
                            args,
                            &cwd,
                            &options.base_env,
                            &context,
                        ),
                        Executable::Javascript { script, args, node } => {
                            launch::prepare_javascript(
                                &script,
                                args,
                                &cwd,
                                &options.base_env,
                                &context,
                                node.as_deref(),
                            )
                        }
                    }
                })();
                ctx.ensure_live()?;
                Ok(result)
            })
            .map_err(|_| Error::Busy)?;
        let outcome = tokio::select! {biased;_=self.registry.aborted(epoch)=>return Err(Error::Stale),o=operation.wait()=>o};
        match outcome {
            Outcome::Finished(Ok(Ok(spec))) => Ok(spec),
            Outcome::Finished(Ok(Err(e))) => Err(Error::Prepare(e)),
            _ => Err(Error::Busy),
        }
    }
    async fn start_one(self: &Arc<Self>, epoch: u64, key: &str) -> Result<(), Error> {
        let d = {
            let s = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if s.active.contains_key(key) {
                return Ok(());
            }
            let d = s
                .desired
                .iter()
                .find(|d| d.key == key && d.decision == Decision::Eligible)
                .cloned()
                .ok_or(Error::NotFound)?;
            if let Some(st) = s.status.get(key)
                && (matches!(st.state, RunState::Failed | RunState::Exited)
                    || st.next_retry_at.is_some_and(|at| at > self.now()))
            {
                return Ok(());
            }
            d
        };
        if self.registry.live_children() >= RUNS_MAX {
            self.status(epoch, key, RunState::OverLimit);
            return Err(Error::Limit);
        }
        if let Err(e) = self.files.recheck(epoch, &d).await {
            self.status(epoch, key, RunState::Waiting);
            return Err(e.into());
        }
        let id = RunId::new().map_err(|_| Error::Internal)?;
        let spec = match self.prepare(epoch, &d, &id).await {
            Ok(spec) => spec,
            Err(e) => {
                if matches!(e, Error::Prepare(_)) {
                    let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
                    if self.registry.is_live(epoch)
                        && let Some(st) = state.status.get_mut(key)
                    {
                        st.exited(ExitReason::SpawnFailed, 0, self.now());
                        let mut exit = stopped_exit(id.clone());
                        exit.reason = ExitReason::SpawnFailed;
                        st.last_exit = Some(exit);
                    }
                } else {
                    self.status(epoch, key, RunState::Waiting);
                }
                return Err(e);
            }
        };
        if let Err(e) = self.files.recheck(epoch, &d).await {
            self.status(epoch, key, RunState::Waiting);
            return Err(e.into());
        }
        let run = {
            let mut s = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if self.files.write_pending() {
                return Err(Error::Check(CheckError::WritePending));
            }
            if !s.desired.iter().any(|cur| {
                cur.key == key && cur.digest == d.digest && cur.decision == Decision::Eligible
            }) {
                return Err(Error::Stale);
            }
            let (authority, process) = match self.registry.admit(
                epoch,
                &d,
                id.clone(),
                spec,
                ReadLimits::standard(self.input.clone()),
            ) {
                Ok(r) => r,
                Err(e) => {
                    let st = s
                        .status
                        .entry(key.into())
                        .or_insert_with(|| Status::new(d.digest));
                    match e {
                        Error::Spawn(_) => {
                            st.exited(ExitReason::SpawnFailed, 0, self.now());
                            let mut exit = stopped_exit(id.clone());
                            exit.reason = ExitReason::SpawnFailed;
                            st.last_exit = Some(exit);
                        }
                        Error::Limit => st.state = RunState::OverLimit,
                        _ => {}
                    }
                    return Err(e);
                }
            };
            let run = Arc::new(Run {
                process: Arc::new(process),
                authority,
                started: Instant::now(),
            });
            s.active.insert(key.into(), run.clone());
            let st = s
                .status
                .entry(key.into())
                .or_insert_with(|| Status::new(d.digest));
            st.state = RunState::Running;
            st.next_retry_at = None;
            run
        };
        let shared = self.clone();
        let key = key.to_owned();
        tokio::spawn(async move {
            let report = run.process.wait().await;
            if process_complete(&report) {
                shared.registry.child_finished(run.authority.run_id());
            }
            let mut s = shared.state.lock().unwrap_or_else(|p| p.into_inner());
            let current = s
                .active
                .get(&key)
                .is_some_and(|r| r.authority.run_id() == run.authority.run_id());
            let reason = if current
                && report.code == Some(0)
                && report.signal.is_none()
                && report.cause == process::Cause::Exited
            {
                ExitReason::Exited
            } else if current && report.cause != process::Cause::StopRequested {
                ExitReason::Crashed
            } else {
                ExitReason::Stopped
            };
            if current {
                s.active.remove(&key);
                shared.registry.revoke(&key, run.authority.run_id());
                let now = shared.now();
                if let Some(st) = s.status.get_mut(&key) {
                    st.exited(
                        reason,
                        run.started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                        now,
                    );
                    st.last_exit = Some(last_exit(run.authority.run_id().clone(), reason, &report));
                }
            } else if let Some(exit) = s
                .status
                .get_mut(&key)
                .and_then(|s| s.last_exit.as_mut())
                .filter(|e| &e.run_id == run.authority.run_id())
            {
                exit.code = report.code;
                exit.signal = report.signal;
            }
        });
        Ok(())
    }
    fn status(&self, epoch: u64, key: &str, state: RunState) {
        let mut s = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if self.registry.is_live(epoch)
            && let Some(st) = s.status.get_mut(key)
        {
            st.state = state;
        }
    }
}
fn last_exit(run_id: RunId, reason: ExitReason, report: &process::ExitReport) -> LastExit {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis().min(253_402_300_799_999) as u64);
    LastExit {
        run_id,
        code: report.code,
        signal: report.signal,
        at: Timestamp::from_epoch_millis(ms).expect("clamped"),
        reason,
    }
}

fn process_complete(r: &process::ExitReport) -> bool {
    r.leader_reaped && r.io_drained && !r.timed_out && !r.group_signal_error
}
fn stopped_exit(run_id: RunId) -> LastExit {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis().min(253_402_300_799_999) as u64);
    LastExit {
        run_id,
        code: None,
        signal: None,
        at: Timestamp::from_epoch_millis(ms).expect("clamped"),
        reason: ExitReason::Stopped,
    }
}

#[cfg(test)]
mod generation_tests {
    use super::*;
    #[tokio::test]
    async fn delayed_old_stop_cleanup_preserves_a_new_generation_child() {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let path = std::env::temp_dir().join(format!(
            "soda-controller-stop-generation-{}",
            RunId::new().unwrap().as_str()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        let file = path.join("extensions.json");
        std::fs::write(
            &file,
            r#"{"extensions":[{"id":"fixture","command":"exec /bin/cat"}]}"#,
        )
        .unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        let c = Controller::new(Options::new(path.clone(), path.clone(), path.clone())).unwrap();
        // Deterministic interleaving of the two actual stop phases: the old
        // stop has revoked its epoch; a later start fully admits a new child.
        c.start().await.unwrap();
        let old_id = c.snapshot()[0].run_id.clone().unwrap();
        let cut = c.shared.registry.stop_cut();
        assert_eq!(cut.completions.len(), 1);
        c.start().await.unwrap();
        assert_ne!(c.snapshot()[0].run_id.as_ref(), Some(&old_id));
        let id = c.snapshot()[0].run_id.clone().unwrap();
        c.shared.retire_through(cut.epoch);
        c.shared
            .status(cut.epoch, "user:fixture", RunState::Waiting);
        let after = c.snapshot();
        let report = c.stop().await;
        drop(c);
        std::fs::remove_dir_all(path).unwrap();
        assert!(report.complete);
        assert_eq!(after[0].run_id.as_ref(), Some(&id));
        assert_eq!(after[0].state, RunState::Running);
    }
}
