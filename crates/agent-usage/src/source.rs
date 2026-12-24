//! Find an authorized conversation's records below server-selected roots.
mod account_cost;
mod agy;
mod agy_usage;
mod insights;
mod muse;
mod muse_child_observation;
mod muse_usage;
pub use account_cost::{AccountCostObservation, AccountCostScan};
pub use muse_child_observation::MuseChildObservation;
mod child_transcript;
mod child_usage;
pub use child_usage::ChildUsageScan;
mod claude;
mod codex;
mod codex_accounts;
pub use codex_accounts::{CodexAccountsObservation, CodexAccountsScan};
mod codex_child;
mod codex_child_turn;
pub use codex_child_turn::{CodexChildTurnObservation, CodexChildTurnScan};
mod codex_children;
pub use codex_child::{CodexChildControl, CodexChildUsageScan};
pub use codex_children::{CodexParentPage, CodexParentScan};
mod conversation;
mod copilot;
mod copilot_usage;
mod export;
mod grok_cursor;
mod grok_usage;
mod history;
mod native_history;
mod provider_agy_descriptors;
mod provider_children;
mod provider_selected;
pub use provider_children::{
    ProviderChild, ProviderChildRef, ProviderParentPage, ProviderParentScan, ProviderTerminal,
};
pub use provider_selected::ProviderChildUsageScan;
mod report_excerpt;
mod summary;
mod todos;
pub use report_excerpt::{ReportExcerpt, ReportMessage, ReportTodo};

pub use export::{rewrite_verified_transfer, verify_archived_transfer, verify_transfer};
pub use history::ResumeRecord;
pub use native_history::{NativeHistory, NativePresence, NativeTarget};
pub use summary::SummaryInput;

use crate::READ_BYTES;
use sodashitsu_persist::{
    Error, Kind, Result,
    file::{BoundedFile, FileType, Metadata, ParentDir, ReadPolicy, current_uid},
    operation::Context,
};
use sodashitsu_protocol::{
    agent_conversation::FILE_BYTES,
    agent_report::{Engine, SessionId},
    agent_usage::{Reading, State},
};
use std::{
    env,
    ffi::OsString,
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Instant,
};

const FILE_LIMIT: usize = FILE_BYTES as usize;
const DIRECTORIES: usize = 512;
const NAMES: usize = 5000;

#[cfg(any(test, feature = "test-support"))]
type AfterOpen = Box<dyn FnOnce(&Context) + Send>;

pub struct Sources {
    claude: Vec<PathBuf>,
    codex: Option<PathBuf>,
    copilot: Option<PathBuf>,
    agy: Option<PathBuf>,
    muse: Option<PathBuf>,
    grok: Option<PathBuf>,
    grok_usage: grok_usage::Cache,
    cursor: Option<PathBuf>,
    cursor_chats: Option<PathBuf>,
    muse_usage: muse_usage::Cache,
    agy_usage: agy_usage::Cache,
    copilot_usage: copilot_usage::Cache,
    claude_project_name: Option<OsString>,
    invalid_claude_root: bool,
    invalid_codex_root: bool,
    #[cfg(test)]
    before_conversation_open: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>>,
    #[cfg(any(test, feature = "test-support"))]
    after_conversation_open: std::sync::Mutex<Option<AfterOpen>>,
    #[cfg(feature = "test-support")]
    after_catalogue_open: std::sync::Mutex<Option<AfterOpen>>,
}

pub(crate) fn os_str_bytes(s: &std::ffi::OsStr) -> std::borrow::Cow<'_, [u8]> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        std::borrow::Cow::Borrowed(s.as_bytes())
    }
    #[cfg(not(unix))]
    {
        match s.to_string_lossy() {
            std::borrow::Cow::Borrowed(str_ref) => std::borrow::Cow::Borrowed(str_ref.as_bytes()),
            std::borrow::Cow::Owned(owned) => std::borrow::Cow::Owned(owned.into_bytes()),
        }
    }
}

impl Sources {
    /// Internal home of the selected Copilot session-state root.
    pub fn copilot_home(&self) -> Option<&Path> {
        let home = self.copilot.as_deref()?.parent()?;
        let bytes = os_str_bytes(home.as_os_str());
        (home.is_absolute()
            && bytes.len() <= 4096
            && !bytes.contains(&0)
            && !home
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir)))
        .then_some(home)
    }
    /// Configured data home for the internal Muse provider process; never a client-supplied path.
    pub fn muse_data_home(&self) -> Option<&Path> {
        let data = self.muse.as_deref()?.parent()?.parent()?;
        let bytes = os_str_bytes(data.as_os_str());
        (data.is_absolute()
            && bytes.len() <= 4096
            && !bytes.contains(&0)
            && !data
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir)))
        .then_some(data)
    }
    /// Configured Codex home for the server-selected sessions root.
    pub fn codex_home(&self) -> Option<&Path> {
        if self.invalid_codex_root {
            None
        } else {
            self.codex.as_deref().and_then(Path::parent)
        }
    }

    pub fn from_environment() -> Self {
        let mut sources = Self::new(
            env::var_os("HOME").map(PathBuf::from),
            env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from),
            env::var_os("CODEX_HOME").map(PathBuf::from),
        );
        if let Some(data) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            let data = PathBuf::from(data);
            sources.muse = data.is_absolute().then(|| data.join("muse/sessions"));
        }
        if let Some(home) = env::var_os("GROK_HOME").filter(|path| !path.is_empty()) {
            let home = PathBuf::from(home);
            sources.grok = home.is_absolute().then(|| home.join("sessions"));
        }
        if let Some(home) = env::var_os("CURSOR_DATA_DIR").filter(|path| !path.is_empty()) {
            let home = PathBuf::from(home);
            sources.cursor = home.is_absolute().then(|| home.join("projects"));
        }
        if let Some(cfg) = env::var_os("CURSOR_CONFIG_DIR")
            .filter(|v| v.to_str().is_some_and(|s| !s.trim().is_empty()))
        {
            let cfg = PathBuf::from(cfg);
            sources.cursor_chats = cfg.is_absolute().then(|| cfg.join("chats"));
        } else if let Some(xdg) = env::var_os("XDG_CONFIG_HOME")
            .filter(|v| v.to_str().is_some_and(|s| !s.trim().is_empty()))
        {
            let xdg = PathBuf::from(xdg);
            sources.cursor_chats = xdg.is_absolute().then(|| xdg.join("cursor/chats"));
        }
        sources.claude_project_name = env::var_os("CLAUDE_CODE_PROJECT_DIR_NAME");
        if let Some(home) = env::var_os("COPILOT_HOME").filter(|path| !path.is_empty()) {
            let home = PathBuf::from(home);
            sources.copilot = home.is_absolute().then(|| home.join("session-state"));
        }
        sources
    }

    pub fn new(
        home: Option<PathBuf>,
        claude_config: Option<PathBuf>,
        codex_home: Option<PathBuf>,
    ) -> Self {
        let invalid_explicit = |path: &PathBuf| !path.as_os_str().is_empty() && !path.is_absolute();
        let invalid_claude_root = claude_config.as_ref().is_some_and(invalid_explicit);
        let invalid_codex_root = codex_home.as_ref().is_some_and(invalid_explicit);
        let home = home.filter(|path| path.is_absolute());
        let mut claude = Vec::new();
        if let Some(home) = &home {
            claude.push(home.join(".claude/projects"));
        }
        if let Some(config) = claude_config.filter(|path| path.is_absolute()) {
            let root = config.join("projects");
            if !claude.contains(&root) {
                claude.push(root);
            }
        }
        let copilot = home
            .as_ref()
            .map(|path| path.join(".copilot/session-state"));
        let agy = home
            .as_ref()
            .map(|path| path.join(".gemini/antigravity-cli/brain"));
        let muse = home
            .as_ref()
            .map(|path| path.join(".local/share/muse/sessions"));
        let grok = home.as_ref().map(|path| path.join(".grok/sessions"));
        let cursor = home.as_ref().map(|path| path.join(".cursor/projects"));
        let cursor_chats = home.as_ref().map(|path| path.join(".cursor/chats"));
        let codex = codex_home
            .filter(|path| path.is_absolute())
            .or_else(|| home.map(|path| path.join(".codex")))
            .map(|path| path.join("sessions"));
        Self {
            claude,
            codex,
            grok,
            grok_usage: grok_usage::Cache::default(),
            cursor,
            cursor_chats,
            copilot,
            copilot_usage: copilot_usage::Cache::default(),
            agy,
            agy_usage: agy_usage::Cache::default(),
            muse,
            muse_usage: muse_usage::Cache::default(),
            claude_project_name: None,
            invalid_claude_root,
            invalid_codex_root,
            #[cfg(test)]
            before_conversation_open: std::sync::Mutex::new(None),
            #[cfg(any(test, feature = "test-support"))]
            after_conversation_open: std::sync::Mutex::new(None),
            #[cfg(feature = "test-support")]
            after_catalogue_open: std::sync::Mutex::new(None),
        }
    }

    pub fn cursor_projects_root(&self) -> Option<&Path> {
        self.cursor.as_deref()
    }

    pub fn cursor_chats_root(&self) -> Option<&Path> {
        self.cursor_chats.as_deref()
    }

    pub fn read(&self, context: &Context, engine: Engine, session: &SessionId) -> Result<Reading> {
        context.ensure_live()?;
        let mut search = Search::default();
        let mut result = match engine {
            Engine::Claude => claude::read(context, &mut search, &self.claude, session.as_str())?,
            Engine::Codex => codex::read(
                context,
                &mut search,
                self.codex.as_deref(),
                session.as_str(),
            )?,
        };
        context.ensure_live()?;
        result.partial |= search.partial;
        Ok(result)
    }
}

fn unavailable() -> Reading {
    Reading {
        state: State::Unavailable,
        partial: false,
    }
}

#[derive(Default)]
struct Search {
    visited: usize,
    names: usize,
    bytes: usize,
    partial: bool,
    changed: bool,
    cutoff: Option<Instant>,
    #[cfg(feature = "test-support")]
    after_catalogue_open: Option<AfterOpen>,
}

impl Search {
    fn has_budget(
        &self,
        reserve_bytes: usize,
        reserve_dirs: usize,
        reserve_names: usize,
        reserve_time: std::time::Duration,
    ) -> bool {
        READ_BYTES.saturating_sub(self.bytes) >= reserve_bytes
            && DIRECTORIES.saturating_sub(self.visited) >= reserve_dirs
            && NAMES.saturating_sub(self.names) >= reserve_names
            && self.cutoff.is_none_or(|cutoff| {
                cutoff.saturating_duration_since(Instant::now()) >= reserve_time
            })
    }

    fn within_cutoff(&mut self) -> bool {
        if self.cutoff.is_some_and(|cutoff| Instant::now() >= cutoff) {
            self.partial = true;
            return false;
        }
        true
    }

    fn directory(&mut self) -> bool {
        if self.visited < DIRECTORIES {
            self.visited += 1;
            true
        } else {
            self.partial = true;
            false
        }
    }

    fn available<T>(&mut self, result: Result<T>) -> Result<Option<T>> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.kind == Kind::Io(ErrorKind::NotFound) => Ok(None),
            Err(error) if expected_io_error(error) => {
                self.partial = true;
                self.changed |= matches!(error.kind, Kind::IdentityChanged | Kind::ParentChanged);
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    fn root<'op>(&mut self, context: &'op Context, path: &Path) -> Result<Option<ParentDir<'op>>> {
        if !self.directory() {
            return Ok(None);
        }
        self.available(ParentDir::open_exact(context, path))
    }

    fn child<'op>(
        &mut self,
        context: &'op Context,
        parent: &ParentDir<'op>,
        name: &Path,
    ) -> Result<Option<ParentDir<'op>>> {
        if !self.directory() {
            return Ok(None);
        }
        self.available(ParentDir::open_child(context, parent, name))
    }

    fn names(&mut self, context: &Context, dir: &ParentDir<'_>) -> Result<Vec<OsString>> {
        let limit = NAMES - self.names;
        if limit == 0 {
            self.partial = true;
            return Ok(Vec::new());
        }
        let deadline = self
            .cutoff
            .unwrap_or_else(|| context.deadline())
            .min(context.deadline());
        let Some(mut entries) = self.available(dir.names(context, limit, 1024 * 1024, deadline))?
        else {
            return Ok(Vec::new());
        };
        self.names += entries.names.len();
        self.partial |= entries.limited;
        entries.names.sort_unstable();
        Ok(entries.names)
    }

    fn window(
        &mut self,
        context: &Context,
        file: &BoundedFile<'_>,
        offset: u64,
        size: usize,
    ) -> Result<Option<Vec<u8>>> {
        if size > READ_BYTES - self.bytes {
            self.partial = true;
            return Ok(None);
        }
        self.bytes += size;
        self.available(file.read_window_stable(context, offset, size))
    }
}

fn expected_io_error(error: Error) -> bool {
    matches!(
        error.kind,
        Kind::Io(_)
            | Kind::Permissions
            | Kind::WrongOwner
            | Kind::Unsupported
            | Kind::Symlink
            | Kind::NotRegular
            | Kind::NotDirectory
            | Kind::InvalidPath
            | Kind::ParentChanged
            | Kind::IdentityChanged
            | Kind::TooLarge
    )
}

fn record_metadata(
    context: &Context,
    search: &mut Search,
    parent: &ParentDir<'_>,
    name: &Path,
) -> Result<Option<Metadata>> {
    record_metadata_with_limit(context, search, parent, name, FILE_LIMIT as u64)
}

fn record_metadata_with_limit(
    context: &Context,
    search: &mut Search,
    parent: &ParentDir<'_>,
    name: &Path,
    maximum: u64,
) -> Result<Option<Metadata>> {
    let Some(metadata) = search.available(parent.entry_metadata(context, name))? else {
        return Ok(None);
    };
    if metadata.file_type != FileType::Regular
        || metadata.links != 1
        || metadata.len > maximum
        || metadata.uid != current_uid()?
        || metadata.mode & 0o022 != 0
    {
        search.partial = true;
        return Ok(None);
    }
    Ok(Some(metadata))
}

fn open_record<'op>(
    context: &'op Context,
    search: &mut Search,
    parent: &ParentDir<'op>,
    name: &Path,
    expected: Metadata,
    maximum: usize,
) -> Result<Option<BoundedFile<'op>>> {
    parent.verify_current(context)?;
    let policy = ReadPolicy::private(maximum)?;
    let opened = BoundedFile::open_at(context, parent, name, policy);
    // A name selected by metadata has already been observed. Its absence
    // during open is a change, while usage still skips this candidate.
    search.changed |= matches!(&opened, Err(error) if error.kind == Kind::Io(ErrorKind::NotFound));
    let Some(file) = search.available(opened)? else {
        return Ok(None);
    };
    if file.metadata() != expected || file.metadata().links != 1 {
        search.partial = true;
        search.changed = true;
        return Ok(None);
    }
    Ok(Some(file))
}

struct Record<'a, 'op> {
    parent: &'a ParentDir<'op>,
    name: &'a Path,
    file: BoundedFile<'op>,
}

impl<'a, 'op> Record<'a, 'op> {
    fn open(
        context: &'op Context,
        search: &mut Search,
        parent: &'a ParentDir<'op>,
        name: &'a Path,
        expected: Metadata,
    ) -> Result<Option<Self>> {
        Self::open_with_limit(context, search, parent, name, expected, FILE_LIMIT)
    }

    fn open_with_limit(
        context: &'op Context,
        search: &mut Search,
        parent: &'a ParentDir<'op>,
        name: &'a Path,
        expected: Metadata,
        maximum: usize,
    ) -> Result<Option<Self>> {
        Ok(
            open_record(context, search, parent, name, expected, maximum)?.map(|file| Self {
                parent,
                name,
                file,
            }),
        )
    }

    fn verify_size(&self, maximum: u64) -> Result<()> {
        if self.file.metadata().len > maximum {
            return Err(Error::new(Kind::TooLarge, sodashitsu_persist::Stage::Read));
        }
        Ok(())
    }

    fn still_named(&self, context: &Context, search: &mut Search) -> Result<bool> {
        still_named(
            context,
            search,
            self.parent,
            self.name,
            self.file.metadata(),
        )
    }
}

fn still_named(
    context: &Context,
    search: &mut Search,
    parent: &ParentDir<'_>,
    name: &Path,
    expected: Metadata,
) -> Result<bool> {
    let current = search.available(parent.entry_metadata(context, name))?;
    if current != Some(expected) {
        search.partial = true;
        return Ok(false);
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
