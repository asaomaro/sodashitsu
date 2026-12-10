use super::*;
use crate::runtime::agent_summary::fixture_process_alive as still_live;
use serde_json::Value;
use sodashitsu_persist::operation::{Operation, OperationPool, Outcome};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
};

const WAIT: Duration = Duration::from_secs(6);
const FIXTURE_TEXT: &str = "現在の会話と追加の決定";

struct Fixture {
    root: tempfile::TempDir,
    exec: Arc<Executor>,
    source: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let programs = ["claude", "codex"].map(|name| {
            let path = root.path().join(name);
            fs::write(&path, include_str!("fixture.py")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            path
        });
        let source = root.path().join("original-codex");
        fs::create_dir(&source).unwrap();
        let exec = Executor::new(root.path(), root.path().to_path_buf());
        exec.fixture_programs(programs, source.clone());
        let fixture = Self {
            root,
            exec: Arc::new(exec),
            source,
        };
        fixture.mode("normal");
        fixture
    }

    fn mode(&self, mode: &str) {
        fs::write(self.root.path().join("mode"), mode).unwrap();
    }

    fn invocations(&self) -> Vec<Value> {
        fs::read_to_string(self.root.path().join("invocations"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn start(
        &self,
        pool: &OperationPool,
        engine: Engine,
        resume: Option<SessionId>,
        timeout: Duration,
    ) -> Operation<Result<Output, Failure>> {
        let exec = self.exec.clone();
        let settings = Settings {
            engine: engine.into(),
            model: if engine == Engine::Codex {
                "GPT-5.Fixture"
            } else {
                "fixture-model"
            }
            .to_owned(),
            effort: "medium".to_owned(),
        };
        pool.start(timeout, move |context| {
            Ok(exec.run(
                context,
                &settings,
                resume.as_ref(),
                FIXTURE_TEXT.as_bytes(),
                |mut command, _| {
                    let started = Instant::now();
                    command
                        .spawn()
                        .map(|child| (child, started))
                        .map_err(|_| Failure::Spawn)
                },
            ))
        })
        .unwrap()
    }

    async fn run(&self, engine: Engine, resume: Option<SessionId>) -> Result<Output, Failure> {
        self.exec.prepare(engine).await?;
        let pool = OperationPool::new();
        match self.start(&pool, engine, resume, WAIT).wait().await {
            Outcome::Finished(Ok(result)) => result,
            other => panic!("unexpected summary outcome: {other:?}"),
        }
    }
}

fn option(row: &Value, name: &str) -> String {
    let args = row["args"].as_array().unwrap();
    args[args.iter().position(|value| value == name).unwrap() + 1]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn summary_runner_executes_actual_cli_shapes_in_isolated_directories() {
    let fixture = Fixture::new();
    for engine in [Engine::Claude, Engine::Codex] {
        let result = fixture.run(engine, None).await.unwrap();
        assert_eq!(result.text, "要約結果");
        let row = fixture.invocations().pop().unwrap();
        assert_eq!(row["prompt"], FIXTURE_TEXT);
        let work = Path::new(row["cwd"].as_str().unwrap());
        assert_eq!(work.parent(), Some(fixture.root.path()));
        assert!(!work.exists());
        let argv = row["args"].as_array().unwrap();
        match engine {
            Engine::Claude => {
                assert_eq!(
                    option(&row, "--session-id"),
                    result.session_id.as_ref().unwrap().as_str()
                );
                assert_eq!(option(&row, "--model"), "fixture-model");
                assert_eq!(option(&row, "--effort"), "medium");
                assert_eq!(option(&row, "--tools"), "");
                assert_eq!(option(&row, "--disallowedTools"), "mcp__*");
                assert!(argv.iter().any(|value| value == "--strict-mcp-config"));
                assert_eq!(option(&row, "--mcp-config"), r#"{"mcpServers":{}}"#);
                assert_eq!(option(&row, "--settings"), r#"{"disableAllHooks":true}"#);
            }
            Engine::Codex => {
                assert_eq!(option(&row, "--model"), "gpt-5.fixture");
                assert_eq!(option(&row, "-c"), r#"model_reasoning_effort="medium""#);
                assert_eq!(option(&row, "-a"), "never");
                assert_eq!(option(&row, "-s"), "read-only");
                assert_eq!(
                    Path::new(&option(&row, "--output-last-message")).parent(),
                    Some(work)
                );
                assert_eq!(argv.last().unwrap(), "-");
            }
        }
        let resumed = fixture
            .run(engine, result.session_id.clone())
            .await
            .unwrap();
        assert!(resumed.session_id == result.session_id);
        let row = fixture.invocations().pop().unwrap();
        let flag = if engine == Engine::Claude {
            "--resume"
        } else {
            "resume"
        };
        assert_eq!(
            option(&row, flag),
            result.session_id.as_ref().unwrap().as_str()
        );
    }
    assert_eq!(fixture.invocations().len(), 4);
}

#[tokio::test]
async fn summary_runner_uses_only_the_bounded_codex_settings_and_current_auth() {
    let fixture = Fixture::new();
    fs::write(fixture.source.join("auth.json"), b"fixture-auth").unwrap();
    fs::write(
        fixture.source.join("config.toml"),
        r#"
model = "custom"
model_provider = "example"
web_search = "live"
approval_policy = "on-request"
sandbox_mode = "danger-full-access"
[model_providers.example]
base_url = "https://example.invalid/"
[mcp_servers.fixture]
command = "/private/never"
[hooks]
anything = "never"
[plugins]
anything = true
"#,
    )
    .unwrap();
    fixture.run(Engine::Codex, None).await.unwrap();
    let home = &fixture.exec.codex_home;
    assert_eq!(fs::read(home.join("auth.json")).unwrap(), b"fixture-auth");
    assert_eq!(fs::metadata(home).unwrap().mode() & 0o777, 0o700);
    assert_eq!(
        fs::metadata(home.join("auth.json")).unwrap().mode() & 0o777,
        0o600
    );
    let config: toml::Table = fs::read_to_string(home.join("config.toml"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(config.len(), 6);
    assert_eq!(config["model"].as_str(), Some("custom"));
    assert_eq!(config["model_provider"].as_str(), Some("example"));
    assert_eq!(
        config["model_providers"]["example"]["base_url"].as_str(),
        Some("https://example.invalid/")
    );
    assert_eq!(config["web_search"].as_str(), Some("disabled"));
    assert_eq!(config["approval_policy"].as_str(), Some("never"));
    assert_eq!(config["sandbox_mode"].as_str(), Some("read-only"));
    fs::write(fixture.source.join("auth.json"), vec![b'x'; 256 * 1024 + 1]).unwrap();
    assert!(matches!(
        fixture.run(Engine::Codex, None).await,
        Err(Failure::Config)
    ));
    assert_eq!(fixture.invocations().len(), 1);
    fs::remove_file(fixture.source.join("auth.json")).unwrap();
    fixture.run(Engine::Codex, None).await.unwrap();
    assert!(!home.join("auth.json").exists());
    assert_eq!(fixture.invocations().len(), 2);
}

#[tokio::test]
async fn summary_runner_distinguishes_valid_output_limit_and_fixed_failures() {
    let fixture = Fixture::new();
    fixture.mode("exact-output");
    assert_eq!(
        fixture.run(Engine::Claude, None).await.unwrap().text,
        "要約結果"
    );
    for (engine, mode, error) in [
        (Engine::Claude, "excess-output", Failure::OutputLimit),
        (Engine::Claude, "wrong-session", Failure::Failed),
        (Engine::Claude, "denied", Failure::Failed),
        (Engine::Codex, "unsupported", Failure::ModelUnavailable),
        (Engine::Codex, "output-symlink", Failure::Failed),
        (Engine::Codex, "failed-terminal", Failure::Failed),
        (Engine::Codex, "broken-terminal", Failure::Failed),
        (Engine::Codex, "no-terminal", Failure::Failed),
    ] {
        fixture.mode(mode);
        assert!(
            matches!(fixture.run(engine, None).await, Err(found) if found == error),
            "{mode}"
        );
    }
    assert_eq!(fixture.invocations().len(), 9);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn summary_runner_reaps_real_process_groups_on_cancel_and_deadline() {
    for (engine, cancel) in [
        (Engine::Claude, true),
        (Engine::Claude, false),
        (Engine::Codex, true),
        (Engine::Codex, false),
    ] {
        let fixture = Fixture::new();
        fixture.mode("hang");
        fixture.exec.prepare(engine).await.unwrap();
        let pool = OperationPool::new();
        let operation = fixture.start(&pool, engine, None, Duration::from_secs(2));
        let cancellation = operation.cancellation();
        let pids: Vec<u32> = tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                if let Ok(bytes) = fs::read(fixture.root.path().join("processes")) {
                    break serde_json::from_slice(&bytes).unwrap();
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(pids.len(), 2);
        assert!(pids.iter().copied().all(still_live));
        if cancel {
            cancellation.cancel();
        }
        match operation.wait().await {
            Outcome::Cancelled(_) => assert!(cancel),
            Outcome::TimedOut(_) => assert!(!cancel),
            Outcome::Finished(Ok(Err(error))) => {
                assert_eq!(
                    error,
                    if cancel {
                        Failure::Cancelled
                    } else {
                        Failure::TimedOut
                    }
                );
            }
            other => panic!("unexpected completed summary: {other:?}"),
        }
        tokio::time::timeout(WAIT, cancellation.settled())
            .await
            .unwrap();
        assert!(!pids.iter().copied().any(still_live));
        assert_eq!(pool.in_flight(), 0);
    }
    assert_eq!(TIMEOUT, Duration::from_secs(120));
}

#[tokio::test]
async fn summary_runner_strips_inherited_pane_environment_from_both_real_children() {
    const CHILD: &str = "SODA_NATIVE_SUMMARY_ENV_CASE";
    if std::env::var_os(CHILD).is_none() {
        let test = format!(
            "{}::summary_runner_strips_inherited_pane_environment_from_both_real_children",
            module_path!().split_once("::").unwrap().1,
        );
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &test])
            .env(CHILD, "yes")
            .env("SODA_PANE_SOCKET", "private-socket")
            .env("SODACTL_SESSION", "private-session")
            .env("CLAUDECODE", "1")
            .env("CLAUDE_CODE_SESSION_ID", "old-claude")
            .env("CODEX_THREAD_ID", "old-codex")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let fixture = Fixture::new();
    for engine in [Engine::Claude, Engine::Codex] {
        fixture.run(engine, None).await.unwrap();
    }
    assert!(
        fixture
            .invocations()
            .iter()
            .all(|row| row["markers"] == serde_json::json!([]))
    );
}

#[tokio::test]
async fn summary_runner_keeps_only_the_end_of_real_standard_error() {
    let fixture = Fixture::new();
    fixture.mode("denied");
    let program = fixture.root.path().join("claude");
    let pool = OperationPool::new();
    let operation = pool
        .start(WAIT, move |context| {
            Ok(process::capture(
                context,
                Command::new(program),
                process::sealed_input(b"").unwrap(),
                |mut command| {
                    let started = Instant::now();
                    command
                        .spawn()
                        .map(|child| (child, started))
                        .map_err(|_| process::Failure::Start(Failure::Spawn))
                },
            ))
        })
        .unwrap();
    let Outcome::Finished(Ok(Ok(captured))) = operation.wait().await else {
        panic!("missing diagnostic")
    };
    assert_eq!(captured.status.code(), Some(3));
    assert_eq!(captured.diagnostic.len(), 16 * 1024);
    assert!(captured.diagnostic.ends_with(b"SUMMARY-SECRET-FIXTURE"));
    assert!(captured.stdout.is_empty());
}

#[test]
fn summary_runner_keeps_typescript_model_names_and_effort_limits() {
    let mut settings = Settings {
        engine: Engine::Codex.into(),
        model: "gpt-5.".to_owned() + &"a".repeat(194),
        effort: "ultra".to_owned(),
    };
    assert!(normalized(&settings).is_ok());
    settings.model.push('x');
    assert!(matches!(normalized(&settings), Err(Failure::Invalid)));
    settings.model = "--unsafe".to_owned();
    assert!(matches!(normalized(&settings), Err(Failure::Invalid)));
    settings.model = "provider/model@beta+1".to_owned();
    assert!(normalized(&settings).is_ok());
    settings.engine = Engine::Claude.into();
    assert!(matches!(normalized(&settings), Err(Failure::Invalid)));
    assert!(matches!(
        process::sealed_input(&vec![0; 2 * 1024 * 1024 + 1]),
        Err(process::Failure::InputLimit)
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn summary_runner_keeps_the_worker_while_a_real_group_member_is_exiting() {
    use nix::{
        sys::{
            ptrace,
            signal::Signal,
            wait::{WaitPidFlag, WaitStatus, waitpid},
        },
        unistd::Pid,
    };
    use tokio::sync::oneshot;

    let fixture = Fixture::new();
    fixture.mode("hang");
    let pool = OperationPool::new();
    let operation = fixture.start(&pool, Engine::Claude, None, WAIT);
    let cancellation = operation.cancellation();
    let pids: Vec<i32> = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Ok(bytes) = fs::read(fixture.root.path().join("processes")) {
                break serde_json::from_slice(&bytes).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let descendant = Pid::from_raw(pids[1]);
    let (attached, ready) = oneshot::channel();
    let (suspended, in_exit) = oneshot::channel();
    let (release, resume) = std::sync::mpsc::channel();
    let tracer = std::thread::spawn(move || {
        let setup = ptrace::seize(descendant, ptrace::Options::PTRACE_O_TRACEEXIT);
        let _ = attached.send(setup);
        setup.unwrap();
        let event = waitpid(descendant, Some(WaitPidFlag::__WALL)).unwrap();
        let _ = suspended.send(event);
        let _ = resume.recv_timeout(WAIT);
        ptrace::cont(descendant, None).unwrap();
        waitpid(descendant, Some(WaitPidFlag::__WALL)).unwrap()
    });
    tokio::time::timeout(WAIT, ready)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    cancellation.cancel();
    let event = tokio::time::timeout(WAIT, in_exit).await.unwrap().unwrap();
    assert_eq!(
        event,
        WaitStatus::PtraceEvent(descendant, Signal::SIGTRAP, nix::libc::PTRACE_EVENT_EXIT)
    );
    assert!(still_live(pids[1] as u32));
    let released_early = tokio::time::timeout(Duration::from_millis(150), cancellation.settled())
        .await
        .is_ok();
    let remaining = pool.in_flight();
    release.send(()).unwrap();
    let exit = tokio::task::spawn_blocking(move || tracer.join().unwrap())
        .await
        .unwrap();
    assert_eq!(
        exit,
        WaitStatus::Signaled(descendant, Signal::SIGKILL, false)
    );
    assert!(
        !released_early,
        "worker settled while a real group member was exiting"
    );
    assert_eq!(remaining, 1);
    let _ = operation.wait().await;
    tokio::time::timeout(WAIT, cancellation.settled())
        .await
        .unwrap();
    assert!(!still_live(pids[1] as u32));
    assert_eq!(pool.in_flight(), 0);
}

#[test]
fn summary_runner_keeps_retrying_until_group_exit_is_confirmed() {
    let mut attempts = 0;
    process::wait_until_gone(|| {
        attempts += 1;
        match attempts {
            1 => Err(std::io::Error::from(std::io::ErrorKind::Interrupted)),
            2 => Ok(true),
            _ => Ok(false),
        }
    });
    assert_eq!(attempts, 3);
}

#[tokio::test]
async fn oneshot_runners_reject_dedicated_ids_before_preparing_or_spawning() {
    let fixture = Fixture::new();
    for engine in [
        RunnerKind::Muse,
        RunnerKind::Agy,
        RunnerKind::Copilot,
        RunnerKind::Grok,
        RunnerKind::Cursor,
    ] {
        for resume in [Some(SessionId::parse("dedicated-123").unwrap())] {
            let exec = fixture.exec.clone();
            let pool = OperationPool::new();
            let settings = Settings {
                engine,
                model: "fixture".into(),
                effort: String::new(),
            };
            let has_resume = resume.is_some();
            let operation = pool
                .start(WAIT, move |context| {
                    Ok(
                        exec.run(context, &settings, resume.as_ref(), b"prompt", |_, _| {
                            panic!("must not spawn")
                        }),
                    )
                })
                .unwrap();
            match operation.wait().await {
                Outcome::Finished(Ok(Err(error))) => assert_eq!(
                    error,
                    if has_resume {
                        Failure::Invalid
                    } else {
                        Failure::ModelUnavailable
                    }
                ),
                _ => panic!("unexpected operation result"),
            }
        }
    }
}
