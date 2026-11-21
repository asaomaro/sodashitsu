//! Server-selected paths and conservative duplicate detection for native history.
use super::{ParentDir, Sources};
use jiff::Timestamp;
use sha2::{Digest, Sha256};
use sodashitsu_persist::{
    Error, Kind, Result, Stage,
    file::{FileType, Metadata},
    operation::Context,
};
use sodashitsu_protocol::{agent_report::Engine, agent_transfer::Manifest};
use std::{
    ffi::{OsStr, OsString},
    io::ErrorKind,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

const PROJECT_NAME_BYTES: usize = 200;
const NATIVE_PATH_BYTES: usize = 4096;
const LOOKUP_TIME: Duration = Duration::from_secs(5);
const LOOKUP_ENTRIES: usize = 100_000;
const DIRECTORY_ENTRIES: usize = 65_536;
const DIRECTORY_NAME_BYTES: usize = 1024 * 1024;
const WITNESS_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativePresence {
    Absent,
    Existing,
    Unavailable,
}

pub struct NativeHistory {
    engine: Engine,
    roots: Vec<PathBuf>,
    base: PathBuf,
    folders: Vec<String>,
    name: PathBuf,
    match_name: String,
}

pub struct NativeTarget<'op> {
    chain: Vec<ParentDir<'op>>,
    name: PathBuf,
}

impl Sources {
    pub fn native_history(&self, manifest: &Manifest, project: &str) -> Option<NativeHistory> {
        let timestamp = Timestamp::try_from(SystemTime::now()).ok()?;
        self.native_history_at(manifest, project, timestamp)
    }

    fn native_history_at(
        &self,
        manifest: &Manifest,
        project: &str,
        timestamp: Timestamp,
    ) -> Option<NativeHistory> {
        if match manifest.engine {
            Engine::Claude => self.invalid_claude_root,
            Engine::Codex => self.invalid_codex_root,
        } {
            return None;
        }
        let session = manifest.session_id;
        if session.is_nil() || !project.starts_with('/') {
            return None;
        }
        let (roots, base, folders, filename, match_name) = match manifest.engine {
            Engine::Claude => {
                let primary = self.claude.last()?;
                let base = primary.parent()?.to_owned();
                let folder = claude_project_name(project, self.claude_project_name.as_deref())?;
                let name = format!("{session}.jsonl");
                (
                    self.claude.clone(),
                    base,
                    vec!["projects".to_owned(), folder],
                    name.clone(),
                    name,
                )
            }
            Engine::Codex => {
                let sessions = self.codex.as_ref()?;
                let base = sessions.parent()?.to_owned();
                let mut folders = vec!["sessions".to_owned()];
                folders.extend(
                    timestamp
                        .strftime("%Y/%m/%d")
                        .to_string()
                        .split('/')
                        .map(str::to_owned),
                );
                let match_name = format!("-{session}.jsonl");
                let stamp = timestamp.strftime("%Y-%m-%dT%H-%M-%S");
                (
                    vec![sessions.clone(), base.join("archived_sessions")],
                    base,
                    folders,
                    format!("rollout-{stamp}{match_name}"),
                    match_name,
                )
            }
        };
        let target = folders
            .iter()
            .fold(base.clone(), |path, part| path.join(part))
            .join(&filename);
        let text = target.to_str()?;
        if text.len() > NATIVE_PATH_BYTES || text.chars().any(char::is_control) {
            return None;
        }
        Some(NativeHistory {
            engine: manifest.engine,
            roots,
            base,
            folders,
            name: filename.into(),
            match_name,
        })
    }
}

fn claude_project_name(project: &str, override_name: Option<&OsStr>) -> Option<String> {
    let name = match override_name.filter(|value| !value.is_empty()) {
        Some(value) => {
            let text = value.to_str()?;
            if text == "."
                || text == ".."
                || text.contains(['/', '\\'])
                || text.chars().any(char::is_control)
            {
                return None;
            }
            text.to_owned()
        }
        None => project
            .encode_utf16()
            .map(|unit| {
                u8::try_from(unit)
                    .ok()
                    .filter(u8::is_ascii_alphanumeric)
                    .map_or('-', char::from)
            })
            .collect(),
    };
    (!name.is_empty() && name.len() <= PROJECT_NAME_BYTES).then_some(name)
}

impl NativeHistory {
    /// A bounded/inconsistent lookup is inconclusive and must never allow publication.
    pub fn presence(&self, context: &Context) -> Result<NativePresence> {
        self.presence_with(context, Scan::new())
    }

    fn presence_with(&self, context: &Context, mut scan: Scan) -> Result<NativePresence> {
        let depth = match self.engine {
            Engine::Claude => 1,
            Engine::Codex => 3,
        };
        for root in &self.roots {
            let result = open(context, root).and_then(|current| match current {
                Some(directory) => self.inspect(context, &directory, depth, &mut scan),
                None => scan.remember(root, None).map(|()| false),
            });
            match result {
                Ok(true) => return Ok(NativePresence::Existing),
                Ok(false) => {}
                Err(error) => {
                    context.ensure_live()?;
                    if matches!(error.kind, Kind::Cancelled | Kind::TimedOut) {
                        return Err(error);
                    }
                    return Ok(NativePresence::Unavailable);
                }
            }
        }
        match scan.verify_absence(context) {
            Ok(()) => Ok(NativePresence::Absent),
            Err(error) if matches!(error.kind, Kind::Cancelled | Kind::TimedOut) => Err(error),
            Err(_) => Ok(NativePresence::Unavailable),
        }
    }

    fn inspect(
        &self,
        context: &Context,
        directory: &ParentDir<'_>,
        depth: usize,
        scan: &mut Scan,
    ) -> Result<bool> {
        scan.check(context)?;
        let before = directory.metadata(context)?;
        let mut names = directory.names(
            context,
            scan.remaining.clamp(1, DIRECTORY_ENTRIES),
            DIRECTORY_NAME_BYTES,
            scan.cutoff,
        )?;
        scan.check(context)?;
        if names.limited || names.names.len() > scan.remaining {
            return Err(Error::new(Kind::TooLarge, Stage::Read));
        }
        scan.remaining -= names.names.len();
        #[cfg(test)]
        if let Some(hook) = scan.after_names.as_mut() {
            hook(directory.path());
        }
        names.names.sort_unstable();
        let mut digest = Sha256::new();
        let mut existing = false;
        for name in &names.names {
            scan.check(context)?;
            let name = Path::new(name);
            let info = directory.entry_metadata(context, name)?;
            hash_entry(&mut digest, name, info.file_type)?;
            if self.matches(name.as_os_str()) {
                existing = true;
                break;
            }
            if depth > 0 && info.file_type == FileType::Directory {
                let child = ParentDir::open_child(context, directory, name)?;
                if child.identity() != info.identity {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                if self.inspect(context, &child, depth - 1, scan)? {
                    existing = true;
                    break;
                }
            }
        }
        directory.verify_current(context)?;
        if directory.metadata(context)? != before {
            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
        }
        if !existing {
            let witness = DirectoryWitness {
                metadata: before,
                count: names.names.len(),
                digest: digest.finalize().into(),
            };
            scan.remember(directory.path(), Some(witness))?;
        }
        Ok(existing)
    }

    fn matches(&self, name: &OsStr) -> bool {
        let value = name.as_bytes();
        let desired = self.match_name.as_bytes();
        match self.engine {
            Engine::Claude => value.eq_ignore_ascii_case(desired),
            Engine::Codex => value
                .len()
                .checked_sub(desired.len())
                .is_some_and(|start| value[start..].eq_ignore_ascii_case(desired)),
        }
    }

    /// Pin the native root and each destination directory. Only missing
    /// private directories are initialized before publication.
    pub fn target<'op>(&self, context: &'op Context) -> Result<NativeTarget<'op>> {
        let mut chain = initialize(context, &self.base)?;
        for name in &self.folders {
            let parent = chain.last().expect("native engine root");
            let (child, _) = ParentDir::create_child_private(context, parent, Path::new(name))?;
            chain.push(child);
        }
        let target = NativeTarget {
            chain,
            name: self.name.clone(),
        };
        target.verify(context)?;
        Ok(target)
    }
}

impl<'op> NativeTarget<'op> {
    pub fn parent(&self) -> &ParentDir<'op> {
        self.chain.last().expect("native history parent")
    }

    pub fn name(&self) -> &Path {
        &self.name
    }

    pub fn verify(&self, context: &Context) -> Result<()> {
        for directory in &self.chain {
            directory.verify_current(context)?;
        }
        Ok(())
    }

    pub fn sync(&self, context: &Context) -> Result<()> {
        for directory in self.chain.iter().rev() {
            directory.sync_entries(context)?;
        }
        Ok(())
    }
}

fn open<'op>(context: &'op Context, path: &Path) -> Result<Option<ParentDir<'op>>> {
    match ParentDir::open_exact(context, path) {
        Ok(parent) => Ok(Some(parent)),
        Err(error) if error.kind == Kind::Io(ErrorKind::NotFound) => Ok(None),
        Err(error) => Err(error),
    }
}

fn initialize<'op>(context: &'op Context, path: &Path) -> Result<Vec<ParentDir<'op>>> {
    let mut missing = Vec::new();
    let mut probe = path;
    let parent = loop {
        if let Some(parent) = open(context, probe)? {
            break parent;
        }
        let name = probe
            .file_name()
            .ok_or_else(|| Error::new(Kind::InvalidPath, Stage::Open))?;
        missing.push(name);
        probe = probe
            .parent()
            .ok_or_else(|| Error::new(Kind::InvalidPath, Stage::Open))?;
    };
    let mut chain = vec![parent];
    for name in missing.into_iter().rev() {
        let parent = chain.last().expect("existing native ancestor");
        let (child, _) = ParentDir::create_child_private(context, parent, Path::new(name))?;
        chain.push(child);
    }
    Ok(chain)
}

#[cfg(test)]
type AfterNames = Box<dyn FnMut(&Path)>;

struct DirectoryWitness {
    metadata: Metadata,
    count: usize,
    digest: [u8; 32],
}

fn hash_entry(digest: &mut Sha256, name: &Path, kind: FileType) -> Result<()> {
    let kind = match kind {
        FileType::Regular => b'f',
        FileType::Directory => b'd',
        FileType::Symlink | FileType::Other => {
            return Err(Error::new(Kind::ConditionChanged, Stage::Read));
        }
    };
    digest.update([kind]);
    digest.update(name.as_os_str().as_bytes());
    digest.update([0]);
    Ok(())
}

struct Scan {
    cutoff: Instant,
    remaining: usize,
    witness_bytes: usize,
    witnesses: Vec<(PathBuf, Option<DirectoryWitness>)>,
    #[cfg(test)]
    after_names: Option<AfterNames>,
}

impl Scan {
    fn new() -> Self {
        Self {
            cutoff: Instant::now() + LOOKUP_TIME,
            remaining: LOOKUP_ENTRIES,
            witness_bytes: WITNESS_BYTES,
            witnesses: Vec::new(),
            #[cfg(test)]
            after_names: None,
        }
    }

    fn remember(&mut self, path: &Path, expected: Option<DirectoryWitness>) -> Result<()> {
        let size =
            path.as_os_str().len() + std::mem::size_of::<(PathBuf, Option<DirectoryWitness>)>();
        self.witness_bytes = self
            .witness_bytes
            .checked_sub(size)
            .ok_or_else(|| Error::new(Kind::TooLarge, Stage::Read))?;
        self.witnesses.push((path.to_owned(), expected));
        Ok(())
    }

    fn verify_absence(&self, context: &Context) -> Result<()> {
        for (path, expected) in &self.witnesses {
            self.check(context)?;
            let changed = || Error::new(Kind::IdentityChanged, Stage::Read);
            match (open(context, path)?, expected) {
                (None, None) => {}
                (Some(directory), Some(expected)) => {
                    if directory.metadata(context)? != expected.metadata {
                        return Err(changed());
                    }
                    // A same-tick edit can leave all directory metadata unchanged.
                    // Bound each reread by its original count, with room to inspect
                    // one name when the directory was originally empty.
                    let mut names = directory.names(
                        context,
                        expected.count.max(1),
                        DIRECTORY_NAME_BYTES,
                        self.cutoff,
                    )?;
                    if names.limited || names.names.len() != expected.count {
                        return Err(changed());
                    }
                    names.names.sort_unstable();
                    if self.entry_digest(context, &directory, &names.names)? != expected.digest
                        || directory.metadata(context)? != expected.metadata
                    {
                        return Err(changed());
                    }
                }
                _ => return Err(changed()),
            }
        }
        self.check(context)
    }

    fn entry_digest(
        &self,
        context: &Context,
        directory: &ParentDir<'_>,
        names: &[OsString],
    ) -> Result<[u8; 32]> {
        let mut digest = Sha256::new();
        for name in names {
            self.check(context)?;
            let name = Path::new(name);
            hash_entry(
                &mut digest,
                name,
                directory.entry_metadata(context, name)?.file_type,
            )?;
        }
        Ok(digest.finalize().into())
    }

    fn check(&self, context: &Context) -> Result<()> {
        context.ensure_live()?;
        if Instant::now() >= self.cutoff {
            Err(Error::new(Kind::TooLarge, Stage::Read))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests;
