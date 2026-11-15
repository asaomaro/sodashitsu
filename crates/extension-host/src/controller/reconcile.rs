//! Bounded filesystem snapshot and repeated launch checks. This module never
//! spawns: the controller applies approval revocations even on transient passes.
use super::model::{Decision, ROOTS_MAX, Registry, RootBinding};
use crate::{
    registration::{Entry, Scope},
    state::StateLoad,
    store::{
        approval::{ApprovalLoad, ApprovalStore},
        config::{ConfigStore, ProjectLoad},
        edit::{ConfigEditStore, ConfigLocation},
        root::resolve_project_root,
        state::StateStore,
    },
    trust::{self, Decision as TrustDecision, Digest, Lookup},
};
use sodashitsu_persist::{
    Kind,
    operation::{Operation, OperationPool, Outcome},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Clone)]
pub struct Desired {
    pub entry: Entry,
    pub key: String,
    pub digest: Digest,
    pub scope: Scope,
    pub root: Option<String>,
    pub config_path: PathBuf,
    pub decision: Decision,
    pub disabled_by_user: bool,
    pub group_writable: bool,
}
impl fmt::Debug for Desired {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Desired")
            .field("key", &self.key)
            .field("digest", &self.digest)
            .field("decision", &self.decision)
            .finish_non_exhaustive()
    }
}
impl Desired {
    fn new(
        entry: Entry,
        scope: Scope,
        root: Option<String>,
        path: PathBuf,
        state: &StateLoad,
        approvals: &ApprovalLoad,
        group: bool,
    ) -> Result<Self, trust::Error> {
        if entry.scope() != scope {
            return Err(trust::Error::Scope);
        }
        let digest = trust::fingerprint(root.as_deref(), &entry)?;
        let key = trust::instance_key(root.as_deref(), &entry)?;
        let e = &entry;
        let disabled = match state {
            StateLoad::Fail(_) => true,
            StateLoad::Ok(keys) => keys.contains(&key),
        };
        let decision = if !e.enabled() || disabled {
            Decision::Disabled
        } else if scope == Scope::User {
            Decision::Eligible
        } else {
            match approvals.document.lookup(
                root.as_deref().ok_or(trust::Error::Scope)?,
                e.id(),
                digest,
            ) {
                Lookup::Approved => Decision::Eligible,
                Lookup::Denied => Decision::Denied,
                Lookup::Pending { .. } => Decision::Pending,
            }
        };
        Ok(Self {
            entry,
            key,
            digest,
            scope,
            root,
            config_path: path,
            decision,
            disabled_by_user: disabled,
            group_writable: group,
        })
    }
}
#[derive(Clone, Debug)]
pub struct Problem {
    pub scope: Option<Scope>,
    pub path: PathBuf,
    pub message: String,
}
pub struct Pass {
    pub epoch: u64,
    pub desired: Vec<Desired>,
    pub approvals: ApprovalLoad,
    pub problems: Vec<Problem>,
    pub transient: bool,
    pub state_failed: bool,
    pub saw_timeout: bool,
}
impl Pass {
    /// During transient configuration/state failures, preserve the old catalog
    /// but independently revoke every formerly eligible project approval.
    pub fn effective_desired(&self, previous: &[Desired]) -> Vec<Desired> {
        if !self.transient {
            return self.desired.clone();
        }
        previous
            .iter()
            .cloned()
            .map(|mut d| {
                if self.state_failed {
                    d.decision = Decision::Disabled;
                    d.disabled_by_user = true;
                } else if d.scope == Scope::Project && d.decision == Decision::Eligible {
                    d.decision = match self.approvals.document.lookup(
                        d.root.as_deref().unwrap_or(""),
                        d.entry.id(),
                        d.digest,
                    ) {
                        Lookup::Approved => Decision::Eligible,
                        Lookup::Denied => Decision::Denied,
                        Lookup::Pending { .. } => Decision::Pending,
                    };
                }
                d
            })
            .collect()
    }
}
impl fmt::Debug for Pass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pass")
            .field("epoch", &self.epoch)
            .field("desired", &self.desired.len())
            .field("transient", &self.transient)
            .field("saw_timeout", &self.saw_timeout)
            .finish_non_exhaustive()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckError {
    Stale,
    Unsupported,
    Transient,
    Changed,
    Approval,
    Disabled,
    WritePending,
    OutOfScope,
}
impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "extension launch check rejected: {self:?}")
    }
}
impl std::error::Error for CheckError {}
#[derive(Clone)]
pub struct Files {
    registry: Registry,
    pool: OperationPool,
    config: ConfigStore,
    edits: ConfigEditStore,
    approvals: ApprovalStore,
    state: StateStore,
    user_path: PathBuf,
    write_pending: Arc<AtomicBool>,
}
impl Files {
    pub fn new(
        registry: Registry,
        pool: OperationPool,
        state_dir: PathBuf,
        session_root: PathBuf,
    ) -> Result<Self, CheckError> {
        if !state_dir.is_absolute() || !session_root.is_absolute() {
            return Err(CheckError::OutOfScope);
        }
        Ok(Self {
            registry,
            pool: pool.clone(),
            config: ConfigStore::new(pool.clone()),
            edits: ConfigEditStore::new(pool.clone()),
            approvals: ApprovalStore::new(session_root, pool.clone()),
            state: StateStore::new(state_dir.clone(), pool),
            user_path: state_dir.join("extensions.json"),
            write_pending: Arc::default(),
        })
    }
    pub fn registration_store(&self) -> &ConfigEditStore {
        &self.edits
    }
    pub fn user_registration_location(&self) -> ConfigLocation {
        ConfigLocation::User {
            directory: self
                .user_path
                .parent()
                .expect("absolute user file parent")
                .to_owned(),
        }
    }
    pub fn approvals(&self) -> &ApprovalStore {
        &self.approvals
    }
    pub fn state(&self) -> &StateStore {
        &self.state
    }
    pub fn pool(&self) -> &OperationPool {
        &self.pool
    }
    pub fn write_pending(&self) -> bool {
        self.write_pending.load(Ordering::Acquire)
            || self.approvals.is_writing()
            || self.state.is_writing()
            || self.edits.is_writing()
    }
    pub fn reserve_write(&self) -> Result<(), CheckError> {
        self.write_pending
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| ())
            .map_err(|_| CheckError::WritePending)
    }
    /// Release only after a definitive outcome or worker settlement/result recovery.
    pub fn release_write(&self) {
        self.write_pending.store(false, Ordering::Release);
    }
    fn live(&self, epoch: u64) -> Result<(), CheckError> {
        if self.registry.is_live(epoch) {
            Ok(())
        } else {
            Err(CheckError::Stale)
        }
    }
    pub(super) async fn read<T>(
        &self,
        epoch: u64,
        operation: sodashitsu_persist::Result<Operation<T>>,
    ) -> Result<Option<T>, CheckError> {
        self.live(epoch)?;
        let op = match operation {
            Ok(op) => op,
            Err(e) if e.kind == Kind::Unsupported => return Err(CheckError::Unsupported),
            Err(_) => return Ok(None),
        };
        let outcome = tokio::select! {biased;_=self.registry.aborted(epoch)=>return Err(CheckError::Stale),outcome=op.wait()=>outcome};
        self.live(epoch)?;
        match outcome {
            Outcome::Finished(Ok(value)) => Ok(Some(value)),
            Outcome::Finished(Err(e)) if e.kind == Kind::Unsupported => {
                Err(CheckError::Unsupported)
            }
            _ => Ok(None),
        }
    }
    async fn roots(
        &self,
        epoch: u64,
        force: bool,
    ) -> Result<(BTreeMap<String, RootBinding>, bool), CheckError> {
        let snap = self.registry.snapshot();
        let previous = self.registry.roots();
        let mut roots = BTreeMap::new();
        let mut todo = Vec::new();
        let mut saw = false;
        for w in &snap.workspaces {
            let folder = w.folder();
            if !force && previous.get(&w.id).is_some_and(|b| b.folder == folder) {
                roots.insert(w.id.clone(), previous[&w.id].clone());
            } else {
                todo.push(w);
            }
        }
        let work = async {
            for pair in todo.chunks(2) {
                let load = |w: &super::model::Workspace| {
                    let cwd = PathBuf::from(w.project_dir.as_deref().unwrap_or(&w.cwd));
                    let explicit = w.project_dir.is_some();
                    self.read(
                        epoch,
                        self.pool.start(Duration::from_secs(2), move |ctx| {
                            resolve_project_root(ctx, &cwd, explicit)
                        }),
                    )
                };
                let a = load(pair[0]);
                let (a, b) = if pair.len() == 2 {
                    let (a, b) = tokio::join!(a, load(pair[1]));
                    (a?, Some(b?))
                } else {
                    (a.await?, None)
                };
                for (w, result) in [
                    (pair[0], Some(a)),
                    (pair.get(1).copied().unwrap_or(pair[0]), b),
                ]
                .into_iter()
                .filter_map(|(w, r)| r.map(|r| (w, r)))
                {
                    if let Some(root) = result {
                        roots.insert(
                            w.id.clone(),
                            RootBinding {
                                folder: w.folder(),
                                root: root.map(|p| {
                                    p.to_str().expect("resolver guarantees UTF8").to_owned()
                                }),
                            },
                        );
                    } else {
                        saw = true;
                    }
                }
            }
            Ok::<_, CheckError>(())
        };
        match tokio::time::timeout(Duration::from_secs(5), work).await {
            Ok(r) => r?,
            Err(_) => saw = true,
        }
        self.live(epoch)?;
        for w in todo {
            if !roots.contains_key(&w.id) {
                if let Some(old) = previous.get(&w.id).filter(|b| b.folder == w.folder()) {
                    roots.insert(w.id.clone(), old.clone());
                }
                saw = true;
            }
        }
        self.registry
            .publish_roots(epoch, roots.clone())
            .map_err(|_| CheckError::Stale)?;
        Ok((roots, saw))
    }
    pub async fn collect(&self, epoch: u64, force_roots: bool) -> Result<Pass, CheckError> {
        self.live(epoch)?;
        let mut problems = Vec::new();
        let mut transient = false;
        let mut saw = false;
        let user = self
            .read(epoch, self.config.load_user(self.user_path.clone()))
            .await?;
        if user.is_none() {
            transient = true;
            saw = true;
            problems.push(Problem {
                scope: Some(Scope::User),
                path: self.user_path.clone(),
                message: "extension configuration read incomplete".into(),
            });
        }
        let (roots, root_timeout) = self.roots(epoch, force_roots).await?;
        saw |= root_timeout;
        transient |= root_timeout;
        let mut root_list: Vec<_> = roots
            .values()
            .filter_map(|b| b.root.as_ref())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .cloned()
            .collect();
        for root in root_list.iter().skip(ROOTS_MAX) {
            problems.push(Problem {
                scope: Some(Scope::Project),
                path: Path::new(root).join(".soda/extensions.json"),
                message: "project extension roots limit exceeded".into(),
            });
        }
        root_list.truncate(ROOTS_MAX);
        let mut projects = Vec::new();
        for pair in root_list.chunks(2) {
            let load =
                |root: &String| self.read(epoch, self.config.load_project(PathBuf::from(root)));
            let a = load(&pair[0]);
            let (a, b) = if pair.len() == 2 {
                let (a, b) = tokio::join!(a, load(&pair[1]));
                (a?, Some(b?))
            } else {
                (a.await?, None)
            };
            for (root, result) in [(&pair[0], Some(a)), (pair.get(1).unwrap_or(&pair[0]), b)]
                .into_iter()
                .filter_map(|(r, v)| v.map(|v| (r, v)))
            {
                if let Some(p) = result {
                    projects.push((root.clone(), p));
                } else {
                    transient = true;
                    saw = true;
                    problems.push(Problem {
                        scope: Some(Scope::Project),
                        path: Path::new(root).join(".soda/extensions.json"),
                        message: "extension configuration read incomplete".into(),
                    });
                }
            }
        }
        let state = self.read(epoch, self.state.load()).await?;
        if state.is_none() {
            transient = true;
            saw = true;
            problems.push(Problem {
                scope: None,
                path: self.user_path.with_file_name("extension-state.json"),
                message: "extension disabled state read incomplete".into(),
            });
        }
        let approvals = self.read(epoch, self.approvals.load()).await?;
        if approvals.is_none() {
            saw = true;
            problems.push(Problem {
                scope: None,
                path: self.approvals.file_path(),
                message: "extension approvals unavailable; project extensions require approval"
                    .into(),
            });
        }
        let approvals = approvals.unwrap_or_default();
        if let Some(message) = &approvals.problem {
            problems.push(Problem {
                scope: None,
                path: self.approvals.file_path(),
                message: message.clone(),
            });
        }
        let mut desired = Vec::new();
        let state_failed = matches!(state, Some(StateLoad::Fail(_)));
        let state =
            state.unwrap_or_else(|| StateLoad::Fail("extension disabled state unavailable".into()));
        if let StateLoad::Fail(message) = &state {
            problems.push(Problem {
                scope: None,
                path: self.user_path.with_file_name("extension-state.json"),
                message: message.clone(),
            });
        }
        if let Some(user) = user {
            if let Some(message) = user.problem {
                problems.push(Problem {
                    scope: Some(Scope::User),
                    path: self.user_path.clone(),
                    message,
                });
            } else {
                for e in user.entries {
                    match Desired::new(
                        e,
                        Scope::User,
                        None,
                        self.user_path.clone(),
                        &state,
                        &approvals,
                        false,
                    ) {
                        Ok(entry) => desired.push(entry),
                        Err(error) => problems.push(Problem {
                            scope: Some(Scope::User),
                            path: self.user_path.clone(),
                            message: error.to_string(),
                        }),
                    }
                }
            }
        }
        for (root, project) in projects {
            let ProjectLoad {
                config,
                path,
                group_writable,
            } = project;
            if let Some(message) = config.problem {
                problems.push(Problem {
                    scope: Some(Scope::Project),
                    path,
                    message,
                });
            } else {
                for e in config.entries {
                    match Desired::new(
                        e,
                        Scope::Project,
                        Some(root.clone()),
                        path.clone(),
                        &state,
                        &approvals,
                        group_writable,
                    ) {
                        Ok(entry) => desired.push(entry),
                        Err(error) => problems.push(Problem {
                            scope: Some(Scope::Project),
                            path: path.clone(),
                            message: error.to_string(),
                        }),
                    }
                }
            }
        }
        self.live(epoch)?;
        Ok(Pass {
            epoch,
            desired,
            approvals,
            problems,
            transient,
            state_failed,
            saw_timeout: saw,
        })
    }
    /// Detection only. Actions applies approved-only revocations through the
    /// one reserved write slot, then re-reads approvals before using the result.
    pub async fn prune_candidates(
        &self,
        epoch: u64,
        approvals: &ApprovalLoad,
    ) -> Result<Vec<(String, String)>, CheckError> {
        use sodashitsu_persist::file;
        let snapshot = self.registry.snapshot();
        let roots = self.registry.roots();
        if snapshot
            .workspaces
            .iter()
            .any(|w| !roots.contains_key(&w.id))
        {
            return Ok(Vec::new());
        }
        let open: BTreeSet<_> = roots.values().filter_map(|b| b.root.as_deref()).collect();
        let candidates: BTreeSet<_> = approvals
            .document
            .records()
            .iter()
            .filter(|r| matches!(r.decision(), TrustDecision::Approved { .. }))
            .map(|r| r.root())
            .filter(|root| {
                !open.contains(root)
                    && !snapshot.workspaces.iter().any(|w| {
                        w.cwd == *root
                            || w.cwd
                                .starts_with(&format!("{}/", root.trim_end_matches('/')))
                    })
            })
            .collect();
        let mut result = Vec::new();
        for root in candidates {
            let path = PathBuf::from(root);
            let gone = self
                .read(
                    epoch,
                    self.pool.start(Duration::from_secs(2), move |ctx| {
                        match file::metadata(ctx, &path) {
                            Ok(_) => Ok(false),
                            Err(e) if matches!(e.os_code, Some(2 | 20)) => match path.parent() {
                                Some(parent) => match file::metadata(ctx, parent) {
                                    Ok(_) => Ok(true),
                                    Err(e) if matches!(e.os_code, Some(2 | 20)) => Ok(false),
                                    Err(e) => Err(e),
                                },
                                None => Ok(false),
                            },
                            Err(e) => Err(e),
                        }
                    }),
                )
                .await?;
            if gone == Some(true) {
                result.extend(
                    approvals
                        .document
                        .records()
                        .iter()
                        .filter(|r| {
                            r.root() == root
                                && matches!(r.decision(), TrustDecision::Approved { .. })
                        })
                        .map(|r| (r.root().to_owned(), r.id().to_owned())),
                );
            }
        }
        Ok(result)
    }
    /// Each call reads actual files. Call again after blocking launch preparation.
    pub async fn recheck(&self, epoch: u64, d: &Desired) -> Result<Entry, CheckError> {
        self.live(epoch)?;
        if self.write_pending() {
            return Err(CheckError::WritePending);
        }
        if d.decision != Decision::Eligible {
            return Err(CheckError::Disabled);
        }
        let config = match d.scope {
            Scope::User => {
                self.read(epoch, self.config.load_user(self.user_path.clone()))
                    .await?
            }
            Scope::Project => {
                let root = d.root.as_deref().ok_or(CheckError::OutOfScope)?;
                if !self
                    .registry
                    .roots()
                    .values()
                    .any(|b| b.root.as_deref() == Some(root))
                {
                    return Err(CheckError::OutOfScope);
                }
                self.read(epoch, self.config.load_project(root.into()))
                    .await?
                    .map(|p| p.config)
            }
        }
        .ok_or(CheckError::Transient)?;
        let entry = config
            .entries
            .into_iter()
            .find(|e| e.id() == d.entry.id())
            .filter(|_| config.problem.is_none())
            .ok_or(CheckError::Changed)?;
        if trust::fingerprint(d.root.as_deref(), &entry).map_err(|_| CheckError::Changed)?
            != d.digest
        {
            return Err(CheckError::Changed);
        }
        if d.scope == Scope::Project {
            let approvals = self
                .read(epoch, self.approvals.load())
                .await?
                .ok_or(CheckError::Approval)?;
            if !matches!(
                approvals
                    .document
                    .lookup(d.root.as_deref().unwrap(), entry.id(), d.digest),
                Lookup::Approved
            ) {
                return Err(CheckError::Approval);
            }
        }
        match self
            .read(epoch, self.state.load())
            .await?
            .ok_or(CheckError::Transient)?
        {
            StateLoad::Fail(_) => return Err(CheckError::Disabled),
            StateLoad::Ok(keys) if keys.contains(&d.key) => {
                return Err(CheckError::Disabled);
            }
            _ => {}
        }
        self.live(epoch)?;
        if self.write_pending() {
            return Err(CheckError::WritePending);
        }
        Ok(entry)
    }
}
