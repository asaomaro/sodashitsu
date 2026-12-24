//! Confirmed local worktree identities used by every graph placement operation.
use crate::runtime::git_history::{
    Failure,
    graph_identity::{Probe, WorktreeIdentity},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::{StreamExt, stream};
use sha2::{Digest, Sha256};
use sodashitsu_domain::{
    SessionDocument,
    graph_layout::{Top, local_members},
};
use sodashitsu_persist::operation::{Context, OperationPool, Outcome};
use sodashitsu_pty::ObservationProbe;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn path_bytes(path: &Path) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().to_vec()
    }
    #[cfg(not(unix))]
    {
        path.to_string_lossy().as_bytes().to_vec()
    }
}
use tokio::sync::oneshot;
use uuid::Uuid;

const RESCAN: Duration = Duration::from_secs(5);
const QUERY_BUDGET: Duration = Duration::from_millis(650);
const RECHECK_BUDGET: Duration = Duration::from_millis(125);

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Origin {
    pub(super) workspace: Uuid,
    pub(super) terminal: Option<(Uuid, Uuid)>,
    pub(super) cwd_hint: Option<PathBuf>,
    pub(super) opened: PathBuf,
}

#[derive(Clone)]
pub(super) struct Target {
    pub(super) origin: Origin,
    pub(super) terminal: Option<ObservationProbe>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum LocationSource {
    Configured,
    Osc7,
    Foreground,
}

impl Target {
    pub(super) fn directory(&self, deadline: Instant) -> (PathBuf, LocationSource) {
        if let Some(terminal) = &self.terminal
            && let Ok(directory) = terminal.working_directory(deadline)
        {
            return (directory, LocationSource::Foreground);
        }
        if let Some(hint) = &self.origin.cwd_hint {
            return (hint.clone(), LocationSource::Osc7);
        }
        (self.origin.opened.clone(), LocationSource::Configured)
    }

    fn discover(
        self,
        git: &Probe,
        context: &Context,
        previous: Option<Cached>,
        located: oneshot::Sender<(PathBuf, LocationSource)>,
        strict: bool,
    ) -> Reading {
        let (directory, source) = self.directory(context.deadline());
        // Each request selects the best available source. Its later rechecks
        // must meet that source, even if the next request can use a fallback.
        if let Some(previous) = previous
            && previous.directory == directory
            && previous.rescan_at > Instant::now()
        {
            return Reading {
                origin: self.origin,
                directory,
                source,
                result: Ok(previous.identity),
                rescan_at: previous.rescan_at,
            };
        }
        // Keep the verified directory even if Git consumes the rest of the budget.
        let _ = located.send((directory.clone(), source));
        let result = if strict {
            git.identify_worktree(context, &directory)
        } else {
            git.identify(context, &directory)
        };
        let (after, after_source) = self.directory(context.deadline());
        let verified = after_source >= source;
        let stable = after == directory && verified;
        let now = Instant::now();
        Reading {
            origin: self.origin,
            directory: if verified { after } else { directory },
            source: source.max(after_source),
            result: if stable {
                result
            } else {
                Err(Failure::Changed)
            },
            rescan_at: if verified && !stable {
                now
            } else {
                now + RESCAN
            },
        }
    }
}

pub(super) struct Reading {
    origin: Origin,
    directory: PathBuf,
    source: LocationSource,
    result: Result<Option<WorktreeIdentity>, Failure>,
    rescan_at: Instant,
}

pub(super) struct Location {
    origin: Origin,
    directory: PathBuf,
    source: LocationSource,
}

#[derive(Clone)]
struct Cached {
    directory: PathBuf,
    source: LocationSource,
    identity: Option<WorktreeIdentity>,
    rescan_at: Instant,
    strict_directory: PathBuf,
    strict_identity: Option<WorktreeIdentity>,
    strict_confirmed: bool,
    strict_rescan_at: Instant,
    strict_source: LocationSource,
}

struct Entry {
    origin: Origin,
    cached: Cached,
    rank: u64,
    ranked_worktree: Option<PathBuf>,
    strict_rank: u64,
    strict_ranked_worktree: Option<PathBuf>,
}

pub(super) struct Worktrees {
    git: Probe,
    pub(super) operations: OperationPool,
    rechecks: OperationPool,
    entries: BTreeMap<Uuid, Entry>,
    next_rank: u64,
    cursor: usize,
    strict_cursor: usize,
}

impl Worktrees {
    pub(super) fn new() -> Self {
        Self {
            git: Probe::detect(std::env::var_os("PATH").as_deref()),
            operations: OperationPool::new(),
            rechecks: OperationPool::new(),
            entries: BTreeMap::new(),
            next_rank: 0,
            cursor: 0,
            strict_cursor: 0,
        }
    }

    /// Perform an uncached two-sided transfer check under one bounded operation.
    pub(super) async fn transfer_identity(
        &self,
        left: Target,
        right: Target,
        left_cwd: PathBuf,
        right_cwd: PathBuf,
    ) -> Result<([u8; 32], bool), Failure> {
        let git = self.git.clone();
        let operation = self
            .operations
            .start(Duration::from_secs(2), move |context| {
                let read = |target: Target| {
                    let (directory, source) = target.directory(context.deadline());
                    let identity = git.identify_worktree(context, &directory)?;
                    let (after, after_source) = target.directory(context.deadline());
                    if directory != after || source != after_source {
                        return Err(Failure::Changed);
                    }
                    Ok((target.origin, directory, source, identity))
                };
                let left_read = read(left.clone());
                let right_read = read(right.clone());
                let stable = |target: &Target,
                              reading: &Result<
                    (Origin, PathBuf, LocationSource, Option<WorktreeIdentity>),
                    Failure,
                >| {
                    reading.as_ref().is_ok_and(|(_, directory, source, _)| {
                        target.directory(context.deadline()) == (directory.clone(), *source)
                    })
                };
                if !stable(&left, &left_read) || !stable(&right, &right_read) {
                    return Ok((Err(Failure::Changed), Err(Failure::Changed)));
                }
                Ok((left_read, right_read))
            })
            .map_err(|_| Failure::Failed)?;
        let (left, right) = match operation.wait().await {
            Outcome::Finished(Ok(value)) => value,
            _ => return Err(Failure::Failed),
        };
        let (lo, ld, ls, li) = left?;
        let (ro, rd, rs, ri) = right?;
        let compatible = match (&li, &ri) {
            (Some(a), Some(b)) => a == b,
            (None, None) => left_cwd == right_cwd,
            _ => false,
        };
        let mut hash = Sha256::new();
        hash.update(b"sodashitsu:transfer-worktree:v1\0");
        for (origin, dir, source, identity) in [(lo, ld, ls, li), (ro, rd, rs, ri)] {
            hash.update(origin.workspace.as_bytes());
            if let Some((pane, run)) = origin.terminal {
                hash.update([1]);
                hash.update(pane.as_bytes());
                hash.update(run.as_bytes());
            } else {
                hash.update([0]);
            }
            for path in [Some(origin.opened), origin.cwd_hint, Some(dir)] {
                let bytes = path.as_ref().map_or_else(Vec::new, |p| path_bytes(p));
                hash.update((bytes.len() as u64).to_be_bytes());
                hash.update(&bytes);
            }
            hash.update([source as u8]);
            if let Some(identity) = identity {
                hash.update([1]);
                for path in [identity.common, identity.worktree] {
                    let bytes = path_bytes(&path);
                    hash.update((bytes.len() as u64).to_be_bytes());
                    hash.update(&bytes);
                }
            } else {
                hash.update([0]);
            }
        }
        Ok((hash.finalize().into(), compatible))
    }

    pub(super) fn start(
        &mut self,
        targets: &[Target],
        deadline: Instant,
    ) -> Option<impl Future<Output = Vec<Reading>> + use<>> {
        self.start_inner(targets, deadline, false)
    }

    pub(super) fn start_strict(
        &mut self,
        targets: &[Target],
        deadline: Instant,
    ) -> Option<impl Future<Output = Vec<Reading>> + use<>> {
        self.start_inner(targets, deadline, true)
    }

    fn start_inner(
        &mut self,
        targets: &[Target],
        deadline: Instant,
        strict: bool,
    ) -> Option<impl Future<Output = Vec<Reading>> + use<>> {
        let current: std::collections::BTreeSet<_> = targets
            .iter()
            .map(|target| target.origin.workspace)
            .collect();
        self.entries
            .retain(|workspace, _| current.contains(workspace));
        let now = Instant::now();
        let mut pending: Vec<_> = targets
            .iter()
            .filter_map(|target| {
                let previous = self
                    .entries
                    .get(&target.origin.workspace)
                    .filter(|entry| entry.origin == target.origin);
                if !strict
                    && target.terminal.is_none()
                    && previous.is_some_and(|entry| entry.cached.rescan_at > now)
                {
                    return None;
                }
                Some((
                    target.clone(),
                    if strict {
                        None
                    } else {
                        previous.map(|entry| entry.cached.clone())
                    },
                ))
            })
            .collect();
        let timeout = deadline.saturating_duration_since(now).min(QUERY_BUDGET);
        if pending.is_empty() || timeout.is_zero() {
            return None;
        }
        // Rotate the starting point when slow workspaces consume a whole budget.
        let cursor = if strict {
            &mut self.strict_cursor
        } else {
            &mut self.cursor
        };
        let start = *cursor % pending.len();
        pending.rotate_left(start);
        *cursor = cursor.wrapping_add(1);
        let git = self.git.clone();
        let operations = self.operations.clone();
        let deadline = now + timeout;
        Some(async move {
            stream::iter(pending)
                .map(move |(target, previous)| {
                    let git = git.clone();
                    let operations = operations.clone();
                    async move {
                        let left = deadline.saturating_duration_since(Instant::now());
                        let origin = target.origin.clone();
                        let (located, mut directory) = oneshot::channel();
                        let operation = operations
                            .start(left, move |context| {
                                Ok(target.discover(&git, context, previous, located, strict))
                            })
                            .ok()?;
                        match operation.wait().await {
                            Outcome::Finished(Ok(reading)) => Some(reading),
                            _ => directory
                                .try_recv()
                                .ok()
                                .map(|(directory, source)| Reading {
                                    origin,
                                    directory,
                                    source,
                                    result: Err(Failure::Changed),
                                    rescan_at: Instant::now() + RESCAN,
                                }),
                        }
                    }
                })
                .buffer_unordered(2)
                .filter_map(std::future::ready)
                .collect()
                .await
        })
    }

    pub(super) fn adopt(&mut self, readings: Vec<Reading>, targets: &[Target]) {
        self.adopt_inner(readings, targets, false);
    }
    pub(super) fn adopt_strict(&mut self, readings: Vec<Reading>, targets: &[Target]) {
        self.adopt_inner(readings, targets, true);
    }
    fn adopt_inner(&mut self, readings: Vec<Reading>, targets: &[Target], strict: bool) {
        let by_workspace: BTreeMap<_, _> = readings
            .into_iter()
            .map(|reading| (reading.origin.workspace, reading))
            .collect();
        let mut readings = by_workspace;
        // Workspace order, never subprocess completion order, breaks simultaneous ties.
        for target in targets {
            let id = target.origin.workspace;
            let Some(reading) = readings
                .remove(&id)
                .filter(|reading| reading.origin == target.origin)
            else {
                continue;
            };
            let previous = self.entries.get(&id);
            if strict {
                let prior = previous.filter(|entry| entry.origin == reading.origin);
                let strict_prior =
                    prior.filter(|entry| entry.cached.strict_directory == reading.directory);
                let confirmed = reading.result.is_ok();
                let identity = reading.result.ok().flatten();
                let strict_ranked_worktree =
                    identity.as_ref().map(|i| i.worktree.clone()).or_else(|| {
                        if confirmed {
                            None
                        } else {
                            strict_prior.and_then(|entry| entry.strict_ranked_worktree.clone())
                        }
                    });
                let strict_rank = if let Some(entry) = strict_prior
                    && entry.strict_ranked_worktree == strict_ranked_worktree
                {
                    entry.strict_rank
                } else if let Some(entry) = prior
                    && entry.ranked_worktree == strict_ranked_worktree
                {
                    entry.rank
                } else {
                    self.next_rank = self.next_rank.saturating_add(1);
                    self.next_rank
                };
                let mut cached = prior.map(|entry| entry.cached.clone()).unwrap_or(Cached {
                    directory: reading.directory.clone(),
                    source: reading.source,
                    identity: None,
                    rescan_at: Instant::now(),
                    strict_directory: reading.directory.clone(),
                    strict_identity: None,
                    strict_confirmed: false,
                    strict_rescan_at: Instant::now(),
                    strict_source: reading.source,
                });
                cached.strict_directory = reading.directory.clone();
                cached.strict_identity = identity;
                cached.strict_confirmed = confirmed;
                cached.strict_rescan_at = reading.rescan_at;
                cached.strict_source = reading.source;
                let rank = prior.map_or(strict_rank, |entry| entry.rank);
                let ranked_worktree = prior.and_then(|entry| entry.ranked_worktree.clone());
                self.entries.insert(
                    id,
                    Entry {
                        origin: reading.origin,
                        cached,
                        rank,
                        ranked_worktree,
                        strict_rank,
                        strict_ranked_worktree,
                    },
                );
                continue;
            }
            let unavailable = reading.result.is_err();
            let identity = reading.result.unwrap_or_else(|_| {
                previous
                    .filter(|entry| {
                        entry.origin == reading.origin
                            && entry.cached.directory == reading.directory
                    })
                    .and_then(|entry| entry.cached.identity.clone())
            });
            let ranked_worktree = identity
                .as_ref()
                .map(|identity| identity.worktree.clone())
                .or_else(|| {
                    previous
                        .filter(|_| unavailable)
                        .and_then(|entry| entry.ranked_worktree.clone())
                });
            let rank = if let Some(entry) = previous
                && entry.ranked_worktree == ranked_worktree
            {
                entry.rank
            } else {
                self.next_rank = self.next_rank.saturating_add(1);
                self.next_rank
            };
            let previous_strict = previous.filter(|entry| entry.origin == reading.origin);
            let strict_rank = previous_strict.map_or(rank, |entry| entry.strict_rank);
            let strict_ranked_worktree =
                previous_strict.and_then(|entry| entry.strict_ranked_worktree.clone());
            let strict_identity =
                previous_strict.and_then(|entry| entry.cached.strict_identity.clone());
            let strict_confirmed = previous_strict.is_some_and(|entry| {
                entry.cached.strict_confirmed && entry.cached.strict_directory == reading.directory
            });
            let strict_directory = previous_strict.map_or_else(
                || reading.directory.clone(),
                |entry| entry.cached.strict_directory.clone(),
            );
            let strict_rescan_at =
                previous_strict.map_or(Instant::now(), |entry| entry.cached.strict_rescan_at);
            let strict_source =
                previous_strict.map_or(reading.source, |entry| entry.cached.strict_source);
            self.entries.insert(
                id,
                Entry {
                    origin: reading.origin,
                    rank,
                    ranked_worktree,
                    strict_rank,
                    strict_ranked_worktree,
                    cached: Cached {
                        directory: reading.directory,
                        source: reading.source,
                        identity,
                        rescan_at: reading.rescan_at,
                        strict_directory,
                        strict_identity,
                        strict_confirmed,
                        strict_rescan_at,
                        strict_source,
                    },
                },
            );
        }
    }

    pub(super) fn recheck(
        &self,
        targets: &[Target],
        deadline: Instant,
    ) -> Option<impl Future<Output = Vec<Location>> + use<>> {
        let live: Vec<_> = targets
            .iter()
            .filter(|target| target.terminal.is_some())
            .cloned()
            .collect();
        if live.is_empty() {
            return None;
        }
        let deadline = deadline.min(Instant::now() + RECHECK_BUDGET);
        let pool = self.rechecks.clone();
        Some(async move {
            stream::iter(live)
                .map(move |target| {
                    let pool = pool.clone();
                    async move {
                        let remaining = deadline.saturating_duration_since(Instant::now());
                        let operation = pool
                            .start(remaining, move |context| {
                                let (directory, source) = target.directory(context.deadline());
                                Ok(Location {
                                    origin: target.origin,
                                    directory,
                                    source,
                                })
                            })
                            .ok()?;
                        match operation.wait().await {
                            Outcome::Finished(Ok(location)) => Some(location),
                            _ => None,
                        }
                    }
                })
                .buffer_unordered(2)
                .filter_map(std::future::ready)
                .collect()
                .await
        })
    }

    pub(super) fn observe_locations(
        &mut self,
        locations: Vec<Location>,
        targets: &[Target],
    ) -> (bool, bool) {
        let mut unchecked: BTreeMap<_, _> = targets
            .iter()
            .filter(|target| target.terminal.is_some())
            .map(|target| (target.origin.workspace, &target.origin))
            .collect();
        let mut changed = false;
        for location in locations {
            let id = location.origin.workspace;
            if unchecked.get(&id) == Some(&&location.origin)
                && let Some(entry) = self.entries.get_mut(&id)
                && location.origin == entry.origin
                && location.source >= entry.cached.source
            {
                unchecked.remove(&id);
                entry.cached.source = location.source;
                if location.directory != entry.cached.directory {
                    entry.cached.directory = location.directory;
                    entry.cached.identity = None;
                    entry.cached.strict_confirmed = false;
                    entry.cached.rescan_at = Instant::now();
                    changed = true;
                }
            }
        }
        (changed, unchecked.is_empty())
    }

    pub(super) fn observe_strict_locations(
        &mut self,
        locations: Vec<Location>,
        targets: &[Target],
    ) -> (bool, bool) {
        let mut unchecked: BTreeMap<_, _> = targets
            .iter()
            .filter(|target| target.terminal.is_some())
            .map(|target| (target.origin.workspace, &target.origin))
            .collect();
        let mut changed = false;
        for location in locations {
            let id = location.origin.workspace;
            if unchecked.get(&id) == Some(&&location.origin)
                && let Some(entry) = self.entries.get_mut(&id)
                && location.origin == entry.origin
                && location.source >= entry.cached.strict_source
            {
                unchecked.remove(&id);
                if location.directory != entry.cached.strict_directory {
                    entry.cached.strict_confirmed = false;
                    changed = true;
                }
            }
        }
        (changed, unchecked.is_empty())
    }

    pub(super) fn invalidate_strict_certainty(&mut self, targets: &[Target]) {
        for target in targets {
            if let Some(entry) = self.entries.get_mut(&target.origin.workspace) {
                entry.cached.strict_confirmed = false;
            }
        }
    }

    pub(super) fn strict_facts(
        &self,
        targets: &[Target],
    ) -> Option<Vec<sodashitsu_protocol::workspace_organization::WorkspaceFact>> {
        let mut representatives = BTreeMap::<&Path, (u64, Uuid)>::new();
        for target in targets {
            let entry = self.entries.get(&target.origin.workspace)?;
            if entry.origin != target.origin
                || !entry.cached.strict_confirmed
                || entry.cached.strict_rescan_at <= Instant::now()
            {
                return None;
            }
            if let Some(identity) = &entry.cached.strict_identity {
                let candidate = (entry.strict_rank, target.origin.workspace);
                representatives
                    .entry(&identity.worktree)
                    .and_modify(|prior| *prior = (*prior).min(candidate))
                    .or_insert(candidate);
            }
        }
        Some(
            targets
                .iter()
                .map(|target| {
                    let entry = &self.entries[&target.origin.workspace];
                    let identity = entry.cached.strict_identity.as_ref();
                    let key = |p: &Path| URL_SAFE_NO_PAD.encode(Sha256::digest(path_bytes(p)));
                    sodashitsu_protocol::workspace_organization::WorkspaceFact {
                        workspace_id: target.origin.workspace,
                        repo_key: identity.map(|i| key(&i.common)),
                        worktree_key: identity.map(|i| key(&i.worktree)),
                        is_main: identity.map(|i| i.common == i.worktree),
                        representative: identity.is_none_or(|i| {
                            representatives
                                .get(i.worktree.as_path())
                                .is_some_and(|(_, id)| *id == target.origin.workspace)
                        }),
                        branch: None,
                    }
                })
                .collect(),
        )
    }

    /// Bind the selected strict worktree records to the current metadata directories.
    /// Paths stay inside the worker; only a digest crosses into the confirmation.
    pub(super) async fn strict_metadata_evidence(
        &self,
        targets: &[Target],
        selected: &[Uuid],
    ) -> Result<[u8; 32], Failure> {
        let mut records = Vec::with_capacity(selected.len());
        for id in selected {
            let target = targets
                .iter()
                .find(|target| target.origin.workspace == *id)
                .ok_or(Failure::Changed)?;
            let entry = self.entries.get(id).ok_or(Failure::Changed)?;
            if entry.origin != target.origin
                || !entry.cached.strict_confirmed
                || entry.cached.strict_rescan_at <= Instant::now()
            {
                return Err(Failure::Changed);
            }
            let identity = entry
                .cached
                .strict_identity
                .clone()
                .ok_or(Failure::Changed)?;
            records.push((target.clone(), identity));
        }
        let git = self.git.clone();
        let operation = self
            .operations
            .start(Duration::from_secs(2), move |context| {
                let result = (|| -> std::result::Result<[u8; 32], Failure> {
                    use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};
                    let mut hash = Sha256::new();
                    hash.update(b"sodashitsu:linked-workspace-metadata:v1\0");
                    for (target, expected) in records {
                        let (directory, source) = target.directory(context.deadline());
                        let common = ParentDir::open_with_policy(
                            context,
                            &expected.common,
                            DirectoryPolicy::project(),
                        )
                        .map_err(|_| Failure::Changed)?;
                        let worktree = ParentDir::open_with_policy(
                            context,
                            &expected.worktree,
                            DirectoryPolicy::project(),
                        )
                        .map_err(|_| Failure::Changed)?;
                        if git.identify_worktree(context, &directory)? != Some(expected.clone()) {
                            return Err(Failure::Changed);
                        }
                        common
                            .verify_current(context)
                            .map_err(|_| Failure::Changed)?;
                        worktree
                            .verify_current(context)
                            .map_err(|_| Failure::Changed)?;
                        if target.directory(context.deadline()) != (directory, source) {
                            return Err(Failure::Changed);
                        }
                        hash.update(target.origin.workspace.as_bytes());
                        for metadata in [common.identity(), worktree.identity()] {
                            hash.update(metadata.device.to_be_bytes());
                            hash.update(metadata.inode.to_be_bytes());
                        }
                    }
                    Ok(hash.finalize().into())
                })();
                Ok(result)
            })
            .map_err(|_| Failure::Failed)?;
        match operation.wait().await {
            Outcome::Finished(Ok(result)) => result,
            _ => Err(Failure::Failed),
        }
    }

    pub(super) fn topology(&self, document: &SessionDocument, targets: &[Target]) -> Vec<Top> {
        self.topology_inner(document, targets, false)
    }
    pub(super) fn strict_topology(
        &self,
        document: &SessionDocument,
        targets: &[Target],
    ) -> Vec<Top> {
        self.topology_inner(document, targets, true)
    }
    fn topology_inner(
        &self,
        document: &SessionDocument,
        targets: &[Target],
        strict: bool,
    ) -> Vec<Top> {
        let mut representatives = BTreeMap::<&Path, (u64, Uuid)>::new();
        let mut identities = BTreeMap::new();
        for target in targets {
            let id = target.origin.workspace;
            if let Some(entry) = self
                .entries
                .get(&id)
                .filter(|entry| entry.origin == target.origin)
                && let Some(identity) = if strict {
                    &entry.cached.strict_identity
                } else {
                    &entry.cached.identity
                }
            {
                identities.insert(id, identity);
                let candidate = (
                    if strict {
                        entry.strict_rank
                    } else {
                        entry.rank
                    },
                    id,
                );
                representatives
                    .entry(&identity.worktree)
                    .and_modify(|prior| *prior = (*prior).min(candidate))
                    .or_insert(candidate);
            }
        }
        let mut output = Vec::new();
        let mut groups = BTreeMap::<&Path, (usize, Vec<_>)>::new();
        for member in local_members(document) {
            let id = member.workspace_id;
            let identity = identities.get(&id).copied().filter(|identity| {
                representatives
                    .get(identity.worktree.as_path())
                    .is_some_and(|&(_, rep)| rep == id)
            });
            if let Some(identity) = identity {
                let (_, members) = groups.entry(&identity.common).or_insert_with(|| {
                    let index = output.len();
                    output.push(None);
                    (index, Vec::new())
                });
                let linked = identity.worktree != identity.common;
                members.push((linked, member));
            } else {
                output.push(Some(Top::Workspace(member)));
            }
        }
        for (common, (index, mut members)) in groups {
            if members.len() == 1 {
                output[index] = members.pop().map(|(_, member)| Top::Workspace(member));
            } else {
                members.sort_by_key(|&(linked, _)| linked);
                let key = URL_SAFE_NO_PAD.encode(Sha256::digest(path_bytes(&common)));
                output[index] = Some(Top::Worktree {
                    key,
                    members: members.into_iter().map(|(_, member)| member).collect(),
                });
            }
        }
        output.into_iter().flatten().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_domain::{Snapshot, Workspace};

    fn target(workspace: &Workspace) -> Target {
        Target {
            origin: Origin {
                workspace: workspace.id,
                terminal: None,
                cwd_hint: None,
                opened: workspace.cwd.clone().into(),
            },
            terminal: None,
        }
    }

    fn reading(target: &Target, worktree: &str) -> Reading {
        Reading {
            origin: target.origin.clone(),
            directory: target.origin.opened.clone(),
            source: LocationSource::Configured,
            result: Ok(Some(WorktreeIdentity {
                common: "/repo/.git".into(),
                worktree: worktree.into(),
            })),
            rescan_at: Instant::now() + RESCAN,
        }
    }

    fn group_members(tops: &[Top]) -> Vec<Uuid> {
        tops.iter()
            .find_map(|top| match top {
                Top::Worktree { members, .. } => {
                    Some(members.iter().map(|row| row.workspace_id).collect())
                }
                Top::Workspace(_) => None,
            })
            .unwrap_or_default()
    }

    #[test]
    fn strict_facts_distinguish_non_repo_and_failed_probe() {
        let workspace = Workspace::single("/outside".into(), "/bin/sh".into()).unwrap();
        let target = target(&workspace);
        let mut trees = Worktrees::new();
        trees.adopt_strict(
            vec![Reading {
                origin: target.origin.clone(),
                directory: target.origin.opened.clone(),
                source: LocationSource::Configured,
                result: Ok(None),
                rescan_at: Instant::now() + RESCAN,
            }],
            std::slice::from_ref(&target),
        );
        assert!(
            trees.strict_facts(std::slice::from_ref(&target)).unwrap()[0]
                .repo_key
                .is_none()
        );
        trees.adopt_strict(
            vec![Reading {
                origin: target.origin.clone(),
                directory: target.origin.opened.clone(),
                source: LocationSource::Configured,
                result: Err(Failure::Changed),
                rescan_at: Instant::now() + RESCAN,
            }],
            std::slice::from_ref(&target),
        );
        assert!(trees.strict_facts(std::slice::from_ref(&target)).is_none());
        assert!(!trees.entries[&workspace.id].cached.strict_confirmed);
    }

    #[test]
    fn strict_directory_change_preserves_graph_cache_on_success_and_failure() {
        let workspace = Workspace::single("/original".into(), "/bin/sh".into()).unwrap();
        let target = target(&workspace);
        let targets = std::slice::from_ref(&target);
        let mut trees = Worktrees::new();
        trees.adopt(
            vec![reading(&target, "/repo/.git/worktrees/original")],
            targets,
        );
        let entry = &trees.entries[&workspace.id];
        let original = (
            entry.cached.directory.clone(),
            entry.cached.identity.clone(),
            entry.cached.rescan_at,
            entry.rank,
            entry.ranked_worktree.clone(),
        );
        for succeeds in [true, false] {
            let result = if succeeds {
                Ok(Some(WorktreeIdentity {
                    common: "/repo/.git".into(),
                    worktree: "/repo/.git/worktrees/other".into(),
                }))
            } else {
                Err(Failure::Changed)
            };
            trees.adopt_strict(
                vec![Reading {
                    origin: target.origin.clone(),
                    directory: "/other".into(),
                    source: LocationSource::Configured,
                    result,
                    rescan_at: Instant::now() + RESCAN,
                }],
                targets,
            );
            let entry = &trees.entries[&workspace.id];
            assert_eq!(
                (
                    entry.cached.directory.clone(),
                    entry.cached.identity.clone(),
                    entry.cached.rescan_at,
                    entry.rank,
                    entry.ranked_worktree.clone()
                ),
                original
            );
            assert_eq!(entry.cached.strict_directory, PathBuf::from("/other"));
            assert_eq!(trees.strict_facts(targets).is_some(), succeeds);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn strict_probe_identifies_unborn_repo_without_changing_graph_cache() {
        use std::fs;
        let root = std::env::temp_dir().join(format!("soda-unborn-strict-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        crate::runtime::git_history::tests::fixture_git(&root, &["init", "-q"]);
        let workspace = Workspace::single(root.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
        let targets = [target(&workspace)];
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(workspace.clone());
        let document = SessionDocument::new(snapshot).unwrap();
        let mut trees = Worktrees::new();
        let read = trees
            .start(&targets, Instant::now() + Duration::from_secs(2))
            .unwrap()
            .await;
        trees.adopt(read, &targets);
        let before = trees.topology(&document, &targets);
        let rank = trees.entries[&workspace.id].rank;
        assert!(trees.entries[&workspace.id].cached.identity.is_none());
        trees.invalidate_strict_certainty(&targets);
        let read = trees
            .start_strict(&targets, Instant::now() + Duration::from_secs(2))
            .unwrap()
            .await;
        trees.adopt_strict(read, &targets);
        let facts = trees.strict_facts(&targets).unwrap();
        assert!(facts[0].repo_key.is_some());
        assert_eq!(facts[0].is_main, Some(true));
        assert_eq!(trees.topology(&document, &targets), before);
        assert_eq!(trees.entries[&workspace.id].rank, rank);
        assert!(trees.entries[&workspace.id].cached.identity.is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn linked_metadata_evidence_changes_when_same_path_is_recreated() {
        use std::fs;
        let root = std::env::temp_dir().join(format!("soda-linked-metadata-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        crate::runtime::git_history::tests::fixture_git(&root, &["init", "-q"]);
        let workspace = Workspace::single(root.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
        let targets = [target(&workspace)];
        let mut trees = Worktrees::new();
        let read = trees
            .start_strict(&targets, Instant::now() + Duration::from_secs(2))
            .unwrap()
            .await;
        trees.adopt_strict(read, &targets);
        let before = trees
            .strict_metadata_evidence(&targets, &[workspace.id])
            .await
            .unwrap();
        fs::rename(root.join(".git"), root.join("saved-git")).unwrap();
        crate::runtime::git_history::tests::fixture_git(&root, &["init", "-q"]);
        let after = trees
            .strict_metadata_evidence(&targets, &[workspace.id])
            .await
            .unwrap();
        assert_ne!(before, after);
        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn strict_failed_probe_never_reuses_prior_confirmed_cache() {
        use std::{fs, os::unix::fs::PermissionsExt};
        let root = std::env::temp_dir().join(format!("soda-failed-strict-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let git = root.join("git");
        fs::write(&git, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&git, fs::Permissions::from_mode(0o700)).unwrap();
        let workspace = Workspace::single(root.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
        let targets = [target(&workspace)];
        let mut trees = Worktrees::new();
        trees.git = Probe::detect(Some(root.as_os_str()));
        trees.adopt_strict(
            vec![Reading {
                origin: targets[0].origin.clone(),
                directory: root.clone(),
                source: LocationSource::Configured,
                result: Ok(None),
                rescan_at: Instant::now() + RESCAN,
            }],
            &targets,
        );
        assert!(trees.strict_facts(&targets).is_some());
        for _ in 0..2 {
            trees.invalidate_strict_certainty(&targets);
            let read = trees
                .start_strict(&targets, Instant::now() + Duration::from_secs(2))
                .unwrap()
                .await;
            trees.adopt_strict(read, &targets);
            assert!(trees.strict_facts(&targets).is_none());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn transfer_compares_unborn_git_and_non_git_directories() {
        use std::{fs, process::Command};
        let root = std::env::temp_dir().join(format!("soda-transfer-git-{}", Uuid::new_v4()));
        let repo = root.join("repo");
        let nested = repo.join("nested");
        let outside = root.join("outside");
        fs::create_dir_all(&nested).unwrap();
        fs::create_dir(&outside).unwrap();
        assert!(
            Command::new("git")
                .args(["init", "-q"])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        let ws = |path: &std::path::Path| {
            Workspace::single(path.to_str().unwrap().into(), "/bin/sh".into()).unwrap()
        };
        let a = ws(&repo);
        let b = ws(&nested);
        let c = ws(&outside);
        let worktrees = Worktrees::new();
        assert!(
            worktrees
                .transfer_identity(
                    target(&a),
                    target(&b),
                    a.cwd.clone().into(),
                    b.cwd.clone().into()
                )
                .await
                .unwrap()
                .1
        );
        assert!(
            !worktrees
                .transfer_identity(
                    target(&a),
                    target(&c),
                    a.cwd.clone().into(),
                    c.cwd.clone().into()
                )
                .await
                .unwrap()
                .1
        );
        assert!(
            worktrees
                .transfer_identity(
                    target(&c),
                    target(&c),
                    c.cwd.clone().into(),
                    format!("{}/", c.cwd).into()
                )
                .await
                .unwrap()
                .1
        );
        assert!(
            !worktrees
                .transfer_identity(target(&c), target(&c), c.cwd.clone().into(), repo.clone())
                .await
                .unwrap()
                .1
        );
        crate::runtime::git_history::tests::fixture_git(
            &repo,
            &["commit", "-qm", "initial", "--allow-empty"],
        );
        let linked = root.join("linked");
        crate::runtime::git_history::tests::fixture_git(
            &repo,
            &["worktree", "add", "-qb", "linked", linked.to_str().unwrap()],
        );
        let linked_ws = ws(&linked);
        assert!(
            !worktrees
                .transfer_identity(
                    target(&a),
                    target(&linked_ws),
                    a.cwd.clone().into(),
                    linked_ws.cwd.clone().into()
                )
                .await
                .unwrap()
                .1
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn local_worktree_topology_keeps_the_representative_and_rejects_a_retired_origin() {
        let first = Workspace::single("/linked".into(), "/bin/sh".into()).unwrap();
        let body = Workspace::single("/main".into(), "/bin/sh".into()).unwrap();
        let duplicate = Workspace::single("/alias".into(), "/bin/sh".into()).unwrap();
        let first_target = target(&first);
        let mut body_target = target(&body);
        let duplicate_target = target(&duplicate);
        let mut current = Snapshot::empty(0);
        current.workspaces = vec![first.clone(), body.clone(), duplicate.clone()];
        let mut topology = Worktrees::new();
        let mut all = vec![
            first_target.clone(),
            body_target.clone(),
            duplicate_target.clone(),
        ];
        topology.adopt(
            vec![
                reading(&duplicate_target, "/repo/.git/worktrees/linked"),
                reading(&body_target, "/repo/.git"),
                reading(&first_target, "/repo/.git/worktrees/linked"),
            ],
            &all,
        );
        let doc = SessionDocument::new(current.clone()).unwrap();
        assert_eq!(
            group_members(&topology.topology(&doc, &all)),
            [body.id, first.id]
        );

        // A spelling/run change that is positively verified as the same
        // worktree preserves the existing representative's acquisition rank.
        all[0].origin.opened = "/linked-alias".into();
        topology.adopt(vec![reading(&all[0], "/repo/.git/worktrees/linked")], &all);
        assert_eq!(
            group_members(&topology.topology(&doc, &all)),
            [body.id, first.id]
        );

        current.workspaces.remove(0);
        all.remove(0);
        let without_first = SessionDocument::new(current).unwrap();
        assert_eq!(
            group_members(&topology.topology(&without_first, &all)),
            [body.id, duplicate.id]
        );

        let obsolete = reading(&body_target, "/repo/.git");
        body_target.origin.opened = "/another".into();
        all[0] = body_target;
        assert!(group_members(&topology.topology(&without_first, &all)).is_empty());
        topology.adopt(vec![reading(&all[0], "/repo/.git")], &all);
        topology.adopt(vec![obsolete], &all);
        assert_eq!(
            group_members(&topology.topology(&without_first, &all)),
            [body.id, duplicate.id],
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn local_worktree_topology_adopts_fast_workspaces_despite_one_git_timeout() {
        use std::{fs, os::unix::fs::PermissionsExt};

        let root = std::env::temp_dir().join(format!("soda-graph-probe-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let git = root.join("git");
        fs::write(
            &git,
            "#!/bin/sh\ncase \"$(/bin/pwd)\" in\n*/slow) /bin/sleep 3 ;;\n*/main) printf 'true\\n/repo/.git\\n/repo/.git\\n0000000000000000000000000000000000000000\\n' ;;\n*) printf 'true\\n/repo/.git\\n/repo/.git/worktrees/linked\\n0000000000000000000000000000000000000000\\n' ;;\nesac\n",
        ).unwrap();
        fs::set_permissions(&git, fs::Permissions::from_mode(0o700)).unwrap();
        let workspaces: Vec<_> = ["slow", "main", "linked"]
            .iter()
            .map(|name| {
                let cwd = root.join(name);
                fs::create_dir(&cwd).unwrap();
                Workspace::single(cwd.to_str().unwrap().into(), "/bin/sh".into()).unwrap()
            })
            .collect();
        let expected = [workspaces[1].id, workspaces[2].id];
        let targets: Vec<_> = workspaces.iter().map(target).collect();
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces = workspaces;
        let document = SessionDocument::new(snapshot).unwrap();
        let mut worktrees = Worktrees::new();
        worktrees.git = Probe::detect(Some(root.as_os_str()));
        let readings = worktrees
            .start(&targets, Instant::now() + Duration::from_secs(2))
            .unwrap()
            .await;
        worktrees.adopt(readings, &targets);
        let members = group_members(&worktrees.topology(&document, &targets));
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(members, expected);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn local_worktree_topology_checks_a_live_shell_cd_before_reusing_git_identity() {
        use crate::runtime::git_history::tests::fixture_git;
        use sodashitsu_pty::{Geometry, Limits, Pty, SpawnSpec};
        use std::{fs, os::unix::fs::PermissionsExt};

        let root = std::env::temp_dir().join(format!("soda-graph-cwd-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let main = root.join("main");
        let linked = root.join("linked");
        fs::create_dir(&main).unwrap();
        fs::create_dir(root.join("outside")).unwrap();
        fixture_git(&main, &["init", "-q"]);
        fixture_git(&main, &["commit", "-qm", "initial", "--allow-empty"]);
        fixture_git(
            &main,
            &["worktree", "add", "-qb", "linked", linked.to_str().unwrap()],
        );
        let mut shell = Pty::spawn(
            SpawnSpec {
                program: "/bin/sh".into(),
                args: vec!["-i".into()],
                cwd: linked.clone(),
                env: BTreeMap::from([
                    ("PATH".into(), "/usr/bin:/bin".into()),
                    ("PS1".into(), "SODA_READY> ".into()),
                ]),
                geometry: Geometry::default(),
            },
            Limits::default(),
        )
        .unwrap();
        async fn wait_for(shell: &mut Pty, marker: &str) {
            tokio::time::timeout(Duration::from_secs(3), async {
                let mut bytes = Vec::new();
                loop {
                    bytes.extend(shell.read().await.unwrap());
                    if bytes
                        .windows(marker.len())
                        .any(|window| window == marker.as_bytes())
                    {
                        break;
                    }
                    assert!(bytes.len() < 16 * 1024);
                }
            })
            .await
            .unwrap();
        }
        wait_for(&mut shell, "SODA_READY> ").await;

        let body = Workspace::single(main.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
        let job = Workspace::single(linked.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
        let expected = [body.id, job.id];
        let mut live = target(&job);
        live.origin.terminal = Some((job.tabs[0].panes[0].id, Uuid::new_v4()));
        live.terminal = Some(shell.observation_probe());
        let targets = [target(&body), live];
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces = vec![body, job];
        let document = SessionDocument::new(snapshot).unwrap();
        let mut worktrees = Worktrees::new();
        let readings = worktrees
            .start(&targets, Instant::now() + Duration::from_secs(2))
            .unwrap()
            .await;
        worktrees.adopt(readings, &targets);
        assert_eq!(
            group_members(&worktrees.topology(&document, &targets)),
            expected
        );

        let tool_dir = root.join("tool");
        fs::create_dir(&tool_dir).unwrap();
        let tool = tool_dir.join("git");
        fs::write(
            &tool,
            "#!/bin/sh\ncase \"$(/bin/pwd)\" in */outside) /bin/sleep 3 ;; esac\nexec /usr/bin/git \"$@\"\n",
        ).unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(&tool, r#"#!/bin/sh
case "$(/bin/pwd)" in */main) : > "$0.entered"; while [ ! -f "$0.release" ]; do /bin/sleep .005; done ;; esac
exec /usr/bin/git "$@"
"#).unwrap();
        worktrees.git = Probe::detect(Some(tool_dir.as_os_str()));
        let transfer = worktrees.transfer_identity(
            targets[1].clone(),
            targets[0].clone(),
            linked.clone(),
            main.clone(),
        );
        let (reading, ()) = tokio::join!(transfer, async {
            tokio::time::timeout(Duration::from_secs(1), async {
                while !tool_dir.join("git.entered").is_file() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
            shell
                .try_write(b"cd ../outside && printf 'CWD_TRANSFER_%s\\n' CHANGED\n")
                .unwrap();
            wait_for(&mut shell, "CWD_TRANSFER_CHANGED").await;
            fs::write(tool_dir.join("git.release"), "").unwrap();
        });
        assert!(matches!(reading, Err(Failure::Changed)));
        shell
            .try_write(b"cd ../linked && printf 'CWD_TRANSFER_%s\\n' RESTORED\n")
            .unwrap();
        wait_for(&mut shell, "CWD_TRANSFER_RESTORED").await;
        fs::remove_file(tool_dir.join("git.entered")).unwrap();
        fs::remove_file(tool_dir.join("git.release")).unwrap();
        fs::write(
            &tool,
            r#"#!/bin/sh
case "$(/bin/pwd)" in */outside) /bin/sleep 3 ;; esac
exec /usr/bin/git "$@"
"#,
        )
        .unwrap();
        worktrees.git = Probe::detect(Some(tool_dir.as_os_str()));
        shell
            .try_write(b"cd ../outside && printf 'CWD_%s\\n' CHANGED\n")
            .unwrap();
        wait_for(&mut shell, "CWD_CHANGED").await;
        let readings = worktrees
            .start(&targets, Instant::now() + Duration::from_secs(2))
            .unwrap()
            .await;
        worktrees.adopt(readings, &targets);
        let updated = group_members(&worktrees.topology(&document, &targets));
        fs::write(
            &tool,
            "#!/bin/sh\ncase \"$(/bin/pwd)\" in */outside) : > \"$0.entered\"; while [ ! -f \"$0.release\" ]; do /bin/sleep .005; done ;; esac\nexec /usr/bin/git \"$@\"\n",
        )
        .unwrap();
        let mut worktrees = Worktrees::new();
        worktrees.git = Probe::detect(Some(tool_dir.as_os_str()));
        let deadline = || Instant::now() + Duration::from_secs(2);
        let discover = worktrees.start(&targets, deadline()).unwrap();
        let (readings, ()) = tokio::join!(discover, async {
            tokio::time::timeout(Duration::from_millis(400), async {
                while !tool_dir.join("git.entered").is_file() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
            shell
                .try_write(b"cd ../linked && printf 'CWD_%s\n' RESTORED\n")
                .unwrap();
            wait_for(&mut shell, "CWD_RESTORED").await;
            fs::write(tool_dir.join("git.release"), "").unwrap();
        });
        worktrees.adopt(readings, &targets);
        let readings = worktrees.start(&targets, deadline()).unwrap().await;
        worktrees.adopt(readings, &targets);
        let restored = group_members(&worktrees.topology(&document, &targets));

        shell
            .try_write(b"cd ../outside && /bin/rmdir ../outside && printf 'CWD_%s\n' UNLINKED\n")
            .unwrap();
        wait_for(&mut shell, "CWD_UNLINKED").await;
        let mut targets = targets;
        assert!(
            targets[1]
                .terminal
                .as_ref()
                .unwrap()
                .working_directory(deadline())
                .is_err()
        );
        targets[1].origin.cwd_hint = Some(linked.clone());
        let mut worktrees = Worktrees::new();
        let readings = worktrees.start(&targets, deadline()).unwrap().await;
        worktrees.adopt(readings, &targets);
        let fallback = group_members(&worktrees.topology(&document, &targets));
        let locations = worktrees.recheck(&targets, deadline()).unwrap().await;
        assert_eq!(
            worktrees.observe_locations(locations, &targets),
            (false, true)
        );
        let entry = worktrees
            .entries
            .get_mut(&targets[1].origin.workspace)
            .unwrap();
        entry.cached.source = LocationSource::Foreground;
        let locations = worktrees.recheck(&targets, deadline()).unwrap().await;
        assert_eq!(
            worktrees.observe_locations(locations, &targets),
            (false, false)
        );
        let readings = worktrees.start(&targets, deadline()).unwrap().await;
        worktrees.adopt(readings, &targets);
        let locations = worktrees.recheck(&targets, deadline()).unwrap().await;
        assert_eq!(
            worktrees.observe_locations(locations, &targets),
            (false, true)
        );

        shell.stop();
        let mut observer = shell.exit_observer();
        let report = tokio::time::timeout(Duration::from_secs(6), observer.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(report.leader_reaped);
        fs::remove_dir_all(root).unwrap();
        assert!(updated.is_empty(), "{updated:?}");
        assert_eq!(restored, expected);
        assert_eq!(fallback, expected);
    }
}
