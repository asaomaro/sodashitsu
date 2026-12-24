//! Fixed Cursor summary adapter. Paths and credentials never come from a client.
use super::{Failure, Output, Settings, process, process_failure};
use serde::Deserialize;
use sodashitsu_persist::operation::Context;
use sodashitsu_protocol::agent_report::SessionId;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Child, Command},
    time::Instant,
};

const INPUT_LIMIT: usize = 512 * 1024;
const PROMPT_LIMIT: usize = 384 * 1024;
const TEXT_LIMIT: usize = 128 * 1024;

#[derive(Deserialize)]
#[serde(untagged)]
enum Response {
    Success(Success),
    Failure(ErrorReply),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Success {
    ok: bool,
    text: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ErrorReply {
    ok: bool,
    reason: Reason,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Reason {
    Unavailable,
    Failed,
    Cancelled,
    Limit,
    Tool,
}

fn fixed_worker(executable: &Path) -> Result<PathBuf, Failure> {
    let executable = std::fs::canonicalize(executable).map_err(|_| Failure::ModelUnavailable)?;
    let bin = executable.parent().ok_or(Failure::ModelUnavailable)?;
    if bin.file_name().is_none_or(|v| v != "bin") {
        return Err(Failure::ModelUnavailable);
    }
    let root = bin.parent().ok_or(Failure::ModelUnavailable)?;
    let mut dir = root.to_path_buf();
    for component in ["libexec", "sodashitsu", "cursor-summary"] {
        dir.push(component);
        let meta = std::fs::symlink_metadata(&dir).map_err(|_| Failure::ModelUnavailable)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if !meta.is_dir()
                || meta.mode() & 0o022 != 0
                || ![0, rustix::process::getuid().as_raw()].contains(&meta.uid())
            {
                return Err(Failure::ModelUnavailable);
            }
        }
        #[cfg(not(unix))]
        if !meta.is_dir() {
            return Err(Failure::ModelUnavailable);
        }
    }
    for file in ["worker.mjs", "runtime.mjs", "package.json"] {
        let path = dir.join(file);
        let meta = std::fs::symlink_metadata(&path).map_err(|_| Failure::ModelUnavailable)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if !meta.is_file()
                || meta.mode() & 0o022 != 0
                || ![0, rustix::process::getuid().as_raw()].contains(&meta.uid())
                || std::fs::canonicalize(&path).map_err(|_| Failure::ModelUnavailable)? != path
            {
                return Err(Failure::ModelUnavailable);
            }
        }
        #[cfg(not(unix))]
        if !meta.is_file() {
            return Err(Failure::ModelUnavailable);
        }
    }
    Ok(dir.join("worker.mjs"))
}

pub(super) fn run(
    context: &Context,
    settings: &Settings,
    prompt: &[u8],
    tempdir: &Path,
    spawn: impl FnOnce(Command, Option<&SessionId>) -> Result<(Child, Instant), Failure>,
) -> Result<Output, Failure> {
    let executable = std::env::current_exe().map_err(|_| Failure::ModelUnavailable)?;
    run_with_worker(
        context,
        settings,
        prompt,
        tempdir,
        fixed_worker(&executable)?,
        spawn,
    )
}

fn run_with_worker(
    context: &Context,
    settings: &Settings,
    prompt: &[u8],
    tempdir: &Path,
    worker: PathBuf,
    spawn: impl FnOnce(Command, Option<&SessionId>) -> Result<(Child, Instant), Failure>,
) -> Result<Output, Failure> {
    context.ensure_live().map_err(Failure::context)?;
    if settings.model.trim().is_empty() || settings.model.len() > 200 || prompt.len() > PROMPT_LIMIT
    {
        return Err(Failure::Invalid);
    }
    let prompt = std::str::from_utf8(prompt).map_err(|_| Failure::Invalid)?;
    let absolute_path = std::env::var_os("PATH")
        .map(|v| {
            std::env::split_paths(&v)
                .filter(|p| p.is_absolute())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let path = std::env::join_paths(absolute_path).map_err(|_| Failure::Config)?;
    let mut environment = sodashitsu_extension_host::launch::Environment::new();
    environment.insert(OsString::from("PATH"), path.clone());
    let node = sodashitsu_extension_host::launch::resolve_node(
        None,
        &environment,
        sodashitsu_extension_host::launch::Scope::Project,
        tempdir,
    )
    .map_err(|_| Failure::ModelUnavailable)?;
    let home = tempdir.join("home");
    let cwd = tempdir.join("work");
    let store = tempdir.join("store");
    for path in [&home, &cwd, &store] {
        std::fs::create_dir(path).map_err(|_| Failure::Config)?;
    }
    let auth = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(".cursor/sdk/auth.json"));
    let key = std::env::var("CURSOR_API_KEY")
        .ok()
        .filter(|v| !v.is_empty());
    let mut body =
        serde_json::json!({"model":settings.model,"prompt":prompt,"cwd":cwd,"store":store});
    if let Some(key) = key {
        body["apiKey"] = key.into();
    } else if let Some(auth) = auth {
        body["sdkAuthPath"] = auth.to_str().ok_or(Failure::ModelUnavailable)?.into();
    }
    let input = serde_json::to_vec(&body).map_err(|_| Failure::Invalid)?;
    if input.len() > INPUT_LIMIT {
        return Err(Failure::Invalid);
    }
    let mut command = Command::new(node);
    command
        .arg(worker)
        .current_dir(&cwd)
        .env_clear()
        .env("PATH", path)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("TMPDIR", tempdir)
        .env("LANG", "C.UTF-8");
    let input = process::sealed_input(&input).map_err(process_failure)?;
    let captured = process::capture(context, command, input, |cmd| {
        spawn(cmd, None).map_err(process::Failure::Start)
    })
    .map_err(process_failure)?;
    if !captured.status.success() {
        return Err(Failure::Failed);
    }
    let reply: Response = serde_json::from_slice(&captured.stdout).map_err(|_| Failure::Failed)?;
    let text = match reply {
        Response::Success(v) if v.ok && !v.text.trim().is_empty() && v.text.len() <= TEXT_LIMIT => {
            v.text
        }
        Response::Failure(v) if !v.ok => {
            return Err(match v.reason {
                Reason::Unavailable => Failure::ModelUnavailable,
                Reason::Cancelled => Failure::Cancelled,
                Reason::Limit => Failure::OutputLimit,
                Reason::Failed | Reason::Tool => Failure::Failed,
            });
        }
        _ => return Err(Failure::Failed),
    };
    process::ensure_running(context, captured.deadline).map_err(process_failure)?;
    Ok(Output {
        text,
        session_id: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_persist::operation::{OperationPool, Outcome};
    use sodashitsu_protocol::agent_summary::RunnerKind;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
        time::Duration,
    };

    #[test]
    fn fixed_release_worker_rejects_symlinks_and_writable_files() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        let dir = root.path().join("libexec/sodashitsu/cursor-summary");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&dir).unwrap();
        let executable = bin.join("soda");
        fs::write(&executable, b"fixture").unwrap();
        for name in ["worker.mjs", "runtime.mjs", "package.json"] {
            fs::write(dir.join(name), b"fixture").unwrap();
        }
        assert_eq!(fixed_worker(&executable).unwrap(), dir.join("worker.mjs"));
        fs::set_permissions(dir.join("runtime.mjs"), fs::Permissions::from_mode(0o666)).unwrap();
        assert!(matches!(
            fixed_worker(&executable),
            Err(Failure::ModelUnavailable)
        ));
        fs::set_permissions(dir.join("runtime.mjs"), fs::Permissions::from_mode(0o600)).unwrap();
        fs::remove_file(dir.join("worker.mjs")).unwrap();
        symlink(dir.join("runtime.mjs"), dir.join("worker.mjs")).unwrap();
        assert!(matches!(
            fixed_worker(&executable),
            Err(Failure::ModelUnavailable)
        ));
    }

    #[tokio::test]
    async fn private_worker_success_and_unavailable_use_owned_capture() {
        let fixture = tempfile::tempdir().unwrap();
        let settings = Settings {
            engine: RunnerKind::Cursor,
            model: "fixture-model".into(),
            effort: String::new(),
        };
        let pool = OperationPool::new();
        for unavailable in [false, true] {
            let dir = fixture.path().join(if unavailable {
                "unavailable"
            } else {
                "success"
            });
            fs::create_dir(&dir).unwrap();
            let worker = dir.join("worker.mjs");
            fs::write(&worker,format!(r#"import fs from 'node:fs'; import path from 'node:path';
const i=JSON.parse(fs.readFileSync(0,'utf8'));
if(i.model!=='fixture-model'||i.prompt!=='private prompt'||i.cwd!==process.cwd()||i.cwd!==path.join(path.dirname(process.env.HOME),'work')||i.store!==path.join(path.dirname(process.env.HOME),'store')||process.env.NODE_OPTIONS||process.env.NODE_PATH||Object.keys(process.env).some(k=>k.startsWith('SODA_')||k.startsWith('SODACTL_'))) process.exit(9);
process.stdout.write(JSON.stringify({})+'\n');"#,if unavailable {r#"{ok:false,reason:'unavailable'}"#}else{r#"{ok:true,text:'fixture answer'}"#})).unwrap();
            let settings = settings.clone();
            let operation = pool
                .start(Duration::from_secs(10), move |ctx| {
                    Ok(run_with_worker(
                        ctx,
                        &settings,
                        b"private prompt",
                        &dir,
                        worker,
                        |mut command, id| {
                            assert!(id.is_none());
                            let started = Instant::now();
                            command
                                .spawn()
                                .map(|child| (child, started))
                                .map_err(|_| Failure::Spawn)
                        },
                    ))
                })
                .unwrap();
            match operation.wait().await {
                Outcome::Finished(Ok(Ok(output))) if !unavailable => {
                    assert_eq!(output.text, "fixture answer");
                    assert!(output.session_id.is_none());
                }
                Outcome::Finished(Ok(Err(Failure::ModelUnavailable))) if unavailable => {}
                _ => panic!("unexpected owned capture result"),
            }
        }
    }
}
