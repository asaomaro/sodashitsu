//! Fixed one-shot summary runners and their isolated credential projection.
use super::{Failure, Output, Settings};
use serde_json::{Value, json};
use sodashitsu_persist::{
    Kind,
    file::{BoundedFile, ReadPolicy},
    operation::Context,
};
use sodashitsu_protocol::agent_summary::RunnerKind;
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

const LIMIT: usize = 512 * 1024;

fn read(context: &Context, path: &Path) -> Result<Option<Vec<u8>>, Failure> {
    let policy = ReadPolicy::private(LIMIT).map_err(Failure::context)?;
    match BoundedFile::open(context, path, policy) {
        Ok(file) => file
            .read_stable(context)
            .map(Some)
            .map_err(Failure::context),
        Err(error) if error.kind == Kind::Io(io::ErrorKind::NotFound) => Ok(None),
        Err(error) => Err(Failure::context(error)),
    }
}
fn dir(path: &Path) -> Result<(), Failure> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path).map_err(|_| Failure::Config)
}
fn write(path: &Path, bytes: &[u8]) -> Result<(), Failure> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).map_err(|_| Failure::Config)?;
    file.write_all(bytes).map_err(|_| Failure::Config)
}
fn copy(context: &Context, source: &Path, target: &Path) -> Result<(), Failure> {
    if let Some(bytes) = read(context, source)? {
        write(target, &bytes)?;
    }
    Ok(())
}
fn filtered(
    context: &Context,
    source: &Path,
    target: &Path,
    keys: &[&str],
    muse: bool,
) -> Result<(), Failure> {
    let mut out = serde_json::Map::new();
    if let Some(bytes) = read(context, source)? {
        let parsed: Value = serde_json::from_slice(&bytes).map_err(|_| Failure::Config)?;
        let object = parsed.as_object().ok_or(Failure::Config)?;
        for key in keys {
            if let Some(value) = object.get(*key) {
                out.insert((*key).into(), value.clone());
            }
        }
    }
    if muse {
        out.insert("schema_version".into(), json!(1));
    }
    let bytes = serde_json::to_vec(&out).map_err(|_| Failure::Config)?;
    if bytes.len() > LIMIT {
        return Err(Failure::Config);
    }
    write(target, &bytes)
}
fn var_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}
fn source_home() -> Result<PathBuf, Failure> {
    var_path("HOME").ok_or(Failure::Config)
}
fn safe_path() -> std::ffi::OsString {
    let paths = std::env::var_os("PATH")
        .map(|p| {
            std::env::split_paths(&p)
                .filter(|p| p.is_absolute())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    std::env::join_paths(paths).unwrap_or_default()
}
fn program(name: &str) -> Result<PathBuf, Failure> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for dir in std::env::split_paths(&safe_path()) {
            let path = dir.join(name);
            if let Ok(path) = fs::canonicalize(path) {
                if fs::metadata(&path)
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                {
                    return Ok(path);
                }
            }
        }
    }
    #[cfg(windows)]
    {
        let candidates = [
            format!("{name}.exe"),
            format!("{name}.cmd"),
            format!("{name}.bat"),
            name.to_owned(),
        ];
        for dir in std::env::split_paths(&safe_path()) {
            for candidate in &candidates {
                let path = dir.join(candidate);
                if let Ok(path) = fs::canonicalize(path)
                    && fs::metadata(&path).is_ok_and(|m| m.is_file())
                {
                    return Ok(path);
                }
            }
        }
    }
    Err(Failure::ModelUnavailable)
}
fn muse_config(context: &Context, home: &Path, config: &Path) -> Result<(), Failure> {
    let source = var_path("XDG_CONFIG_HOME")
        .unwrap_or_else(|| home.join(".config"))
        .join("muse");
    let dest = config.join("muse");
    dir(&dest)?;
    copy(context, &source.join("auth.json"), &dest.join("auth.json"))?;
    filtered(
        context,
        &source.join("settings.json"),
        &dest.join("settings.json"),
        &[
            "provider",
            "model",
            "model_reasoning_efforts",
            "contributor_mode_enabled",
            "contributor_mode_disclosure_acknowledged",
        ],
        true,
    )
}
fn grok_config(
    context: &Context,
    home: &Path,
    private: &Path,
    cmd: &mut Command,
) -> Result<(), Failure> {
    let source = var_path("GROK_AUTH_PATH").unwrap_or_else(|| {
        var_path("GROK_HOME")
            .unwrap_or_else(|| home.join(".grok"))
            .join("auth.json")
    });
    let dest = private.join(".grok");
    dir(&dest)?;
    if let Some(bytes) = read(context, &source)? {
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| Failure::Config)?;
        if !value.is_object() {
            return Err(Failure::Config);
        }
        write(&dest.join("auth.json"), &bytes)?;
    }
    write(
        &dest.join("requirements.toml"),
        b"allow_managed_hooks_only = true\n",
    )?;
    cmd.env("GROK_HOME", &dest)
        .env("GROK_AUTH_PATH", dest.join("auth.json"));
    for key in ["GROK_API_KEY", "GROK_AUTH_TOKEN", "GROK_DEPLOYMENT_KEY"] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    Ok(())
}
fn agy_command(home: &Path, private: &Path, work: &Path) -> Result<Command, Failure> {
    let executable = program("agy")?;
    let bwrap = Path::new("/usr/bin/bwrap");
    if !bwrap.is_file() {
        return Err(Failure::ModelUnavailable);
    }
    let mut cmd = Command::new(bwrap);
    cmd.args(["--ro-bind", "/", "/", "--bind"])
        .arg(private)
        .arg(home)
        .arg("--bind")
        .arg(work)
        .arg(work)
        .args(["--proc", "/proc", "--dev", "/dev", "--die-with-parent"]);
    if let Ok(relative) = executable.strip_prefix(home) {
        let mapped = private.join(relative);
        dir(mapped.parent().ok_or(Failure::Config)?)?;
        write(&mapped, b"")?;
        cmd.arg("--ro-bind")
            .arg(&executable)
            .arg(home.join(relative));
    }
    cmd.arg("--").arg(executable);
    Ok(cmd)
}
fn agy_config(context: &Context, home: &Path, private: &Path) -> Result<(), Failure> {
    let source = home.join(".gemini/antigravity-cli");
    let dest = private.join(".gemini/antigravity-cli");
    dir(&dest)?;
    for name in ["antigravity-oauth-token", "installation_id"] {
        copy(context, &source.join(name), &dest.join(name))?;
    }
    filtered(
        context,
        &source.join("settings.json"),
        &dest.join("settings.json"),
        &[
            "model",
            "effort",
            "modelProvider",
            "gcp",
            "customModelsConfig",
            "dataCollectionEnabled",
            "telemetryEnabled",
        ],
        false,
    )
}
fn model(command: &mut Command, settings: &Settings) {
    if !settings.model.is_empty() {
        command.args(["--model", &settings.model]);
    }
    if !settings.effort.is_empty() {
        let flag = if settings.engine == RunnerKind::Agy {
            "--effort"
        } else {
            "--reasoning-effort"
        };
        command.args([flag, &settings.effort]);
    }
}

pub(super) fn command(
    context: &Context,
    settings: &Settings,
    prompt: &[u8],
    work: &Path,
) -> Result<Command, Failure> {
    context.ensure_live().map_err(Failure::context)?;
    let home = source_home()?;
    let private = work.join("home");
    dir(&private)?;
    let config = private.join(".config");
    let data = private.join(".local/share");
    let cache = private.join(".cache");
    let state = private.join(".local/state");
    for path in [&config, &data, &cache, &state] {
        dir(path)?;
    }
    let mut cmd = if settings.engine == RunnerKind::Agy {
        agy_command(&home, &private, work)?
    } else {
        Command::new(settings.engine.as_str())
    };
    cmd.env_clear()
        .env("PATH", safe_path())
        .env("HOME", &private)
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_DATA_HOME", &data)
        .env("XDG_CACHE_HOME", &cache)
        .env("XDG_STATE_HOME", &state)
        .current_dir(work);
    match settings.engine {
        RunnerKind::Muse => {
            muse_config(context, &home, &config)?;
            let path = work.join("prompt");
            write(&path, prompt)?;
            cmd.env("MUSE_NO_AUTO_UPDATE", "1").env("MUSE_LOGIN", "0");
            cmd.args([
                "exec",
                "--json",
                "--preset",
                "empty",
                "--disable-shell",
                "--disable-write",
                "--disable-web-tools",
                "--disable-reminders",
                "--disable-request-user-input",
                "--no-foreign-personal-context",
                "--max-model-steps",
                "1",
                "--no-session-log",
                "--prompt-file",
            ])
            .arg(path);
            model(&mut cmd, settings);
        }
        RunnerKind::Agy => {
            cmd.env("HOME", &home)
                .env("XDG_CONFIG_HOME", home.join(".config"))
                .env("XDG_DATA_HOME", home.join(".local/share"))
                .env("XDG_CACHE_HOME", home.join(".cache"))
                .env("XDG_STATE_HOME", home.join(".local/state"));
            agy_config(context, &home, &private)?;
            let text = std::str::from_utf8(prompt).map_err(|_| Failure::Invalid)?;
            let restriction = json!({"permissions":{"deny":["read_file(*)","write_file(*)","read_url(*)","execute_url(*)","command(*)","unsandboxed(*)","mcp(*)"]},"statusLine":{"enabled":false},"title":{"enabled":false}}).to_string();
            cmd.args([
                "--print",
                text,
                "--output-format",
                "json",
                "--disable-slash-commands",
                "--mode",
                "plan",
                "--settings",
                &restriction,
            ]);
            model(&mut cmd, settings);
        }
        RunnerKind::Copilot => {
            let source = var_path("COPILOT_HOME").unwrap_or_else(|| home.join(".copilot"));
            let dest = private.join(".copilot");
            dir(&dest)?;
            filtered(
                context,
                &source.join("config.json"),
                &dest.join("config.json"),
                &[
                    "copilot_tokens",
                    "logged_in_users",
                    "last_logged_in_user",
                    "model",
                    "reasoning_effort",
                ],
                false,
            )?;
            cmd.env("COPILOT_HOME", dest);
            let text = std::str::from_utf8(prompt).map_err(|_| Failure::Invalid)?;
            cmd.args([
                "--prompt",
                text,
                "--output-format",
                "json",
                "--no-custom-instructions",
                "--disable-builtin-mcps",
                "--deny-tool",
                "*",
                "--available-tools",
                "--no-ask-user",
                "--no-auto-update",
            ]);
            model(&mut cmd, settings);
        }
        RunnerKind::Grok => {
            grok_config(context, &home, &private, &mut cmd)?;
            let path = work.join("prompt");
            write(&path, prompt)?;
            cmd.args(["--prompt-file"]).arg(path).args([
                "--output-format",
                "json",
                "--tools",
                "read_file",
                "--disallowed-tools",
                "read_file,Agent,search_tool,use_tool",
                "--deny",
                "MCPTool",
                "--no-subagents",
                "--disable-web-search",
                "--permission-mode",
                "dontAsk",
                "--max-turns",
                "1",
            ]);
            model(&mut cmd, settings);
        }
        _ => return Err(Failure::ModelUnavailable),
    }
    context.ensure_live().map_err(Failure::context)?;
    Ok(cmd)
}

pub(in crate::runtime::agent_summary) fn catalog_command(
    context: &Context,
    kind: RunnerKind,
    work: &Path,
) -> Result<Command, Failure> {
    let home = source_home()?;
    let private = work.join("home");
    dir(&private)?;
    let config = private.join(".config");
    let data = private.join(".local/share");
    let cache = private.join(".cache");
    let state = private.join(".local/state");
    for path in [&config, &data, &cache, &state] {
        dir(path)?;
    }
    let mut cmd = if kind == RunnerKind::Agy {
        agy_command(&home, &private, work)?
    } else {
        Command::new(if kind == RunnerKind::Cursor {
            "cursor-agent"
        } else {
            kind.as_str()
        })
    };
    cmd.env_clear()
        .env("PATH", safe_path())
        .env("HOME", &private)
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_DATA_HOME", &data)
        .env("XDG_CACHE_HOME", &cache)
        .env("XDG_STATE_HOME", &state)
        .current_dir(work);
    match kind {
        RunnerKind::Muse => {
            muse_config(context, &home, &config)?;
            cmd.env("MUSE_NO_AUTO_UPDATE", "1").env("MUSE_LOGIN", "0");
        }
        RunnerKind::Grok => grok_config(context, &home, &private, &mut cmd)?,
        RunnerKind::Agy => {
            agy_config(context, &home, &private)?;
            cmd.env("HOME", &home)
                .env("XDG_CONFIG_HOME", home.join(".config"))
                .env("XDG_DATA_HOME", home.join(".local/share"))
                .env("XDG_CACHE_HOME", home.join(".cache"))
                .env("XDG_STATE_HOME", home.join(".local/state"));
        }
        RunnerKind::Cursor => {}
        _ => return Err(Failure::ModelUnavailable),
    }
    Ok(cmd)
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(v) => *v,
        Value::Number(v) => v.as_f64().is_some_and(|n| n != 0.0),
        Value::String(v) => !v.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

pub(super) fn output(engine: RunnerKind, bytes: &[u8]) -> Result<Output, Failure> {
    let mut text = None;
    match engine {
        RunnerKind::Muse | RunnerKind::Copilot => {
            for line in bytes.split(|b| *b == b'\n').filter(|line| !line.is_empty()) {
                let row: Value = serde_json::from_slice(line).map_err(|_| Failure::Failed)?;
                let candidate = if engine == RunnerKind::Muse {
                    if row["schema_version"] == 1
                        && row["payload_type"] == "run.terminal.completed"
                        && row["payload"]["terminal"] == "completed"
                    {
                        row["payload"]["text"].as_str()
                    } else {
                        None
                    }
                } else if row["type"] == "assistant.message" {
                    row["data"]["content"].as_str()
                } else {
                    None
                };
                if let Some(candidate) = candidate {
                    text = Some(candidate.to_owned());
                }
            }
        }
        RunnerKind::Agy => {
            let row: Value = serde_json::from_slice(bytes).map_err(|_| Failure::Failed)?;
            if row["status"] == "SUCCESS" {
                text = row["response"].as_str().map(str::to_owned);
            }
        }
        RunnerKind::Grok => {
            let row: Value = serde_json::from_slice(bytes).map_err(|_| Failure::Failed)?;
            if row["stopReason"] == "end_turn"
                && !truthy(&row["error"])
                && row["is_error"].as_bool() != Some(true)
            {
                text = row["text"].as_str().map(str::to_owned);
            }
        }
        _ => return Err(Failure::ModelUnavailable),
    }
    let text = text
        .filter(|text| !text.trim().is_empty() && text.len() <= super::TEXT_LIMIT)
        .ok_or(Failure::Failed)?;
    Ok(Output {
        text,
        session_id: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    #[tokio::test]
    async fn credential_projection_filters_settings_and_preserves_opaque_auth() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::time::Duration;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        let original = br#"{"model":"fixture","copilot_tokens":{"host":"fixture-token"},"hooks":{"run":"forbidden"},"mcp":{"server":"forbidden"}}"#;
        for (name, bytes) in [
            ("settings", &original[..]),
            ("auth", &b"opaque-fixture-token"[..]),
            ("invalid", &b"[]"[..]),
        ] {
            std::fs::write(root.join(name), bytes).unwrap();
            std::fs::set_permissions(root.join(name), std::fs::Permissions::from_mode(0o600))
                .unwrap();
        }
        std::fs::write(root.join("large"), vec![b'x'; LIMIT + 1]).unwrap();
        std::fs::set_permissions(root.join("large"), std::fs::Permissions::from_mode(0o600))
            .unwrap();
        let owned = root.clone();
        let pool = OperationPool::new();
        let operation = pool
            .start(Duration::from_secs(5), move |context| {
                filtered(
                    context,
                    &owned.join("settings"),
                    &owned.join("projected"),
                    &["model", "copilot_tokens"],
                    false,
                )
                .unwrap();
                copy(context, &owned.join("auth"), &owned.join("auth-copy")).unwrap();
                assert!(
                    filtered(
                        context,
                        &owned.join("invalid"),
                        &owned.join("invalid-out"),
                        &["model"],
                        false
                    )
                    .is_err()
                );
                assert!(copy(context, &owned.join("large"), &owned.join("large-out")).is_err());
                Ok(())
            })
            .unwrap();
        assert!(matches!(operation.wait().await, Outcome::Finished(Ok(()))));
        let projected: Value =
            serde_json::from_slice(&std::fs::read(root.join("projected")).unwrap()).unwrap();
        assert_eq!(
            projected,
            json!({"model":"fixture","copilot_tokens":{"host":"fixture-token"}})
        );
        assert_eq!(
            std::fs::read(root.join("settings")).unwrap().as_slice(),
            &original[..]
        );
        assert_eq!(
            std::fs::read(root.join("auth-copy")).unwrap().as_slice(),
            b"opaque-fixture-token"
        );
    }

    #[tokio::test]
    async fn fixed_cli_commands_receive_only_private_homes_and_selected_arguments() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::time::Duration;
        const CHILD: &str = "SODA_TEST_ONESHOT_PRIVATE_FIXTURE";
        if std::env::var_os(CHILD).is_none() {
            let root = tempfile::tempdir().unwrap();
            let home = root.path().join("source-home");
            let bin = root.path().join("bin");
            let bad_bin = root.path().join("nonexec-bin");
            std::fs::create_dir_all(&home).unwrap();
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::create_dir_all(&bad_bin).unwrap();
            std::fs::write(bad_bin.join("agy"), b"not executable").unwrap();
            std::fs::set_permissions(bad_bin.join("agy"), std::fs::Permissions::from_mode(0o600))
                .unwrap();
            std::fs::write(bin.join("agy"), b"fixture").unwrap();
            std::fs::set_permissions(bin.join("agy"), std::fs::Permissions::from_mode(0o700))
                .unwrap();
            let name = concat!(
                module_path!(),
                "::fixed_cli_commands_receive_only_private_homes_and_selected_arguments"
            );
            let (_, name) = name.split_once("::").unwrap();
            let status = tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", name, "--test-threads=1"])
                .env(CHILD, root.path())
                .env("HOME", &home)
                .env("PATH", std::env::join_paths([&bad_bin, &bin]).unwrap())
                .env_remove("XDG_CONFIG_HOME")
                .env_remove("COPILOT_HOME")
                .env_remove("GROK_HOME")
                .env_remove("GROK_AUTH_PATH")
                .env_remove("GROK_API_KEY")
                .env_remove("GROK_AUTH_TOKEN")
                .env_remove("GROK_DEPLOYMENT_KEY")
                .status()
                .await
                .unwrap();
            assert!(status.success());
            return;
        }
        let root = PathBuf::from(std::env::var_os(CHILD).unwrap());
        for (kind, required) in [
            (RunnerKind::Muse, "--disable-shell"),
            (RunnerKind::Agy, "--disable-slash-commands"),
            (RunnerKind::Copilot, "--disable-builtin-mcps"),
            (RunnerKind::Grok, "--no-subagents"),
        ] {
            let work = tempfile::tempdir_in(&root).unwrap();
            let path = work.path().to_owned();
            let pool = OperationPool::new();
            let operation = pool
                .start(Duration::from_secs(5), move |context| {
                    let settings = Settings {
                        engine: kind,
                        model: "fixture".into(),
                        effort: "high".into(),
                    };
                    Ok(command(context, &settings, b"private prompt", &path))
                })
                .unwrap();
            let cmd = match operation.wait().await {
                Outcome::Finished(Ok(Ok(cmd))) => cmd,
                _ => panic!("command setup failed"),
            };
            let args = cmd
                .get_args()
                .map(|v| v.to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            assert!(args.iter().any(|arg| arg == required));
            if kind == RunnerKind::Agy {
                let expected = root.join("bin/agy");
                assert!(args.iter().any(|arg| arg == expected.to_str().unwrap()));
            }
            assert!(
                args.windows(2)
                    .any(|pair| pair[0] == "--model" && pair[1] == "fixture")
            );
            assert!(
                cmd.get_envs()
                    .any(|(key, value)| key == "HOME" && value.is_some())
            );
            assert!(
                !cmd.get_envs()
                    .any(|(key, _)| key.to_string_lossy().starts_with("SODA_"))
            );
        }
    }

    #[test]
    fn model_and_effort_use_the_runner_specific_fixed_flags() {
        for (engine, effort_flag) in [
            (RunnerKind::Muse, "--reasoning-effort"),
            (RunnerKind::Agy, "--effort"),
            (RunnerKind::Copilot, "--reasoning-effort"),
            (RunnerKind::Grok, "--reasoning-effort"),
        ] {
            let mut cmd = Command::new("fixture");
            let settings = Settings {
                engine,
                model: "model-fixture".into(),
                effort: "high".into(),
            };
            model(&mut cmd, &settings);
            let args = cmd
                .get_args()
                .map(|v| v.to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            assert_eq!(args, ["--model", "model-fixture", effort_flag, "high"]);
        }
    }
    #[test]
    fn output_requires_the_confirmed_terminal_shape() {
        let muse = br#"{"schema_version":1,"payload_type":"run.terminal.completed","payload":{"terminal":"completed","text":"muse"}}
"#;
        assert_eq!(output(RunnerKind::Muse, muse).unwrap().text, "muse");
        assert!(output(RunnerKind::Muse, br#"{"schema_version":1,"payload_type":"run.terminal.completed","payload":{"terminal":"failed","text":"no"}}"#).is_err());
        assert_eq!(
            output(RunnerKind::Agy, br#"{"status":"SUCCESS","response":"agy"}"#)
                .unwrap()
                .text,
            "agy"
        );
        assert!(output(RunnerKind::Agy, br#"{"status":"ERROR","response":"no"}"#).is_err());
        assert_eq!(
            output(
                RunnerKind::Copilot,
                br#"{"type":"assistant.message","data":{"content":"copilot"}}"#
            )
            .unwrap()
            .text,
            "copilot"
        );
        assert_eq!(
            output(
                RunnerKind::Grok,
                br#"{"stopReason":"end_turn","text":"grok"}"#
            )
            .unwrap()
            .text,
            "grok"
        );
        assert!(
            output(
                RunnerKind::Grok,
                br#"{"stopReason":"end_turn","is_error":true,"text":"no"}"#
            )
            .is_err()
        );
    }
}
