//! Snapshot data and a pinned working directory. No process or permission APIs.
use crate::{Cancellation, Error, Kind, Kinds, RelativePath, Result, artifact, limits};
use std::{ffi::OsStr, path::Path};

mod linux {
    use super::*;
    use sha2::{Digest, Sha256};
    use sodashitsu_artifacts::{SelectedFile, Stamp};
    #[cfg(target_os = "linux")]
    use std::fs::{File, OpenOptions};
    #[cfg(target_os = "linux")]
    use std::os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    };
    use std::{ffi::OsString, fs, path::PathBuf, time::Duration};

    pub struct MachineMcp<'a> {
        command: &'a str,
        name: String,
    }

    impl<'a> MachineMcp<'a> {
        pub fn new(command: &'a Path, registration: crate::Id) -> Result<Self> {
            let text = command
                .to_str()
                .filter(|text| !text.contains("${") && !text.chars().any(char::is_control))
                .filter(|_| command.is_absolute())
                .ok_or(Error::Unavailable)?;
            let suffix = registration.as_uuid().simple().to_string();
            Ok(Self {
                command: text,
                name: format!("sodashitsu_remote_{}", &suffix[..24]),
            })
        }

        fn arguments(&self, engine: sodashitsu_protocol::agent_report::Engine) -> Vec<OsString> {
            use serde_json::json;
            use sodashitsu_protocol::{
                agent_report::Engine,
                pane_invocation::{CAPABILITY_ENV, PANE_ENV, RUN_ENV, SOCKET_ENV},
            };
            use std::collections::BTreeMap;

            const PANE_ENVIRONMENT: [&str; 4] = [PANE_ENV, RUN_ENV, CAPABILITY_ENV, SOCKET_ENV];
            const COMMAND_ARGS: [&str; 2] = ["work", "mcp"];
            let name = &self.name;
            match engine {
                Engine::Codex => {
                    // JSON string literals and string arrays are also valid TOML
                    // after rejecting control characters in the executable path.
                    let config = format!(
                        "mcp_servers.{name}={{command={},args={},env_vars={}}}",
                        json!(self.command),
                        json!(COMMAND_ARGS),
                        json!(PANE_ENVIRONMENT),
                    );
                    vec![
                        "--no-daemon".into(),
                        "-c".into(),
                        config.into(),
                        "--".into(),
                    ]
                }
                Engine::Claude => {
                    let environment: BTreeMap<_, _> = PANE_ENVIRONMENT
                        .into_iter()
                        .map(|key| (key, format!("${{{key}}}")))
                        .collect();
                    let config = json!({"mcpServers":{(name):{
                        "type":"stdio","command":self.command,"args":COMMAND_ARGS,"env":environment,
                    }}});
                    vec![
                        "--mcp-config".into(),
                        config.to_string().into(),
                        "--".into(),
                    ]
                }
            }
        }
    }

    struct Directory {
        logical: PathBuf,
        canonical: PathBuf,
        #[cfg(target_os = "linux")]
        _file: File,
        identity: (u64, u64),
        cwd: PathBuf,
    }
    impl Directory {
        fn open(root: &Path, cancel: &Cancellation) -> Result<Self> {
            cancel.check().map_err(artifact)?;
            if !root.is_absolute() {
                return Err(Error::Invalid);
            }
            let canonical = fs::canonicalize(root).map_err(|_| Error::Io)?;
            let original = fs::symlink_metadata(&canonical).map_err(|_| Error::Io)?;
            if !original.is_dir() {
                return Err(Error::Invalid);
            }
            #[cfg(target_os = "linux")]
            let (file, identity, cwd) = {
                let opened = OpenOptions::new()
                    .read(true)
                    .custom_flags(
                        (rustix::fs::OFlags::DIRECTORY
                            | rustix::fs::OFlags::NOFOLLOW
                            | rustix::fs::OFlags::NONBLOCK
                            | rustix::fs::OFlags::CLOEXEC)
                            .bits() as i32,
                    )
                    .open(&canonical)
                    .map_err(|_| Error::Io)?;
                let file =
                    File::from(rustix::io::fcntl_dupfd_cloexec(&opened, 3).map_err(|_| Error::Io)?);
                let meta = file.metadata().map_err(|_| Error::Io)?;
                let identity = (meta.dev(), meta.ino());
                if !meta.is_dir() || identity != (original.dev(), original.ino()) {
                    return Err(Error::Changed);
                }
                let cwd = PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()));
                (file, identity, cwd)
            };
            #[cfg(not(target_os = "linux"))]
            let (identity, cwd) = ((0, 0), canonical.clone());
            let directory = Self {
                logical: root.to_owned(),
                canonical,
                #[cfg(target_os = "linux")]
                _file: file,
                identity,
                cwd,
            };
            directory.check(cancel)?;
            Ok(directory)
        }
        fn check(&self, cancel: &Cancellation) -> Result<()> {
            cancel.check().map_err(artifact)?;
            if fs::canonicalize(&self.logical).map_err(|_| Error::Changed)? != self.canonical {
                return Err(Error::Changed);
            }
            let meta = fs::symlink_metadata(&self.canonical).map_err(|_| Error::Changed)?;
            #[cfg(target_os = "linux")]
            if !meta.is_dir() || (meta.dev(), meta.ino()) != self.identity {
                return Err(Error::Changed);
            }
            #[cfg(not(target_os = "linux"))]
            if !meta.is_dir() {
                return Err(Error::Changed);
            }
            cancel.check().map_err(artifact)
        }
    }
    fn paths(path: &OsStr) -> Result<Vec<PathBuf>> {
        if path.as_encoded_bytes().len() > limits::PATH_BYTES {
            return Err(Error::Limit);
        }
        let entries: Vec<_> = std::env::split_paths(path)
            .take(limits::PATH_ENTRIES + 1)
            .collect();
        if entries.len() > limits::PATH_ENTRIES {
            return Err(Error::Limit);
        }
        if entries.iter().any(|p| {
            p.as_os_str().as_encoded_bytes().len() > limits::EXECUTABLE_BYTES
                || p.as_os_str().as_encoded_bytes().contains(&0)
        }) {
            return Err(Error::Limit);
        }
        // An empty or relative PATH element never searches a task-controlled cwd.
        Ok(entries.into_iter().filter(|p| p.is_absolute()).collect())
    }
    fn resolve(
        directories: &[PathBuf],
        executable: &'static str,
        cancel: &Cancellation,
    ) -> Result<Option<PathBuf>> {
        #[cfg(windows)]
        let suffixes = ["", ".exe", ".cmd", ".bat"];
        #[cfg(not(windows))]
        let suffixes = [""];
        for directory in directories {
            cancel.check().map_err(artifact)?;
            for suffix in suffixes {
                let name = if suffix.is_empty() {
                    executable.to_owned()
                } else {
                    format!("{executable}{suffix}")
                };
                let candidate = directory.join(&name);
                if candidate.as_os_str().as_encoded_bytes().len() > limits::EXECUTABLE_BYTES {
                    continue;
                }
                let Ok(meta) = fs::metadata(&candidate) else {
                    continue;
                };
                #[cfg(target_os = "linux")]
                let is_exec = meta.is_file() && meta.permissions().mode() & 0o111 != 0;
                #[cfg(not(target_os = "linux"))]
                let is_exec = meta.is_file();
                if is_exec {
                    // This only discovers executable metadata, never logs in or runs --help.
                    let resolved = fs::canonicalize(candidate).map_err(|_| Error::Changed)?;
                    if resolved.as_os_str().as_encoded_bytes().len() > limits::EXECUTABLE_BYTES {
                        return Err(Error::Limit);
                    }
                    return Ok(Some(resolved));
                }
            }
        }
        Ok(None)
    }
    pub(crate) fn kinds(path: &OsStr, cancel: &Cancellation) -> Result<Kinds> {
        let directories = paths(path)?;
        let mut available = [false; 5];
        for (i, kind) in Kind::ALL.into_iter().enumerate() {
            available[i] = resolve(&directories, kind.name(), cancel)?.is_some();
        }
        Ok(Kinds::new(available))
    }
    /// Owns the sole prepared prompt and directory. Not Clone or Debug.
    pub struct Prepared {
        kind: Kind,
        program: PathBuf,
        args: Vec<OsString>,
        directory: Directory,
        digest: [u8; 32],
    }
    /// Retain this value inside the actual spawn closure until Command::spawn returns.
    /// Borrowed cwd alone does not keep its descriptor alive. This is not authorization.
    pub struct InitialLaunch {
        executable: &'static str,
        program: PathBuf,
        args: Vec<OsString>,
        directory: Directory,
        verify_directory_on_spawn: bool,
        private_root: Option<PathBuf>,
        typed_resume: bool,
    }
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Phase {
        Pinned,
        Read,
    }
    impl Prepared {
        pub fn open(
            root: &Path,
            path: &RelativePath,
            kind: Kind,
            search_path: &OsStr,
            cancel: &Cancellation,
        ) -> Result<Self> {
            Self::open_with(root, path, kind, search_path, cancel, |_| {})
        }
        fn open_with(
            root: &Path,
            path: &RelativePath,
            kind: Kind,
            search_path: &OsStr,
            cancel: &Cancellation,
            mut probe: impl FnMut(Phase),
        ) -> Result<Self> {
            let directories = paths(search_path)?;
            let program = resolve(&directories, kind.name(), cancel)?.ok_or(Error::Unavailable)?;
            let directory = Directory::open(root, cancel)?;
            probe(Phase::Pinned);
            cancel.check().map_err(artifact)?;
            let meta = fs::symlink_metadata(root.join(path.as_str())).map_err(|_| Error::Io)?;
            if !meta.is_file() {
                return Err(Error::Invalid);
            }
            if meta.len() > limits::FILE_BYTES as u64 {
                return Err(Error::Limit);
            }
            if meta.len() == 0 {
                return Err(Error::Invalid);
            }
            #[cfg(target_os = "linux")]
            let stamp = Stamp::new(
                meta.len(),
                meta.dev(),
                meta.ino(),
                meta.mtime(),
                u32::try_from(meta.mtime_nsec()).map_err(|_| Error::Invalid)?,
            )
            .map_err(artifact)?;
            #[cfg(not(target_os = "linux"))]
            let stamp = {
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .unwrap_or_default();
                Stamp::new(
                    meta.len(),
                    0,
                    0,
                    modified.as_secs() as i64,
                    modified.subsec_nanos(),
                )
                .map_err(artifact)?
            };
            let selected = SelectedFile::open(root, path, stamp, cancel).map_err(artifact)?;
            #[cfg(target_os = "linux")]
            if selected.project_identity() != directory.identity {
                return Err(Error::Changed);
            }
            let bytes = selected.read(0, cancel).map_err(artifact)?;
            if bytes.len() as u64 != stamp.size() {
                return Err(Error::Changed);
            }
            let snapshot = std::str::from_utf8(&bytes).map_err(|_| Error::Invalid)?;
            let args = kind.initial_args(snapshot)?;
            let digest = Sha256::digest(&bytes).into();
            probe(Phase::Read);
            directory.check(cancel)?;
            Ok(Self {
                kind,
                program,
                args,
                directory,
                digest,
            })
        }
        pub fn revalidate(&self, search_path: &OsStr, cancel: &Cancellation) -> Result<()> {
            self.directory.check(cancel)?;
            if resolve(&paths(search_path)?, self.kind.name(), cancel)?.as_ref()
                != Some(&self.program)
            {
                return Err(Error::Changed);
            }
            Ok(())
        }
        pub fn kind(&self) -> Kind {
            self.kind
        }
        pub fn digest(&self) -> &[u8; 32] {
            &self.digest
        }
        pub fn into_launch(self) -> InitialLaunch {
            InitialLaunch {
                executable: self.kind.name(),
                program: self.program,
                args: self.args,
                directory: self.directory,
                verify_directory_on_spawn: false,
                private_root: None,
                typed_resume: false,
            }
        }
    }
    impl InitialLaunch {
        pub fn is_agent(&self, kind: sodashitsu_protocol::agent_kind::AgentKind) -> bool {
            self.executable == kind.executable()
        }
        pub fn is_typed_resume(&self, kind: sodashitsu_protocol::agent_kind::AgentKind) -> bool {
            self.typed_resume && self.is_agent(kind)
        }
        pub fn resume(
            root: &Path,
            engine: sodashitsu_protocol::agent_report::ReportedEngine,
            session: &sodashitsu_protocol::agent_history::ResumeSessionId,
            search_path: &OsStr,
            cancel: &Cancellation,
        ) -> Result<Self> {
            use sodashitsu_protocol::{
                agent_kind::AgentKind,
                agent_report::{Engine, ReportedEngine},
            };

            if engine.parse_session(session.as_str()).is_none() {
                return Err(Error::Invalid);
            }
            let kind = match engine {
                ReportedEngine::Core(Engine::Claude) => AgentKind::Claude,
                ReportedEngine::Core(Engine::Codex) => AgentKind::Codex,
                ReportedEngine::Copilot => AgentKind::Copilot,
                ReportedEngine::Agy => AgentKind::Agy,
                ReportedEngine::Muse => AgentKind::Muse,
                ReportedEngine::Grok => AgentKind::Grok,
                ReportedEngine::Cursor => AgentKind::Cursor,
            };
            let mut launch = Self::interactive(root, kind, search_path, cancel)?;
            let id = OsString::from(session.as_str());
            launch.args = match engine {
                ReportedEngine::Core(Engine::Claude)
                | ReportedEngine::Copilot
                | ReportedEngine::Grok
                | ReportedEngine::Cursor => {
                    vec!["--resume".into(), id]
                }
                ReportedEngine::Agy => vec!["--conversation".into(), id],
                ReportedEngine::Muse => vec!["resume".into(), id],
                ReportedEngine::Core(Engine::Codex) => vec![
                    "resume".into(),
                    id,
                    "--cd".into(),
                    launch.directory.logical.as_os_str().to_owned(),
                ],
            };
            launch.typed_resume = true;
            Ok(launch)
        }

        pub fn machine_instruction(
            root: &Path,
            engine: sodashitsu_protocol::agent_report::Engine,
            instruction: &crate::machine_operator::Instruction,
            search_path: &OsStr,
            cancel: &Cancellation,
            mcp: MachineMcp<'_>,
        ) -> Result<Self> {
            let prefix = format!(
                "You are on the operator machine. Use remote_work from MCP server {} for file access and command execution in the fixed connected project. Follow this checked initial instruction.\n\n",
                mcp.name,
            );
            debug_assert!(prefix.len() <= limits::PROMPT_PREFIX_BYTES);
            let mut launch = Self::interactive(root, engine, search_path, cancel)?;
            launch.args = mcp.arguments(engine);
            let mut prompt = OsString::from(prefix);
            prompt.push(instruction.as_str());
            launch.args.push(prompt);
            Ok(launch)
        }

        pub fn interactive(
            root: &Path,
            engine: impl Into<sodashitsu_protocol::agent_kind::AgentKind>,
            search_path: &OsStr,
            cancel: &Cancellation,
        ) -> Result<Self> {
            let executable = engine.into().executable();
            let program =
                resolve(&paths(search_path)?, executable, cancel)?.ok_or(Error::Unavailable)?;
            Ok(Self {
                executable,
                program,
                args: Vec::new(),
                directory: Directory::open(root, cancel)?,
                verify_directory_on_spawn: true,
                private_root: None,
                typed_resume: false,
            })
        }

        pub fn revalidate(&self, search_path: &OsStr, cancel: &Cancellation) -> Result<()> {
            self.directory.check(cancel)?;
            if resolve(&paths(search_path)?, self.executable, cancel)?.as_ref()
                != Some(&self.program)
            {
                return Err(Error::Changed);
            }
            Ok(())
        }

        /// Recheck the named project after the pane queue and blocking spawn wait.
        /// The held descriptor prevents the old inode from being recycled.
        pub fn verify_before_spawn(&self) -> Result<()> {
            if self.verify_directory_on_spawn {
                let cancel = Cancellation::new(Duration::from_secs(1)).map_err(artifact)?;
                self.directory.check(&cancel)?;
            }
            Ok(())
        }

        pub fn require_private_root(mut self, root: &Path) -> Result<Self> {
            if !self.verify_directory_on_spawn
                || !root.is_absolute()
                || !self.directory.logical.starts_with(root)
            {
                return Err(Error::Invalid);
            }
            self.private_root = Some(root.to_owned());
            Ok(self)
        }

        pub fn guarded_project(&self) -> Option<(&Path, u64, u64, Option<&Path>)> {
            self.verify_directory_on_spawn.then_some((
                self.directory.logical.as_path(),
                self.directory.identity.0,
                self.directory.identity.1,
                self.private_root.as_deref(),
            ))
        }

        pub fn matches_directory(&self, device: u64, inode: u64) -> bool {
            self.directory.identity == (device, inode)
        }

        pub fn program(&self) -> &Path {
            &self.program
        }
        pub fn args(&self) -> &[OsString] {
            &self.args
        }
        pub fn cwd(&self) -> &Path {
            &self.directory.cwd
        }
    }
    #[cfg(all(test, target_os = "linux"))]
    mod tests;
}
pub(crate) use linux::kinds;
pub use linux::{InitialLaunch, MachineMcp, Prepared};
