//! Linux launch preparation. Does not authorize or execute extensions.
use std::{collections::BTreeMap, ffi::OsString, path::PathBuf};

pub type Environment = BTreeMap<OsString, OsString>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    User,
    Project,
}
impl Scope {
    fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Project => "project",
        }
    }
}

/// IDs and the actual listening URL are supplied by the controller, never inferred.
#[derive(Clone, Debug)]
pub struct Context {
    pub id: String,
    pub scope: Scope,
    pub root: Option<PathBuf>,
    pub run_id: String,
    pub server_url: Option<OsString>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrepareError {
    UnsupportedPlatform,
    AbsolutePathRequired,
    InvalidNode,
    NodeIsSelf,
    NodeNotFound,
    SelfIdentityUnavailable,
    PackageUnverified,
}
impl std::fmt::Display for PrepareError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::UnsupportedPlatform => "launch preparation is unsupported on this platform",
            Self::AbsolutePathRequired => "an absolute launch path is required",
            Self::InvalidNode => "configured Node candidate is not an executable file",
            Self::NodeIsSelf => "Node candidate is this executable",
            Self::NodeNotFound => "no executable Node candidate found",
            Self::SelfIdentityUnavailable => "cannot identify the current executable",
            Self::PackageUnverified => "managed extension package is not verified",
        })
    }
}
impl std::error::Error for PrepareError {}

const DROPPED: &[&str] = &[
    "SODACTL_URL",
    "SODACTL_TOKEN",
    "SODA_PANE_ID",
    "SODA_SERVER_URL",
    "SODA_AGENT_REPORT_SOCKET",
    "SODA_PANE_SOCKET",
    "SODA_SESSION",
    "SODA_HANDOFF_NONCE",
    "SODA_ACTIVE_WORKSPACE_ID",
    "SODA_ACTIVE_TAB_ID",
    "SODA_ACTIVE_PANE_ID",
    "SODA_ACTIVE_PANE_CWD",
    "SODA_COMMAND_ID",
    "SODA_EXTENSION_ID",
    "SODA_EXTENSION_SCOPE",
    "SODA_PROJECT_ROOT",
    "SODA_EXTENSION_RUN_ID",
];

fn supported() -> Result<(), PrepareError> {
    if cfg!(any(unix, windows)) {
        Ok(())
    } else {
        Err(PrepareError::UnsupportedPlatform)
    }
}

fn project_path(value: &std::ffi::OsStr) -> OsString {
    let absolute = std::env::split_paths(value).filter(|p| p.is_absolute());
    // split_paths cannot introduce a separator into an entry on Linux.
    let safe = std::env::join_paths(absolute).expect("split PATH entries can be rejoined");
    if safe.is_empty() {
        #[cfg(windows)]
        {
            let root = std::env::var_os("SystemRoot")
                .or_else(|| std::env::var_os("windir"))
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
            std::env::join_paths([root.join("System32"), root])
                .unwrap_or_else(|_| r"C:\Windows\System32;C:\Windows".into())
        }
        #[cfg(not(windows))]
        {
            "/usr/local/bin:/usr/bin:/bin".into()
        }
    } else {
        safe
    }
}

/// Removes stale Sodashitsu capabilities; ordinary user variables are retained.
/// This is not a general credential scrubber or sandbox.
pub fn build_environment(
    base: &Environment,
    context: &Context,
) -> Result<Environment, PrepareError> {
    supported()?;
    let mut env: Environment = base
        .iter()
        .filter(|(key, _)| {
            !DROPPED.iter().any(|k| {
                #[cfg(windows)]
                {
                    key.to_str().is_some_and(|s| s.eq_ignore_ascii_case(k))
                }
                #[cfg(not(windows))]
                {
                    key.as_os_str() == std::ffi::OsStr::new(k)
                }
            })
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if context.scope == Scope::Project {
        #[cfg(windows)]
        {
            let path_keys: Vec<OsString> = env
                .keys()
                .filter(|k| k.to_str().is_some_and(|s| s.eq_ignore_ascii_case("PATH")))
                .cloned()
                .collect();
            for key in path_keys {
                if let Some(path) = env.get_mut(&key) {
                    *path = project_path(path);
                }
            }
        }
        #[cfg(not(windows))]
        if let Some(path) = env.get_mut(std::ffi::OsStr::new("PATH")) {
            *path = project_path(path);
        }
    }
    env.insert("SODA_EXTENSION_ID".into(), context.id.clone().into());
    env.insert("SODA_EXTENSION_SCOPE".into(), context.scope.as_str().into());
    env.insert(
        "SODA_EXTENSION_RUN_ID".into(),
        context.run_id.clone().into(),
    );
    if context.scope == Scope::Project
        && let Some(root) = &context.root
    {
        env.insert("SODA_PROJECT_ROOT".into(), root.as_os_str().to_owned());
    }
    if let Some(url) = &context.server_url
        && !url.is_empty()
    {
        env.insert("SODA_SERVER_URL".into(), url.clone());
    }
    Ok(env)
}

/// Finds an executable file called Node, without executing a version probe.
/// A candidate's name/permissions do not establish its identity or trustworthiness.
/// Relative user PATH entries are resolved against `cwd`; project PATH is filtered.
pub fn resolve_node(
    configured: Option<&std::path::Path>,
    env: &Environment,
    scope: Scope,
    cwd: &std::path::Path,
) -> Result<PathBuf, PrepareError> {
    supported()?;
    if !cwd.is_absolute() {
        return Err(PrepareError::AbsolutePathRequired);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let own_path = std::env::current_exe()
            .map_err(|_| PrepareError::SelfIdentityUnavailable)?;
        let own = std::fs::metadata(&own_path)
            .map_err(|_| PrepareError::SelfIdentityUnavailable)?;
        let candidate = |path: &std::path::Path| -> Result<PathBuf, PrepareError> {
            let resolved = std::fs::canonicalize(path).map_err(|_| PrepareError::InvalidNode)?;
            let meta = std::fs::metadata(&resolved).map_err(|_| PrepareError::InvalidNode)?;
            if meta.dev() == own.dev() && meta.ino() == own.ino() {
                return Err(PrepareError::NodeIsSelf);
            }
            if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
                return Err(PrepareError::InvalidNode);
            }
            Ok(resolved)
        };
        if let Some(path) = configured {
            if !path.is_absolute() {
                return Err(PrepareError::AbsolutePathRequired);
            }
            return candidate(path);
        }
        let path = env
            .get(std::ffi::OsStr::new("PATH"))
            .ok_or(PrepareError::NodeNotFound)?;
        let safe;
        let path = if scope == Scope::Project {
            safe = project_path(path);
            &safe
        } else {
            path
        };
        for dir in std::env::split_paths(path) {
            let dir = if dir.is_absolute() {
                dir
            } else {
                cwd.join(dir)
            };
            if let Ok(node) = candidate(&dir.join("node")) {
                return Ok(node);
            }
        }
        Err(PrepareError::NodeNotFound)
    }
    #[cfg(windows)]
    {
        let own_path = std::env::current_exe()
            .and_then(std::fs::canonicalize)
            .map_err(|_| PrepareError::SelfIdentityUnavailable)?;
        let candidate = |path: &std::path::Path| -> Result<PathBuf, PrepareError> {
            let resolved = std::fs::canonicalize(path).map_err(|_| PrepareError::InvalidNode)?;
            if own_path == resolved {
                return Err(PrepareError::NodeIsSelf);
            }
            let meta = std::fs::metadata(&resolved).map_err(|_| PrepareError::InvalidNode)?;
            if !meta.is_file() {
                return Err(PrepareError::InvalidNode);
            }
            Ok(resolved)
        };
        if let Some(path) = configured {
            if !path.is_absolute() {
                return Err(PrepareError::AbsolutePathRequired);
            }
            return candidate(path);
        }
        let path = env
            .iter()
            .find(|(k, _)| k.to_str().is_some_and(|s| s.eq_ignore_ascii_case("PATH")))
            .map(|(_, v)| v.clone())
            .ok_or(PrepareError::NodeNotFound)?;
        let path = if scope == Scope::Project {
            project_path(&path)
        } else {
            path
        };
        for dir in std::env::split_paths(&path) {
            let dir = if dir.is_absolute() { dir } else { cwd.join(dir) };
            for name in ["node.exe", "node.cmd"] {
                if let Ok(node) = candidate(&dir.join(name)) {
                    return Ok(node);
                }
            }
        }
        Err(PrepareError::NodeNotFound)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (configured, env, scope);
        Err(PrepareError::UnsupportedPlatform)
    }
}

#[cfg(feature = "process")]
pub fn prepare_native(
    program: &std::path::Path,
    args: Vec<OsString>,
    cwd: &std::path::Path,
    base: &Environment,
    context: &Context,
) -> Result<crate::process::LaunchSpec, PrepareError> {
    supported()?;
    if !program.is_absolute() || !cwd.is_absolute() {
        return Err(PrepareError::AbsolutePathRequired);
    }
    Ok(crate::process::LaunchSpec {
        program: program.to_owned(),
        args,
        cwd: cwd.to_owned(),
        env: build_environment(base, context)?,
    })
}

#[cfg(feature = "process")]
pub fn prepare_javascript(
    script: &std::path::Path,
    args: Vec<OsString>,
    cwd: &std::path::Path,
    base: &Environment,
    context: &Context,
    configured_node: Option<&std::path::Path>,
) -> Result<crate::process::LaunchSpec, PrepareError> {
    supported()?;
    if !script.is_absolute() || !cwd.is_absolute() {
        return Err(PrepareError::AbsolutePathRequired);
    }
    let env = build_environment(base, context)?;
    let program = resolve_node(configured_node, &env, context.scope, cwd)?;
    let mut argv = vec![script.as_os_str().to_owned()];
    argv.extend(args);
    Ok(crate::process::LaunchSpec {
        program,
        args: argv,
        cwd: cwd.to_owned(),
        env,
    })
}
