//! Noninteractive Claude and Codex processes dedicated to summary generation.
mod cursor;
pub(super) mod oneshot;
pub(super) mod process;
mod settings;
#[cfg(test)]
mod tests;

use super::record::{Settings, TEXT_LIMIT};
use serde::Deserialize;
use serde_json::Value;
use sodashitsu_persist::{
    Error as PersistError, Kind,
    file::{BoundedFile, ParentDir, ReadPolicy},
    operation::{Context, OperationPool},
};
#[cfg(test)]
use sodashitsu_protocol::agent_report::Engine;
use sodashitsu_protocol::{agent_report::SessionId, agent_summary::RunnerKind};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::Arc,
    time::{Duration, Instant},
};

pub(super) const TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Invalid,
    Config,
    Cancelled,
    TimedOut,
    Spawn,
    OutputLimit,
    ModelUnavailable,
    Failed,
}

impl Failure {
    fn context(error: PersistError) -> Self {
        match error.kind {
            Kind::Cancelled => Self::Cancelled,
            Kind::TimedOut => Self::TimedOut,
            _ => Self::Config,
        }
    }
}

pub(super) struct Executor {
    codex_home: PathBuf,
    auth_refresh: tokio::sync::Mutex<()>,
    configuration_io: OperationPool,
    work_root: PathBuf,
    #[cfg(test)]
    fixture: std::sync::Mutex<Option<Fixture>>,
}

#[cfg(test)]
struct Fixture {
    programs: [PathBuf; 2],
    codex_source: PathBuf,
}

pub(super) struct Output {
    pub text: String,
    pub session_id: Option<SessionId>,
}

impl Executor {
    pub(super) fn new(state: &Path, work_root: PathBuf) -> Self {
        Self {
            codex_home: state.join("summary-codex"),
            auth_refresh: tokio::sync::Mutex::new(()),
            configuration_io: OperationPool::new(),
            work_root,
            #[cfg(test)]
            fixture: std::sync::Mutex::default(),
        }
    }

    /// Keep the private Codex configuration refresh serialized even if its
    /// caller is abandoned while a file replacement is already in progress.
    pub(super) async fn prepare(
        self: &Arc<Self>,
        engine: impl Into<RunnerKind>,
    ) -> Result<(), Failure> {
        if engine.into() != RunnerKind::Codex {
            return Ok(());
        }
        let executor = self.clone();
        tokio::spawn(async move {
            let _refresh = executor.auth_refresh.lock().await;
            settings::prepare(
                &executor.configuration_io,
                executor.codex_source(),
                executor.codex_home.clone(),
            )
            .await
        })
        .await
        .map_err(|_| Failure::Config)?
    }

    /// The owner awaits configuration first, then starts a separate cancellable
    /// process operation with the CLI deadline.
    pub(super) fn run(
        &self,
        context: &Context,
        settings: &Settings,
        resume: Option<&SessionId>,
        prompt: &[u8],
        spawn: impl FnOnce(Command, Option<&SessionId>) -> Result<(Child, Instant), Failure>,
    ) -> Result<Output, Failure> {
        if resume.is_some_and(|id| {
            settings
                .engine
                .core()
                .is_none_or(|engine| !super::sessions::valid_dedicated_id(engine, id))
        }) {
            return Err(Failure::Invalid);
        }
        let settings = normalized(settings)?;
        if settings.engine == RunnerKind::Cursor && settings.model.is_empty() {
            return Err(Failure::Invalid);
        }
        let directory = tempfile::Builder::new()
            .prefix("soda-summary-")
            .tempdir_in(&self.work_root)
            .map_err(|_| Failure::Config)?;
        if settings.engine == RunnerKind::Cursor {
            return cursor::run(context, &settings, prompt, directory.path(), spawn);
        }
        let mut command = if settings.engine.core().is_some() {
            let mut command = self.command(settings.engine);
            command.current_dir(directory.path());
            clean_environment(&mut command);
            command
        } else {
            oneshot::command(context, &settings, prompt, directory.path())?
        };
        let expected = match settings.engine {
            RunnerKind::Claude => {
                let id = match resume {
                    Some(id) => id.clone(),
                    None => SessionId::parse(
                        &sodashitsu_domain::new_id()
                            .map_err(|_| Failure::Spawn)?
                            .to_string(),
                    )
                    .ok_or(Failure::Spawn)?,
                };
                claude_args(&mut command, &settings, &id, resume.is_some());
                Some(id)
            }
            RunnerKind::Codex => {
                command.env("CODEX_HOME", &self.codex_home);
                codex_args(
                    &mut command,
                    &settings,
                    resume,
                    directory.path().join("summary.txt").as_path(),
                );
                resume.cloned()
            }
            RunnerKind::Muse | RunnerKind::Agy | RunnerKind::Copilot | RunnerKind::Grok => None,
            RunnerKind::Cursor => return Err(Failure::ModelUnavailable),
        };
        let input = process::sealed_input(prompt).map_err(process_failure)?;
        let captured = process::capture(context, command, input, |command| {
            spawn(command, expected.as_ref()).map_err(process::Failure::Start)
        })
        .map_err(process_failure)?;
        if !captured.status.success() {
            return Err(cli_failure(&captured));
        }
        let output = match settings.engine {
            RunnerKind::Claude => claude_output(&captured.stdout),
            RunnerKind::Codex => codex_output(context, directory.path(), &captured.stdout),
            RunnerKind::Muse | RunnerKind::Agy | RunnerKind::Copilot | RunnerKind::Grok => {
                oneshot::output(settings.engine, &captured.stdout)
            }
            RunnerKind::Cursor => return Err(Failure::ModelUnavailable),
        }?;
        if expected.is_some_and(|id| Some(id) != output.session_id) || output.text.trim().is_empty()
        {
            return Err(Failure::Failed);
        }
        process::ensure_running(context, captured.deadline).map_err(process_failure)?;
        Ok(output)
    }

    #[cfg(test)]
    pub(super) fn fixture_programs(&self, programs: [PathBuf; 2], codex_source: PathBuf) {
        *self.fixture.lock().unwrap() = Some(Fixture {
            programs,
            codex_source,
        });
    }

    fn codex_source(&self) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(fixture) = self.fixture.lock().unwrap().as_ref() {
            return Some(fixture.codex_source.clone());
        }
        std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".codex")))
    }

    fn command(&self, engine: RunnerKind) -> Command {
        #[cfg(test)]
        if let Some(fixture) = self.fixture.lock().unwrap().as_ref() {
            return Command::new(&fixture.programs[usize::from(engine == RunnerKind::Codex)]);
        }
        Command::new(engine.as_str())
    }
}

pub(super) fn normalized(settings: &Settings) -> Result<Settings, Failure> {
    let mut settings = settings.clone();
    let efforts: &[&str] = match settings.engine {
        RunnerKind::Claude => &["", "low", "medium", "high", "xhigh", "max"],
        RunnerKind::Codex | RunnerKind::Muse => &[
            "", "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
        ],
        RunnerKind::Agy => &["", "low", "medium", "high", "xhigh", "max"],
        RunnerKind::Copilot | RunnerKind::Grok => &[
            "", "none", "minimal", "low", "medium", "high", "xhigh", "max",
        ],
        RunnerKind::Cursor => &[""],
    };
    if !settings.valid() || !efforts.contains(&settings.effort.as_str()) {
        return Err(Failure::Invalid);
    }
    if settings.engine == RunnerKind::Codex {
        let lower = settings.model.to_ascii_lowercase();
        if lower.strip_prefix("gpt-").is_some_and(|model| {
            model.starts_with(|character: char| character.is_ascii_digit())
                && model
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        }) {
            settings.model = lower;
        }
    }
    Ok(settings)
}

pub(super) fn clean_environment(command: &mut Command) {
    for (name, _) in std::env::vars_os() {
        let bytes = name.as_encoded_bytes();
        if matches!(
            bytes,
            b"CLAUDECODE" | b"CLAUDE_CODE_SESSION_ID" | b"CODEX_THREAD_ID"
        ) || bytes.starts_with(b"SODA_")
            || bytes.starts_with(b"SODACTL_")
        {
            command.env_remove(name);
        }
    }
}

fn claude_args(command: &mut Command, settings: &Settings, id: &SessionId, resume: bool) {
    command.args([
        "-p",
        "--output-format",
        "json",
        "--tools",
        "",
        "--disallowedTools",
        "mcp__*",
        "--strict-mcp-config",
        "--mcp-config",
        r#"{"mcpServers":{}}"#,
        "--settings",
        r#"{"disableAllHooks":true}"#,
        if resume { "--resume" } else { "--session-id" },
        id.as_str(),
    ]);
    if !settings.model.is_empty() {
        command.args(["--model", &settings.model]);
    }
    if !settings.effort.is_empty() {
        command.args(["--effort", &settings.effort]);
    }
}

fn codex_args(command: &mut Command, settings: &Settings, resume: Option<&SessionId>, path: &Path) {
    command.args(["-a", "never", "-s", "read-only", "exec"]);
    if let Some(id) = resume {
        command.args(["resume", id.as_str()]);
    }
    command
        .args(["--skip-git-repo-check", "--json", "--output-last-message"])
        .arg(path);
    if !settings.model.is_empty() {
        command.args(["--model", &settings.model]);
    }
    if !settings.effort.is_empty() {
        command.args([
            "-c",
            &format!(r#"model_reasoning_effort="{}""#, settings.effort),
        ]);
    }
    command.arg("-");
}

fn process_failure(error: process::Failure) -> Failure {
    match error {
        process::Failure::Context(error) => Failure::context(error),
        process::Failure::Start(error) => error,
        process::Failure::Io => Failure::Failed,
        process::Failure::InputLimit => Failure::Invalid,
        process::Failure::OutputLimit => Failure::OutputLimit,
    }
}

#[derive(Deserialize)]
struct ClaudeResult {
    result: String,
    session_id: String,
    #[serde(default)]
    is_error: bool,
}

fn claude_output(stdout: &[u8]) -> Result<Output, Failure> {
    let parsed: ClaudeResult = serde_json::from_slice(stdout).map_err(|_| Failure::Failed)?;
    if parsed.is_error {
        return Err(Failure::Failed);
    }
    Ok(Output {
        text: parsed.result,
        session_id: Some(SessionId::parse(&parsed.session_id).ok_or(Failure::Failed)?),
    })
}

fn codex_output(context: &Context, directory: &Path, stdout: &[u8]) -> Result<Output, Failure> {
    let mut session_id = None;
    let mut completed = false;
    for line in stdout.split(|byte| *byte == b'\n') {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let row = serde_json::from_slice::<Value>(line).map_err(|_| Failure::Failed)?;
        match row["type"].as_str().ok_or(Failure::Failed)? {
            "thread.started" if !completed => {
                let id = row["thread_id"]
                    .as_str()
                    .filter(|value| {
                        value
                            .as_bytes()
                            .first()
                            .is_some_and(u8::is_ascii_alphanumeric)
                    })
                    .and_then(SessionId::parse)
                    .ok_or(Failure::Failed)?;
                if session_id.replace(id.clone()).is_some_and(|old| old != id) {
                    return Err(Failure::Failed);
                }
            }
            "turn.completed" if session_id.is_some() && !completed => completed = true,
            "turn.failed" | "error" | "turn.completed" | "thread.started" => {
                return Err(Failure::Failed);
            }
            _ => {}
        }
    }
    let session_id = session_id.filter(|_| completed).ok_or(Failure::Failed)?;
    let parent = ParentDir::open(context, directory).map_err(Failure::context)?;
    let policy = ReadPolicy::private(TEXT_LIMIT).map_err(Failure::context)?;
    let body = BoundedFile::open_at(context, &parent, Path::new("summary.txt"), policy)
        .and_then(|file| file.read_stable(context))
        .map_err(|error| match error.kind {
            Kind::TooLarge => Failure::OutputLimit,
            Kind::Cancelled | Kind::TimedOut => Failure::context(error),
            _ => Failure::Failed,
        })?;
    Ok(Output {
        text: String::from_utf8(body).map_err(|_| Failure::Failed)?,
        session_id: Some(session_id),
    })
}

fn cli_failure(captured: &process::Captured) -> Failure {
    fn unsupported(raw: &[u8]) -> bool {
        let text = String::from_utf8_lossy(raw).to_ascii_lowercase();
        text.contains("unsupported model")
            || text.split("model").skip(1).any(|rest| {
                let nearby: String = rest.chars().take(200).collect();
                [
                    "not supported",
                    "does not exist",
                    "not found",
                    "unavailable",
                    "not available",
                ]
                .iter()
                .any(|message| nearby.contains(message))
            })
    }
    let model_failure = captured.stdout.split(|byte| *byte == b'\n').any(|line| {
        let Ok(row) = serde_json::from_slice::<Value>(line) else {
            return false;
        };
        matches!(row["type"].as_str(), Some("error" | "turn.failed"))
            && row["error"]["message"]
                .as_str()
                .or_else(|| row["message"].as_str())
                .is_some_and(|message| unsupported(message.as_bytes()))
    });
    if unsupported(&captured.diagnostic) || model_failure {
        Failure::ModelUnavailable
    } else {
        Failure::Failed
    }
}
