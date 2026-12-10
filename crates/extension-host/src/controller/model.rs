//! Pure lifecycle and synchronized authority. No I/O or async work under locks.
use crate::{
    registration::{Allow, Scope},
    trust::Digest,
};
use serde_json::Value;
use sodashitsu_protocol::json::{self as native, Limits, MAX_NODES};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    sync::{Arc, Mutex, Weak},
};

pub const RUNS_MAX: usize = 32;
pub const ROOTS_MAX: usize = 32;
pub const WORKSPACES_MAX: usize = 1024;
pub const PANES_MAX: usize = 8192;
pub const SNAPSHOT_BYTES: usize = 4 * 1024 * 1024;
pub const STABLE_MS: u64 = 60_000;
pub const CRASH_MAX: u32 = 5;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RunId(String);
impl RunId {
    pub fn new() -> Result<Self, ModelError> {
        let mut b = [0u8; 16];
        getrandom::fill(&mut b).map_err(|_| ModelError::Entropy)?;
        b[6] = (b[6] & 15) | 0x40;
        b[8] = (b[8] & 63) | 0x80;
        let h: String = b.iter().map(|v| format!("{v:02x}")).collect();
        Ok(Self(format!(
            "{}-{}-{}-{}-{}",
            &h[..8],
            &h[8..12],
            &h[12..16],
            &h[16..20],
            &h[20..]
        )))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl fmt::Debug for RunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("RunId").field(&self.0).finish()
    }
}
pub fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().any(|b| b != b'0' && b != b'-')
        && text.bytes().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                c == b'-'
            } else {
                c.is_ascii_digit() || (b'a'..=b'f').contains(&c)
            }
        })
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelError {
    Entropy,
    Timestamp,
    InvalidSnapshot,
    Stopped,
    Stale,
    OutOfScope,
    Limit,
}
impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "extension state rejected: {self:?}")
    }
}
impl std::error::Error for ModelError {}

/// Milliseconds since Unix epoch, restricted to four-digit UTC years.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timestamp(u64);
impl Timestamp {
    pub fn from_epoch_millis(value: u64) -> Result<Self, ModelError> {
        if value > 253_402_300_799_999 {
            return Err(ModelError::Timestamp);
        }
        Ok(Self(value))
    }
    pub fn as_millis(self) -> u64 {
        self.0
    }
    pub fn to_iso(self) -> String {
        // Gregorian civil date from the count of days since 1970-01-01.
        // Bounds above keep every intermediate inside i64.
        let z = (self.0 / 86_400_000) as i64 + 719468;
        let era = z / 146097;
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let mut year = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = mp + if mp < 10 { 3 } else { -9 };
        year += i64::from(month <= 2);
        let rem = self.0 % 86_400_000;
        format!(
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
            rem / 3_600_000,
            rem / 60_000 % 60,
            rem / 1000 % 60,
            rem % 1000
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Eligible,
    Disabled,
    Pending,
    Denied,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    Running,
    Backoff,
    Failed,
    Exited,
    OverLimit,
    Waiting,
}
impl RunState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Backoff => "backoff",
            Self::Failed => "failed",
            Self::Exited => "exited",
            Self::OverLimit => "over_limit",
            Self::Waiting => "waiting",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitReason {
    Exited,
    Crashed,
    SpawnFailed,
    BadLines,
    NotReading,
    Stopped,
}
impl ExitReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exited => "exited",
            Self::Crashed => "crashed",
            Self::SpawnFailed => "spawn_failed",
            Self::BadLines => "bad_lines",
            Self::NotReading => "not_reading",
            Self::Stopped => "stopped",
        }
    }
}
#[derive(Clone, Debug)]
pub struct LastExit {
    pub run_id: RunId,
    pub code: Option<i32>,
    pub signal: Option<i32>,
    pub at: Timestamp,
    pub reason: ExitReason,
}
#[derive(Clone, Debug)]
pub struct Status {
    pub state: RunState,
    pub failures: u32,
    pub digest: Digest,
    pub next_retry_at: Option<u64>,
    pub last_exit: Option<LastExit>,
}
impl Status {
    pub fn new(digest: Digest) -> Self {
        Self {
            state: RunState::Backoff,
            failures: 0,
            digest,
            next_retry_at: None,
            last_exit: None,
        }
    }
    pub fn reset(&mut self, digest: Digest) {
        self.state = RunState::Backoff;
        self.failures = 0;
        self.digest = digest;
        self.next_retry_at = None;
    }
    /// Monotonic milliseconds. Caller filters stale run IDs before this transition.
    pub fn exited(&mut self, reason: ExitReason, uptime_ms: u64, now_ms: u64) {
        self.next_retry_at = None;
        if reason == ExitReason::Exited {
            self.state = RunState::Exited;
            return;
        }
        self.failures = if uptime_ms >= STABLE_MS {
            1
        } else {
            self.failures.saturating_add(1)
        };
        if self.failures >= CRASH_MAX {
            self.state = RunState::Failed;
            return;
        }
        let delay = (1000u64 << (self.failures - 1)).min(60_000);
        self.state = RunState::Backoff;
        self.next_retry_at = Some(now_ms.saturating_add(delay));
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct TimeoutRetries {
    pub count: u8,
    pub next_at: Option<u64>,
}
impl TimeoutRetries {
    pub fn after_pass(&mut self, saw_timeout: bool, stopped: bool, now: u64) {
        if !saw_timeout {
            self.count = 0;
            return;
        }
        if stopped || self.next_at.is_some() || self.count >= 3 {
            return;
        }
        self.count += 1;
        self.next_at = Some(now.saturating_add(5000));
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub explicit_project: bool,
    pub path: String,
}
impl Folder {
    pub fn new(cwd: String, project_dir: Option<String>) -> Self {
        Self {
            explicit_project: project_dir.is_some(),
            path: project_dir.unwrap_or(cwd),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    pub id: String,
    pub cwd: String,
    pub project_dir: Option<String>,
}
impl Workspace {
    pub fn folder(&self) -> Folder {
        Folder::new(self.cwd.clone(), self.project_dir.clone())
    }
}
/// The adapter supplies a native pane Value. Registry validation
/// checks its identity/references, and the host filters scope before forwarding.
pub struct Pane {
    pub id: String,
    pub workspace_id: String,
    pub value: Value,
}
impl fmt::Debug for Pane {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pane")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}
#[derive(Default, Debug)]
pub struct SessionSnapshot {
    pub workspaces: Vec<Workspace>,
    pub panes: Vec<Pane>,
}
impl SessionSnapshot {
    pub fn validate(&self) -> Result<(), ModelError> {
        if self.workspaces.len() > WORKSPACES_MAX || self.panes.len() > PANES_MAX {
            return Err(ModelError::InvalidSnapshot);
        }
        let mut workspaces = BTreeSet::new();
        let mut panes = BTreeSet::new();
        let mut bytes = 0usize;
        let mut nodes = 0usize;
        for w in &self.workspaces {
            let folder = w.project_dir.as_deref().unwrap_or(&w.cwd);
            if !is_uuid(&w.id)
                || !workspaces.insert(w.id.as_str())
                || !std::path::Path::new(&w.cwd).is_absolute()
                || !std::path::Path::new(folder).is_absolute()
                || w.cwd.len() > 4096
                || folder.len() > 4096
            {
                return Err(ModelError::InvalidSnapshot);
            }
            bytes = bytes
                .checked_add(w.id.len() + w.cwd.len() + folder.len())
                .ok_or(ModelError::InvalidSnapshot)?;
        }
        for p in &self.panes {
            if !is_uuid(&p.id)
                || !panes.insert(p.id.as_str())
                || !workspaces.contains(p.workspace_id.as_str())
            {
                return Err(ModelError::InvalidSnapshot);
            }
            let limits = Limits {
                output_bytes: SNAPSHOT_BYTES,
                max_depth: 46,
                ..Limits::default()
            };
            nodes = nodes
                .checked_add(
                    native::validate(&p.value, limits).map_err(|_| ModelError::InvalidSnapshot)?,
                )
                .filter(|n| *n <= MAX_NODES - 64)
                .ok_or(ModelError::InvalidSnapshot)?;
            let encoded =
                native::encode(&p.value, limits).map_err(|_| ModelError::InvalidSnapshot)?;
            bytes = bytes
                .checked_add(p.id.len() + p.workspace_id.len() + encoded.len())
                .filter(|n| *n <= SNAPSHOT_BYTES)
                .ok_or(ModelError::InvalidSnapshot)?;
            if !p.value.is_object()
                || p.value.get("id").and_then(Value::as_str) != Some(p.id.as_str())
                || p.value.get("workspaceId").and_then(Value::as_str)
                    != Some(p.workspace_id.as_str())
            {
                return Err(ModelError::InvalidSnapshot);
            }
        }
        if bytes > SNAPSHOT_BYTES {
            return Err(ModelError::InvalidSnapshot);
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootBinding {
    pub folder: Folder,
    pub root: Option<String>,
}
/// Tests whether a currently bound pane remains in the permitted folder scope.
pub fn in_scope(
    scope: Scope,
    root: Option<&str>,
    has_pane: bool,
    current_folder: Option<&Folder>,
    binding: Option<&RootBinding>,
) -> bool {
    if !has_pane {
        return false;
    }
    if scope == Scope::User {
        return true;
    }
    let Some(root) = root else {
        return false;
    };
    binding.is_some_and(|b| current_folder == Some(&b.folder) && b.root.as_deref() == Some(root))
}

pub(super) struct StopCapture {
    pub epoch: u64,
    pub completions: Vec<crate::process::Completion>,
    pub write: Option<super::actions::WriteTicket>,
}
struct Registered {
    id: RunId,
    scope: Scope,
    root: Option<String>,
    allow: Vec<Allow>,
}
fn workspace_in_scope(run: &Registered, w: &Workspace, binding: Option<&RootBinding>) -> bool {
    run.scope == Scope::User
        || binding.is_some_and(|b| {
            run.root.is_some()
                && b.root == run.root
                && b.folder.explicit_project == w.project_dir.is_some()
                && b.folder.path == w.project_dir.as_deref().unwrap_or(&w.cwd)
        })
}
struct Fence {
    stopped: bool,
    snapshot_valid: bool,
    revision: u64,
    epoch: u64,
    snapshot: Arc<SessionSnapshot>,
    workspace_index: BTreeMap<String, usize>,
    pane_index: BTreeMap<String, usize>,
    roots: BTreeMap<String, RootBinding>,
    runs: BTreeMap<String, Registered>,
    children: BTreeMap<RunId, crate::process::StopHandle>,
    write: Option<(
        super::actions::WriteTicket,
        sodashitsu_persist::operation::Cancellation,
    )>,
}
impl Fence {
    fn invalidate_snapshot(&mut self) {
        self.stopped = true;
        self.snapshot_valid = false;
        self.snapshot = Arc::default();
        self.workspace_index.clear();
        self.pane_index.clear();
        self.roots.clear();
        self.runs.clear();
        if let Some((_, cancel)) = &self.write {
            cancel.cancel();
        }
        self.epoch = self.epoch.saturating_add(1);
        for child in self.children.values() {
            child.request_stop();
        }
    }
    fn scope_changed(&self, next: &SessionSnapshot) -> bool {
        if self.snapshot.workspaces.len() != next.workspaces.len()
            || self.snapshot.panes.len() != next.panes.len()
        {
            return true;
        }
        next.workspaces.iter().any(|w| {
            self.workspace_index
                .get(&w.id)
                .and_then(|i| self.snapshot.workspaces.get(*i))
                .is_none_or(|old| {
                    old.project_dir.is_some() != w.project_dir.is_some()
                        || old.project_dir.as_deref().unwrap_or(&old.cwd)
                            != w.project_dir.as_deref().unwrap_or(&w.cwd)
                })
        }) || next.panes.iter().any(|p| {
            self.pane_index
                .get(&p.id)
                .and_then(|i| self.snapshot.panes.get(*i))
                .is_none_or(|old| old.workspace_id != p.workspace_id)
        })
    }
}
struct RegistryInner(Mutex<Fence>, tokio::sync::watch::Sender<u64>);
/// Caller-owned authority domain. Creating a separate Registry cannot forge a
/// capability in an existing controller's private domain.
#[derive(Clone)]
pub struct Registry(Arc<RegistryInner>);
impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}
pub(super) enum WriteCondition<'a> {
    Control,
    PruneRoot(&'a str),
    Registration(&'a super::registration::BoundRegistration),
}
impl Fence {
    fn registration_target(
        &self,
        target: &super::registration::RegistrationTarget,
    ) -> Result<super::registration::BoundRegistration, super::runtime::Error> {
        use super::{
            registration::{BoundRegistration, RegistrationTarget},
            runtime::Error,
        };
        target.validate()?;
        if self.stopped || !self.snapshot_valid {
            return Err(Error::Stale);
        }
        let (folder, root) = match target {
            RegistrationTarget::User => (None, None),
            RegistrationTarget::Project { workspace_id } => {
                let workspace = self
                    .workspace_index
                    .get(workspace_id)
                    .and_then(|i| self.snapshot.workspaces.get(*i))
                    .ok_or(Error::NotFound)?;
                let folder = workspace.folder();
                let binding = self
                    .roots
                    .get(workspace_id)
                    .filter(|binding| binding.folder == folder)
                    .ok_or(Error::TargetUnavailable)?;
                let root = binding.root.clone().ok_or(Error::TargetUnavailable)?;
                if root.len() > 4096
                    || !std::path::Path::new(&root).is_absolute()
                    || root.chars().any(char::is_control)
                {
                    return Err(Error::Scope);
                }
                (Some(folder), Some(root))
            }
        };
        Ok(BoundRegistration {
            epoch: self.epoch,
            target: target.clone(),
            folder,
            root,
        })
    }
    fn check_registration_target(
        &self,
        expected: &super::registration::BoundRegistration,
    ) -> Result<(), super::runtime::Error> {
        let actual = self.registration_target(&expected.target)?;
        if &actual != expected {
            return Err(super::runtime::Error::StaleRegistration);
        }
        Ok(())
    }
}
impl Registry {
    /// Capture snapshot membership and resolved root under the same authority fence.
    /// A later write admission must recheck this exact binding.
    pub fn registration_target(
        &self,
        target: &super::registration::RegistrationTarget,
    ) -> Result<super::registration::BoundRegistration, super::runtime::Error> {
        self.0
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .registration_target(target)
    }
    /// Capture admitted roots in one fence; duplicate resolved roots share one target.
    pub fn bound_registration_targets(&self) -> Vec<super::registration::BoundRegistration> {
        use super::registration::RegistrationTarget;
        let f = self.0.0.lock().unwrap_or_else(|p| p.into_inner());
        // Reconciliation admits the lexicographically first ROOTS_MAX roots.
        // Preserve the first snapshot workspace for each shared root.
        let mut roots = BTreeMap::new();
        for workspace in &f.snapshot.workspaces {
            if let Ok(bound) = f.registration_target(&RegistrationTarget::Project {
                workspace_id: workspace.id.clone(),
            }) {
                if let Some(root) = bound.root.clone() {
                    roots.entry(root).or_insert(bound);
                }
            }
        }
        roots.into_values().take(ROOTS_MAX).collect()
    }
    pub fn registration_binding_is_current(
        &self,
        binding: &super::registration::BoundRegistration,
    ) -> bool {
        self.0
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .check_registration_target(binding)
            .is_ok()
    }
    pub fn new() -> Self {
        Self(Arc::new(RegistryInner(
            Mutex::new(Fence {
                stopped: true,
                snapshot_valid: true,
                revision: 0,
                epoch: 0,
                snapshot: Arc::default(),
                workspace_index: BTreeMap::new(),
                pane_index: BTreeMap::new(),
                roots: BTreeMap::new(),
                runs: BTreeMap::new(),
                children: BTreeMap::new(),
                write: None,
            }),
            tokio::sync::watch::channel(0).0,
        )))
    }
    pub(super) fn admit_write(
        &self,
        epoch: u64,
        ticket: super::actions::WriteTicket,
        condition: WriteCondition<'_>,
        start: impl FnOnce() -> crate::store::StoreResult<crate::store::WriteOperation>,
    ) -> Result<crate::store::WriteOperation, super::runtime::Error> {
        let mut f = self.0.0.lock().unwrap_or_else(|p| p.into_inner());
        if f.stopped || !f.snapshot_valid || f.epoch != epoch {
            return Err(super::runtime::Error::Stale);
        }
        if f.write.is_some() {
            return Err(super::runtime::Error::Busy);
        }
        if let WriteCondition::PruneRoot(root) = condition {
            let prefix = format!("{}/", root.trim_end_matches('/'));
            if f.snapshot.workspaces.iter().any(|w| {
                w.cwd == root
                    || w.cwd.starts_with(&prefix)
                    || !f.roots.get(&w.id).is_some_and(|b| {
                        b.folder.path == w.project_dir.as_deref().unwrap_or(&w.cwd)
                            && b.folder.explicit_project == w.project_dir.is_some()
                            && b.root.as_deref() != Some(root)
                    })
            }) {
                return Err(super::runtime::Error::Scope);
            }
        }
        if let WriteCondition::Registration(binding) = condition {
            f.check_registration_target(binding)?;
        }
        let op = start().map_err(super::runtime::Error::Store)?;
        f.write = Some((ticket, op.cancellation()));
        Ok(op)
    }
    pub(super) fn finish_write(&self, id: &RunId) {
        let mut f = self.0.0.lock().unwrap_or_else(|p| p.into_inner());
        if f.write.as_ref().is_some_and(|(t, _)| t.id() == id) {
            f.write = None;
        }
    }
    pub fn begin(&self) -> Result<u64, ModelError> {
        let mut f = self.0.0.lock().unwrap_or_else(|p| p.into_inner());
        if !f.snapshot_valid {
            return Err(ModelError::InvalidSnapshot);
        }
        if f.stopped {
            f.epoch = f.epoch.checked_add(1).ok_or(ModelError::Stale)?;
            f.stopped = false;
        }
        Ok(f.epoch)
    }
    pub fn epoch(&self) -> u64 {
        self.0.0.lock().unwrap_or_else(|p| p.into_inner()).epoch
    }
    pub fn stop(&self) {
        let _ = self.stop_cut();
    }
    pub(super) fn stop_cut(&self) -> StopCapture {
        let mut f = self.0.0.lock().unwrap_or_else(|p| p.into_inner());
        f.stopped = true;
        f.epoch = f.epoch.saturating_add(1);
        f.runs.clear();
        if let Some((_, cancel)) = &f.write {
            cancel.cancel();
        }
        let write = f.write.as_ref().map(|(ticket, _)| ticket.clone());
        for child in f.children.values() {
            child.request_stop();
        }
        let completions = f.children.values().map(|c| c.completion()).collect();
        self.0.1.send_replace(f.epoch);
        StopCapture {
            epoch: f.epoch,
            completions,
            write,
        }
    }
    pub fn publish(&self, snapshot: SessionSnapshot) -> Result<(), ModelError> {
        self.publish_inner(snapshot, false)
            .map_err(|(error, _)| error)
    }
    pub(super) fn publish_checked(
        &self,
        snapshot: SessionSnapshot,
    ) -> Result<(), (ModelError, u64)> {
        self.publish_inner(snapshot, true)
    }
    fn publish_inner(
        &self,
        snapshot: SessionSnapshot,
        controller: bool,
    ) -> Result<(), (ModelError, u64)> {
        let valid = snapshot.validate();
        let mut f = self.0.0.lock().unwrap_or_else(|p| p.into_inner());
        // 初期bootstrapだけは開始前に公開できる。停止後の公開では復活させない。
        if controller && f.stopped && f.epoch != 0 {
            return Err((ModelError::Stopped, f.epoch));
        }
        if let Err(error) = valid {
            f.invalidate_snapshot();
            self.0.1.send_replace(f.epoch);
            return Err((error, f.epoch));
        }
        if f.scope_changed(&snapshot) {
            let Some(revision) = f.revision.checked_add(1) else {
                f.invalidate_snapshot();
                self.0.1.send_replace(f.epoch);
                return Err((ModelError::Limit, f.epoch));
            };
            f.revision = revision;
        }
        f.snapshot_valid = true;
        f.roots.retain(|id, b| {
            snapshot
                .workspaces
                .iter()
                .any(|w| &w.id == id && w.folder() == b.folder)
        });
        f.workspace_index = snapshot
            .workspaces
            .iter()
            .enumerate()
            .map(|(i, w)| (w.id.clone(), i))
            .collect();
        f.pane_index = snapshot
            .panes
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id.clone(), i))
            .collect();
        f.snapshot = Arc::new(snapshot);
        self.0.1.send_replace(f.epoch);
        Ok(())
    }
    pub fn snapshot(&self) -> Arc<SessionSnapshot> {
        self.0
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .snapshot
            .clone()
    }
    pub fn is_live(&self, epoch: u64) -> bool {
        let f = self.0.0.lock().unwrap_or_else(|p| p.into_inner());
        !f.stopped && f.snapshot_valid && f.epoch == epoch
    }
    pub fn roots(&self) -> BTreeMap<String, RootBinding> {
        self.0
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .roots
            .clone()
    }
    pub async fn aborted(&self, epoch: u64) {
        let mut changed = self.0.1.subscribe();
        loop {
            if !self.is_live(epoch) {
                return;
            }
            if changed.changed().await.is_err() {
                return;
            }
        }
    }
    pub fn publish_roots(
        &self,
        epoch: u64,
        roots: BTreeMap<String, RootBinding>,
    ) -> Result<(), ModelError> {
        let mut f = self.0.0.lock().unwrap_or_else(|p| p.into_inner());
        if !f.snapshot_valid {
            return Err(ModelError::InvalidSnapshot);
        }
        if f.stopped || f.epoch != epoch {
            return Err(ModelError::Stale);
        }
        let roots: BTreeMap<_, _> = roots
            .into_iter()
            .filter(|(id, b)| {
                f.snapshot.workspaces.iter().any(|w| {
                    &w.id == id
                        && w.project_dir.is_some() == b.folder.explicit_project
                        && w.project_dir.as_deref().unwrap_or(&w.cwd) == b.folder.path
                })
            })
            .collect();
        if f.roots != roots {
            let Some(revision) = f.revision.checked_add(1) else {
                f.invalidate_snapshot();
                self.0.1.send_replace(f.epoch);
                return Err(ModelError::Limit);
            };
            f.revision = revision;
        }
        f.roots = roots;
        self.0.1.send_replace(f.epoch);
        Ok(())
    }
    pub fn register(
        &self,
        epoch: u64,
        key: String,
        id: RunId,
        scope: Scope,
        root: Option<String>,
        allow: Vec<Allow>,
    ) -> Result<Authority, ModelError> {
        let mut f = self.0.0.lock().unwrap_or_else(|p| p.into_inner());
        if !f.snapshot_valid {
            return Err(ModelError::InvalidSnapshot);
        }
        if f.stopped || f.epoch != epoch {
            return Err(ModelError::Stale);
        }
        if f.runs.contains_key(&key) {
            return Err(ModelError::Stale);
        }
        if f.runs.len() >= RUNS_MAX {
            return Err(ModelError::Limit);
        }
        if scope == Scope::Project && (root.is_none() || !f.roots.values().any(|b| b.root == root))
        {
            return Err(ModelError::OutOfScope);
        }
        f.runs.insert(
            key.clone(),
            Registered {
                id: id.clone(),
                scope,
                root,
                allow,
            },
        );
        Ok(Authority {
            registry: Arc::downgrade(&self.0),
            epoch,
            key,
            id,
        })
    }
    pub(super) fn admit(
        &self,
        epoch: u64,
        d: &super::reconcile::Desired,
        id: RunId,
        spec: crate::process::LaunchSpec,
        limits: crate::process::ReadLimits,
    ) -> Result<(Authority, crate::process::Process), super::runtime::Error> {
        use super::runtime::Error;
        let mut f = self.0.0.lock().unwrap_or_else(|p| p.into_inner());
        if f.stopped || !f.snapshot_valid || f.epoch != epoch {
            return Err(Error::Stale);
        }
        if d.decision != Decision::Eligible || f.runs.contains_key(&d.key) {
            return Err(Error::Stale);
        }
        if f.children.len() >= RUNS_MAX || f.runs.len() >= RUNS_MAX {
            return Err(Error::Limit);
        }
        if d.scope == Scope::Project
            && (d.root.is_none() || !f.roots.values().any(|b| b.root == d.root))
        {
            return Err(Error::Scope);
        }
        let process = crate::process::spawn_limited_now(spec, limits).map_err(Error::Spawn)?;
        f.children.insert(id.clone(), process.stop_handle());
        f.runs.insert(
            d.key.clone(),
            Registered {
                id: id.clone(),
                scope: d.scope,
                root: d.root.clone(),
                allow: d.entry.allow().to_vec(),
            },
        );
        Ok((
            Authority {
                registry: Arc::downgrade(&self.0),
                epoch,
                key: d.key.clone(),
                id,
            },
            process,
        ))
    }
    pub(super) fn child_finished(&self, id: &RunId) {
        self.0
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .children
            .remove(id);
    }
    pub fn live_children(&self) -> usize {
        self.0
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .children
            .len()
    }
    pub fn completions(&self) -> Vec<crate::process::Completion> {
        self.0
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .children
            .values()
            .map(|c| c.completion())
            .collect()
    }
    pub fn revoke(&self, key: &str, id: &RunId) -> bool {
        let mut f = self.0.0.lock().unwrap_or_else(|p| p.into_inner());
        if f.runs.get(key).is_some_and(|r| &r.id == id) {
            f.runs.remove(key);
            if let Some(child) = f.children.get(id) {
                child.request_stop();
            }
            self.0.1.send_replace(f.epoch);
            true
        } else {
            false
        }
    }
}
#[derive(Clone)]
pub struct Authority {
    registry: Weak<RegistryInner>,
    epoch: u64,
    key: String,
    id: RunId,
}
impl fmt::Debug for Authority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Authority")
            .field("key", &self.key)
            .field("run_id", &self.id)
            .finish_non_exhaustive()
    }
}
impl Authority {
    pub(super) fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn key(&self) -> &str {
        &self.key
    }
    pub fn run_id(&self) -> &RunId {
        &self.id
    }
    pub async fn revoked(&self) {
        let Some(inner) = self.registry.upgrade() else {
            return;
        };
        let mut changed = inner.1.subscribe();
        drop(inner);
        loop {
            if !self.is_current() {
                return;
            }
            if changed.changed().await.is_err() {
                return;
            }
        }
    }
    pub(super) fn panes(&self) -> Result<(Arc<SessionSnapshot>, Vec<usize>, u64), ModelError> {
        let inner = self.registry.upgrade().ok_or(ModelError::Stopped)?;
        let f = inner.0.lock().unwrap_or_else(|p| p.into_inner());
        if f.stopped || !f.snapshot_valid || f.epoch != self.epoch {
            return Err(ModelError::Stale);
        }
        let run = f
            .runs
            .get(&self.key)
            .filter(|r| r.id == self.id)
            .ok_or(ModelError::Stale)?;
        let mut indices = Vec::new();
        indices
            .try_reserve_exact(f.snapshot.panes.len())
            .map_err(|_| ModelError::Limit)?;
        for (i, p) in f.snapshot.panes.iter().enumerate() {
            let Some(w) = f
                .workspace_index
                .get(&p.workspace_id)
                .and_then(|i| f.snapshot.workspaces.get(*i))
            else {
                continue;
            };
            let in_scope = workspace_in_scope(run, w, f.roots.get(&w.id));
            if in_scope {
                indices.push(i);
            }
        }
        Ok((f.snapshot.clone(), indices, f.revision))
    }
    pub fn is_current(&self) -> bool {
        self.with_run(|| ()).is_ok()
    }
    pub(super) fn with_revision<T>(
        &self,
        revision: u64,
        mutation: impl FnOnce() -> T,
    ) -> Result<T, ModelError> {
        let inner = self.registry.upgrade().ok_or(ModelError::Stopped)?;
        let f = inner.0.lock().unwrap_or_else(|p| p.into_inner());
        if f.stopped
            || !f.snapshot_valid
            || f.epoch != self.epoch
            || f.revision != revision
            || !f.runs.get(&self.key).is_some_and(|r| r.id == self.id)
        {
            return Err(ModelError::Stale);
        }
        Ok(mutation())
    }
    pub fn with_run<T>(&self, mutation: impl FnOnce() -> T) -> Result<T, ModelError> {
        self.guarded(None, None, None, mutation)
    }
    pub fn with_pane<T>(&self, pane: &str, mutation: impl FnOnce() -> T) -> Result<T, ModelError> {
        self.guarded(Some(pane), None, None, mutation)
    }
    pub fn with_allow<T>(
        &self,
        pane: Option<&str>,
        allow: Allow,
        mutation: impl FnOnce() -> T,
    ) -> Result<T, ModelError> {
        self.guarded(pane, Some(allow), None, mutation)
    }
    /// Registryの一つのlock内で、現在pane/scope/allowと期待するworkspaceを照合する。
    /// callbackは同期であり、await・Registryへの再入・通知を行わない。
    pub fn with_pane_binding<T>(
        &self,
        pane: &str,
        expected: &Workspace,
        allow: Option<Allow>,
        mutation: impl FnOnce() -> T,
    ) -> Result<T, ModelError> {
        self.guarded(Some(pane), allow, Some(expected), mutation)
    }
    /// 実Registryの現在scopeに含まれるpane IDを同じguard内で参照する。
    /// callback内でRegistryへ再入しない。
    pub fn with_scoped_panes<T>(&self, read: impl FnOnce(&[&str]) -> T) -> Result<T, ModelError> {
        let inner = self.registry.upgrade().ok_or(ModelError::Stopped)?;
        let f = inner.0.lock().unwrap_or_else(|p| p.into_inner());
        if f.stopped || !f.snapshot_valid || f.epoch != self.epoch {
            return Err(ModelError::Stale);
        }
        let run = f
            .runs
            .get(&self.key)
            .filter(|r| r.id == self.id)
            .ok_or(ModelError::Stale)?;
        let panes: Vec<_> = f
            .snapshot
            .panes
            .iter()
            .filter(|pane| {
                f.workspace_index
                    .get(&pane.workspace_id)
                    .and_then(|i| f.snapshot.workspaces.get(*i))
                    .is_some_and(|w| workspace_in_scope(run, w, f.roots.get(&w.id)))
            })
            .map(|pane| pane.id.as_str())
            .collect();
        Ok(read(&panes))
    }
    /// 複数ownerのmetadataを一つのRegistry guardで最後まで検査する。
    /// 同じ実Registryのcurrent Authorityと期待workspaceだけを受け付ける。
    /// callback内ではawait・再入・通知を行わない。空集合はowner情報を含まない。
    pub fn with_pane_bindings<T>(
        bindings: &[(&Authority, &str, &Workspace)],
        mutation: impl FnOnce() -> T,
    ) -> Result<T, ModelError> {
        if bindings.len() > 64 {
            return Err(ModelError::Limit);
        }
        let Some((first, _, _)) = bindings.first() else {
            return Ok(mutation());
        };
        let inner = first.registry.upgrade().ok_or(ModelError::Stopped)?;
        let f = inner.0.lock().unwrap_or_else(|p| p.into_inner());
        for (authority, pane, expected) in bindings {
            if !Weak::ptr_eq(&first.registry, &authority.registry)
                || f.stopped
                || !f.snapshot_valid
                || f.epoch != authority.epoch
            {
                return Err(ModelError::Stale);
            }
            let run = f
                .runs
                .get(&authority.key)
                .filter(|r| r.id == authority.id)
                .ok_or(ModelError::Stale)?;
            let p = f
                .pane_index
                .get(*pane)
                .and_then(|i| f.snapshot.panes.get(*i))
                .ok_or(ModelError::OutOfScope)?;
            let w = f
                .workspace_index
                .get(&p.workspace_id)
                .and_then(|i| f.snapshot.workspaces.get(*i))
                .ok_or(ModelError::OutOfScope)?;
            if *expected != w {
                return Err(ModelError::Stale);
            }
            if !workspace_in_scope(run, w, f.roots.get(&w.id)) {
                return Err(ModelError::OutOfScope);
            }
        }
        Ok(mutation())
    }
    fn guarded<T>(
        &self,
        pane: Option<&str>,
        allow: Option<Allow>,
        expected: Option<&Workspace>,
        mutation: impl FnOnce() -> T,
    ) -> Result<T, ModelError> {
        let inner = self.registry.upgrade().ok_or(ModelError::Stopped)?;
        let f = inner.0.lock().unwrap_or_else(|p| p.into_inner());
        if !f.snapshot_valid || f.stopped || f.epoch != self.epoch {
            return Err(ModelError::Stale);
        }
        let run = f
            .runs
            .get(&self.key)
            .filter(|r| r.id == self.id)
            .ok_or(ModelError::Stale)?;
        if allow.is_some_and(|a| !run.allow.contains(&a)) {
            return Err(ModelError::OutOfScope);
        }
        if let Some(pane) = pane {
            let p = f
                .pane_index
                .get(pane)
                .and_then(|i| f.snapshot.panes.get(*i))
                .ok_or(ModelError::OutOfScope)?;
            let w = f
                .workspace_index
                .get(&p.workspace_id)
                .and_then(|i| f.snapshot.workspaces.get(*i))
                .ok_or(ModelError::OutOfScope)?;
            if expected.is_some_and(|expected| expected != w) {
                return Err(ModelError::Stale);
            }
            if !workspace_in_scope(run, w, f.roots.get(&w.id)) {
                return Err(ModelError::OutOfScope);
            }
        }
        Ok(mutation())
    }
}

#[cfg(test)]
mod revision_tests {
    use super::*;
    #[test]
    fn pane_binding_holds_one_registry_lock_through_callback() {
        let r = Registry::new();
        let workspace = workspace();
        let pane = "00000000-0000-4000-8000-000000000002";
        r.publish(SessionSnapshot {
            workspaces: vec![workspace.clone()],
            panes: vec![Pane {
                id: pane.into(),
                workspace_id: workspace.id.clone(),
                value: serde_json::json!({"id":pane,"workspaceId":workspace.id}),
            }],
        })
        .unwrap();
        let epoch = r.begin().unwrap();
        let a = r
            .register(
                epoch,
                "user:fixture".into(),
                RunId::new().unwrap(),
                Scope::User,
                None,
                vec![],
            )
            .unwrap();
        a.with_pane_binding(pane, &workspace, None, || {
            assert!(matches!(
                r.0.0.try_lock(),
                Err(std::sync::TryLockError::WouldBlock)
            ));
        })
        .unwrap();
        assert!(r.0.0.try_lock().is_ok());
    }
    #[test]
    fn batch_bindings_hold_one_registry_and_reject_foreign_stale_and_changed_workspace() {
        fn fixture(id: RunId) -> (Registry, Authority) {
            let r = Registry::new();
            let w = workspace();
            r.publish(SessionSnapshot {
                workspaces: vec![w.clone()],
                panes: vec![Pane {
                    id: "00000000-0000-4000-8000-000000000002".into(),
                    workspace_id: w.id.clone(),
                    value: serde_json::json!({"id":"00000000-0000-4000-8000-000000000002","workspaceId":w.id}),
                }],
            })
            .unwrap();
            let epoch = r.begin().unwrap();
            let authority = r
                .register(epoch, "user:fixture".into(), id, Scope::User, None, vec![])
                .unwrap();
            (r, authority)
        }
        let (r, a) = fixture(RunId::new().unwrap());
        let (other, b) = fixture(a.run_id().clone());
        let w = workspace();
        let mut calls = 0;
        Authority::with_pane_bindings(&[(&a, "00000000-0000-4000-8000-000000000002", &w)], || {
            assert!(matches!(
                r.0.0.try_lock(),
                Err(std::sync::TryLockError::WouldBlock)
            ));
            calls += 1;
        })
        .unwrap();
        a.with_scoped_panes(|panes| {
            assert_eq!(panes, &["00000000-0000-4000-8000-000000000002"]);
            assert!(r.0.0.try_lock().is_err());
        })
        .unwrap();
        let mut changed = w.clone();
        changed.cwd = "/elsewhere".into();
        assert!(
            Authority::with_pane_bindings(
                &[(&a, "00000000-0000-4000-8000-000000000002", &changed)],
                || calls += 1
            )
            .is_err()
        );
        assert!(
            Authority::with_pane_bindings(
                &[
                    (&a, "00000000-0000-4000-8000-000000000002", &w),
                    (&b, "00000000-0000-4000-8000-000000000002", &w)
                ],
                || calls += 1
            )
            .is_err()
        );
        assert!(Authority::with_pane_bindings(&[(&a, "missing", &w)], || calls += 1).is_err());
        assert!(
            Authority::with_pane_bindings(
                &vec![(&a, "00000000-0000-4000-8000-000000000002", &w); 65],
                || calls += 1
            )
            .is_err()
        );
        r.stop();
        assert!(
            Authority::with_pane_bindings(
                &[(&a, "00000000-0000-4000-8000-000000000002", &w)],
                || calls += 1
            )
            .is_err()
        );
        assert!(a.with_scoped_panes(|_| calls += 1).is_err());
        assert_eq!(calls, 1);
        other.stop();
    }
    fn workspace() -> Workspace {
        Workspace {
            id: "00000000-0000-4000-8000-000000000001".into(),
            cwd: "/repo".into(),
            project_dir: None,
        }
    }
    fn bound_registry() -> Registry {
        let r = Registry::new();
        r.publish(SessionSnapshot {
            workspaces: vec![workspace()],
            panes: vec![],
        })
        .unwrap();
        let epoch = r.begin().unwrap();
        r.publish_roots(
            epoch,
            BTreeMap::from([(
                workspace().id,
                RootBinding {
                    folder: workspace().folder(),
                    root: Some("/repo".into()),
                },
            )]),
        )
        .unwrap();
        r
    }
    fn target() -> super::super::registration::RegistrationTarget {
        super::super::registration::RegistrationTarget::project(workspace().id).unwrap()
    }
    fn attempted(
        r: &Registry,
        condition: WriteCondition<'_>,
    ) -> (bool, super::super::runtime::Error) {
        let mut called = false;
        let error = r
            .admit_write(
                r.epoch(),
                super::super::actions::WriteTicket::test_ticket(r.epoch()),
                condition,
                || {
                    called = true;
                    Err(crate::store::StoreError::InvalidInput)
                },
            )
            .unwrap_err();
        (called, error)
    }
    #[test]
    fn enumerated_registration_binding_becomes_stale_when_registry_stops() {
        let r = bound_registry();
        let targets = r.bound_registration_targets();
        assert_eq!(targets.len(), 1);
        assert!(r.registration_binding_is_current(&targets[0]));
        r.stop();
        assert!(!r.registration_binding_is_current(&targets[0]));
        assert!(r.bound_registration_targets().is_empty());
    }
    #[test]
    fn enumerated_registration_targets_follow_sorted_root_cap_and_first_workspace() {
        use super::super::registration::RegistrationTarget;
        let r = Registry::new();
        let mut workspaces: Vec<_> = (0..33)
            .rev()
            .map(|n| Workspace {
                id: format!("00000000-0000-4000-8000-{n:012x}"),
                cwd: format!("/repo/{n:02}"),
                project_dir: None,
            })
            .collect();
        let first_for_zero = workspaces.last().unwrap().id.clone();
        workspaces.push(Workspace {
            id: "00000000-0000-4000-8000-000000000099".into(),
            cwd: "/repo/00".into(),
            project_dir: None,
        });
        r.publish(SessionSnapshot {
            workspaces: workspaces.clone(),
            panes: vec![],
        })
        .unwrap();
        let epoch = r.begin().unwrap();
        let roots = workspaces
            .iter()
            .map(|w| {
                (
                    w.id.clone(),
                    RootBinding {
                        folder: w.folder(),
                        root: Some(w.cwd.clone()),
                    },
                )
            })
            .collect();
        r.publish_roots(epoch, roots).unwrap();
        let targets = r.bound_registration_targets();
        assert_eq!(targets.len(), ROOTS_MAX);
        assert_eq!(targets.first().unwrap().root(), Some("/repo/00"));
        assert_eq!(targets.last().unwrap().root(), Some("/repo/31"));
        assert_eq!(
            targets.first().unwrap().target(),
            &RegistrationTarget::project(first_for_zero).unwrap()
        );
        assert!(!targets.iter().any(|t| t.root() == Some("/repo/32")));
    }
    #[test]
    fn registration_target_requires_current_membership_and_a_coherent_resolved_binding() {
        use super::super::{registration::RegistrationTarget, runtime::Error};
        let r = bound_registry();
        let bound = r.registration_target(&target()).unwrap();
        assert_eq!(bound.target(), &target());
        assert_eq!(bound.root(), Some("/repo"));
        assert!(!format!("{bound:?}").contains("/repo"));
        assert!(
            r.registration_target(&RegistrationTarget::User)
                .unwrap()
                .root()
                .is_none()
        );
        assert!(matches!(
            r.registration_target(&RegistrationTarget::Project {
                workspace_id: "bad".into()
            }),
            Err(Error::Scope)
        ));
        assert!(matches!(
            r.registration_target(
                &RegistrationTarget::project("00000000-0000-4000-8000-000000000099").unwrap()
            ),
            Err(Error::NotFound)
        ));
        r.publish_roots(
            r.epoch(),
            BTreeMap::from([(
                workspace().id,
                RootBinding {
                    folder: workspace().folder(),
                    root: None,
                },
            )]),
        )
        .unwrap();
        assert!(matches!(
            r.registration_target(&target()),
            Err(Error::TargetUnavailable)
        ));
        r.publish_roots(
            r.epoch(),
            BTreeMap::from([(
                workspace().id,
                RootBinding {
                    folder: workspace().folder(),
                    root: Some("relative".into()),
                },
            )]),
        )
        .unwrap();
        assert!(matches!(
            r.registration_target(&target()),
            Err(Error::Scope)
        ));
        r.publish_roots(
            r.epoch(),
            BTreeMap::from([(
                workspace().id,
                RootBinding {
                    folder: Folder::new("/other".into(), None),
                    root: Some("/other".into()),
                },
            )]),
        )
        .unwrap();
        assert!(matches!(
            r.registration_target(&target()),
            Err(Error::TargetUnavailable)
        ));
        r.stop();
        assert!(matches!(
            r.registration_target(&RegistrationTarget::User),
            Err(Error::Stale)
        ));
    }
    #[test]
    fn registration_admission_rechecks_same_epoch_binding_before_starting_any_write() {
        use super::super::runtime::Error;
        for change in ["root", "folder", "removed", "epoch"] {
            let r = bound_registry();
            let bound = r.registration_target(&target()).unwrap();
            let epoch = r.epoch();
            match change {
                "root" => r
                    .publish_roots(
                        epoch,
                        BTreeMap::from([(
                            workspace().id,
                            RootBinding {
                                folder: workspace().folder(),
                                root: Some("/different".into()),
                            },
                        )]),
                    )
                    .unwrap(),
                "folder" => {
                    let mut w = workspace();
                    w.project_dir = Some("/repo".into());
                    r.publish(SessionSnapshot {
                        workspaces: vec![w.clone()],
                        panes: vec![],
                    })
                    .unwrap();
                    r.publish_roots(
                        epoch,
                        BTreeMap::from([(
                            w.id.clone(),
                            RootBinding {
                                folder: w.folder(),
                                root: Some("/repo".into()),
                            },
                        )]),
                    )
                    .unwrap();
                }
                "removed" => r.publish(SessionSnapshot::default()).unwrap(),
                "epoch" => {
                    r.stop();
                    r.begin().unwrap();
                }
                _ => unreachable!(),
            }
            if change != "epoch" {
                assert_eq!(r.epoch(), epoch);
            }
            let (called, error) = attempted(&r, WriteCondition::Registration(&bound));
            assert!(!called, "{change}");
            assert!(
                matches!(error, Error::StaleRegistration | Error::NotFound),
                "{change}: {error:?}"
            );
        }
    }
    #[test]
    fn registration_admission_does_not_block_unrelated_control_or_prune_rules() {
        use super::super::{registration::RegistrationTarget, runtime::Error};
        let r = bound_registry();
        let project = r.registration_target(&target()).unwrap();
        let user = r.registration_target(&RegistrationTarget::User).unwrap();
        for condition in [
            WriteCondition::Control,
            WriteCondition::Registration(&project),
            WriteCondition::Registration(&user),
            WriteCondition::PruneRoot("/unused"),
        ] {
            let (called, error) = attempted(&r, condition);
            assert!(called);
            assert!(matches!(
                error,
                Error::Store(crate::store::StoreError::InvalidInput)
            ));
        }
        let (called, error) = attempted(&r, WriteCondition::PruneRoot("/repo"));
        assert!(!called);
        assert!(matches!(error, Error::Scope));
        r.publish(SessionSnapshot::default()).unwrap();
        let (called, error) = attempted(&r, WriteCondition::Registration(&user));
        assert!(called);
        assert!(matches!(
            error,
            Error::Store(crate::store::StoreError::InvalidInput)
        ));
    }
    #[test]
    fn exhausted_scope_revision_fails_closed_instead_of_reusing_a_stamp() {
        let r = Registry::new();
        let epoch = r.begin().unwrap();
        let a = r
            .register(
                epoch,
                "user:fixture".into(),
                RunId::new().unwrap(),
                Scope::User,
                None,
                vec![],
            )
            .unwrap();
        r.0.0.lock().unwrap().revision = u64::MAX;
        assert_eq!(
            r.publish(SessionSnapshot {
                workspaces: vec![workspace()],
                panes: vec![]
            })
            .unwrap_err(),
            ModelError::Limit
        );
        assert!(!a.is_current());
        assert!(!r.is_live(epoch));
        let r = Registry::new();
        r.publish(SessionSnapshot {
            workspaces: vec![workspace()],
            panes: vec![],
        })
        .unwrap();
        let epoch = r.begin().unwrap();
        let a = r
            .register(
                epoch,
                "user:fixture".into(),
                RunId::new().unwrap(),
                Scope::User,
                None,
                vec![],
            )
            .unwrap();
        r.0.0.lock().unwrap().revision = u64::MAX;
        assert_eq!(
            r.publish_roots(
                epoch,
                BTreeMap::from([(
                    workspace().id,
                    RootBinding {
                        folder: workspace().folder(),
                        root: Some("/repo".into())
                    }
                )])
            )
            .unwrap_err(),
            ModelError::Limit
        );
        assert!(!a.is_current());
    }
}
