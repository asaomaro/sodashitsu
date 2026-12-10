use super::*;
use std::{
    os::unix::fs::symlink,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "soda-task-file-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("bin")).unwrap();
        for kind in Kind::ALL {
            let p = root.join("bin").join(kind.name());
            fs::write(&p, "#!/bin/sh\nexit 0\n").unwrap();
            fs::set_permissions(p, fs::Permissions::from_mode(0o700)).unwrap();
        }
        fs::write(root.join("task.md"), "native task snapshot").unwrap();
        Self(root)
    }
    fn path(&self) -> OsString {
        self.0.join("bin").into_os_string()
    }
    fn open(&self) -> Result<Prepared> {
        Prepared::open(
            &self.0,
            &RelativePath::parse("task.md").unwrap(),
            Kind::Codex,
            &self.path(),
            &cancel(),
        )
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn cancel() -> Cancellation {
    Cancellation::new(Duration::from_secs(5)).unwrap()
}

#[test]
fn copilot_history_resume_uses_fixed_two_arguments_and_revalidates_id() {
    use sodashitsu_protocol::{agent_history::ResumeSessionId, agent_report::ReportedEngine};
    let fixture = Fixture::new();
    let id = "12345678-1234-4234-8234-123456789abc";
    let launch = InitialLaunch::resume(
        &fixture.0,
        ReportedEngine::Copilot,
        &ResumeSessionId::parse(id).unwrap(),
        &fixture.path(),
        &cancel(),
    )
    .unwrap();
    assert_eq!(launch.program().file_name().unwrap(), "copilot");
    assert_eq!(
        launch.args(),
        &[OsString::from("--resume"), OsString::from(id)]
    );
    launch.verify_before_spawn().unwrap();
    for bad in ["short", "00000000-0000-0000-0000-000000000000"] {
        let id = ResumeSessionId::parse(bad).unwrap();
        assert!(matches!(
            InitialLaunch::resume(
                &fixture.0,
                ReportedEngine::Copilot,
                &id,
                &fixture.path(),
                &cancel()
            ),
            Err(Error::Invalid)
        ));
    }
}

#[test]
fn machine_instruction_uses_one_literal_argument_and_the_pinned_local_directory() {
    use crate::{Id, machine_operator::Instruction};
    use sodashitsu_protocol::agent_report::Engine;

    let fixture = Fixture::new();
    let snapshot = format!(
        "{}$(inert) 日本語",
        "x".repeat(limits::FILE_BYTES - "$(inert) 日本語".len())
    );
    let instruction = Instruction::new(snapshot.clone().into_boxed_str()).unwrap();
    let command = fixture.0.join("sodactl");
    let registration = Id::parse("11223344-5566-4778-8899-aabbccddeeff").unwrap();
    for engine in [Engine::Claude, Engine::Codex] {
        let initial = InitialLaunch::machine_instruction(
            &fixture.0,
            engine,
            &instruction,
            &fixture.path(),
            &cancel(),
            MachineMcp::new(&command, registration).unwrap(),
        )
        .unwrap();
        assert_eq!(initial.program().file_name().unwrap(), engine.as_str());
        assert_eq!(initial.args()[initial.args().len() - 2], "--");
        assert!(
            initial
                .args()
                .last()
                .unwrap()
                .to_str()
                .unwrap()
                .ends_with(&snapshot)
        );
        let directory = fs::metadata(&fixture.0).unwrap();
        assert!(initial.matches_directory(directory.dev(), directory.ino()));
        initial.verify_before_spawn().unwrap();
    }
    fs::remove_file(fixture.0.join("bin/codex")).unwrap();
    assert!(matches!(
        InitialLaunch::machine_instruction(
            &fixture.0,
            Engine::Codex,
            &instruction,
            &fixture.path(),
            &cancel(),
            MachineMcp::new(&command, registration).unwrap(),
        ),
        Err(Error::Unavailable)
    ));
}
#[test]
fn remote_work_registration_keeps_engine_configuration_and_instruction_separate() {
    use crate::{Id, machine_operator::Instruction};
    use serde_json::{Value, json};
    use sodashitsu_protocol::{
        agent_report::Engine,
        pane_invocation::{CAPABILITY_ENV, PANE_ENV, RUN_ENV, SOCKET_ENV},
    };

    let fixture = Fixture::new();
    let program = fixture.0.join(r#"操舵室 "quoted"\bin/sodactl"#);
    let registration = Id::parse("11223344-5566-4778-8899-aabbccddeeff").unwrap();
    let name = "sodashitsu_remote_11223344556647788899aabb";
    let text = "--mcp-config {unexpected}\n$(inert) 日本語";
    let instruction = Instruction::new(text.into()).unwrap();
    let environment = [PANE_ENV, RUN_ENV, CAPABILITY_ENV, SOCKET_ENV];
    for engine in [Engine::Codex, Engine::Claude] {
        let mcp = MachineMcp::new(&program, registration).unwrap();
        let launch = InitialLaunch::machine_instruction(
            &fixture.0,
            engine,
            &instruction,
            &fixture.path(),
            &cancel(),
            mcp,
        )
        .unwrap();
        let args = launch
            .args()
            .iter()
            .map(|arg| arg.to_str().unwrap())
            .collect::<Vec<_>>();
        let (prompt, options) = args.split_last().unwrap();
        assert_eq!(options.last(), Some(&"--"));
        let (guide, suffix) = prompt.split_once("\n\n").unwrap();
        assert!(guide.contains(&format!("remote_work from MCP server {name}")));
        assert_eq!(suffix, text);

        match engine {
            Engine::Codex => {
                assert_eq!(options.len(), 4);
                assert_eq!(&options[..2], ["--no-daemon", "-c"]);
                let config = options[2];
                let prefix = format!("mcp_servers.{name}={{command=");
                let suffix = format!(",args=[\"work\",\"mcp\"],env_vars={}}}", json!(environment));
                let command = config
                    .strip_prefix(&prefix)
                    .unwrap()
                    .strip_suffix(&suffix)
                    .unwrap();
                assert_eq!(
                    serde_json::from_str::<String>(command).unwrap(),
                    program.to_str().unwrap()
                );
            }
            Engine::Claude => {
                assert_eq!(options.len(), 3);
                assert_eq!(options[0], "--mcp-config");
                let config: Value = serde_json::from_str(options[1]).unwrap();
                let server = &config["mcpServers"][name];
                assert_eq!(config["mcpServers"].as_object().unwrap().len(), 1);
                assert_eq!(server["type"], "stdio");
                assert_eq!(server["command"], program.to_str().unwrap());
                assert_eq!(server["args"], json!(["work", "mcp"]));
                assert_eq!(server["env"].as_object().unwrap().len(), environment.len());
                for key in environment {
                    assert_eq!(server["env"][key], format!("${{{key}}}"));
                }
            }
        }

        let ordinary =
            InitialLaunch::interactive(&fixture.0, engine, &fixture.path(), &cancel()).unwrap();
        assert!(ordinary.args().is_empty());
    }

    let other = Id::parse("ffeeddcc-bbaa-4889-8667-554433221100").unwrap();
    let first = MachineMcp::new(&program, registration).unwrap();
    let second = MachineMcp::new(&program, other).unwrap();
    assert_ne!(
        first.arguments(Engine::Codex),
        second.arguments(Engine::Codex)
    );
}

#[test]
fn remote_work_registration_rejects_paths_that_cannot_be_forwarded_verbatim() {
    use crate::Id;
    use std::os::unix::ffi::OsStrExt;

    let registration = Id::parse("11223344-5566-4778-8899-aabbccddeeff").unwrap();
    for path in [
        OsStr::new("relative/sodactl"),
        OsStr::new("/new\nline/sodactl"),
        OsStr::new("/${rewrite}/sodactl"),
        OsStr::from_bytes(b"/invalid-\xff/sodactl"),
    ] {
        assert!(matches!(
            MachineMcp::new(Path::new(path), registration),
            Err(Error::Unavailable)
        ));
    }
}

#[test]
fn captures_checked_utf8_once_and_does_not_reread_mutable_task_path() {
    let f = Fixture::new();
    let prepared = f.open().unwrap();
    assert_eq!(prepared.kind(), Kind::Codex);
    assert_eq!(
        *prepared.digest(),
        <[u8; 32]>::from(Sha256::digest(b"native task snapshot"))
    );
    fs::write(
        f.0.join("task.md"),
        "replacement which must not become the task",
    )
    .unwrap();
    prepared.revalidate(&f.path(), &cancel()).unwrap();
    let launch = prepared.into_launch();
    assert!(
        launch
            .args()
            .last()
            .unwrap()
            .to_str()
            .unwrap()
            .ends_with("native task snapshot")
    );
    assert!(launch.program().is_absolute());
    let cwd = fs::metadata(launch.cwd()).unwrap();
    let root = fs::metadata(&f.0).unwrap();
    assert_eq!((cwd.dev(), cwd.ino()), (root.dev(), root.ino()));
}
#[test]
fn enforces_64k_bytes_utf8_nul_and_nonempty_before_launch() {
    let f = Fixture::new();
    for bytes in [vec![], vec![0], vec![255], vec![b'a'; 65537]] {
        fs::write(f.0.join("task.md"), bytes).unwrap();
        assert!(f.open().is_err());
    }
    for bytes in [
        vec![b'a'; 65536],
        "日本語\n'\";$(touch NO)".as_bytes().to_vec(),
    ] {
        fs::write(f.0.join("task.md"), bytes).unwrap();
        assert!(f.open().is_ok());
    }
}
#[test]
fn rejects_symlink_parent_leaf_and_fifo_without_reading_outside_or_hanging() {
    let f = Fixture::new();
    let outside = Fixture::new();
    fs::remove_file(f.0.join("task.md")).unwrap();
    symlink(outside.0.join("task.md"), f.0.join("task.md")).unwrap();
    assert!(f.open().is_err());
    symlink(&outside.0, f.0.join("directory")).unwrap();
    assert!(
        Prepared::open(
            &f.0,
            &RelativePath::parse("directory/task.md").unwrap(),
            Kind::Codex,
            &f.path(),
            &cancel()
        )
        .is_err()
    );
    fs::remove_file(f.0.join("task.md")).unwrap();
    rustix::fs::mknodat(
        rustix::fs::CWD,
        f.0.join("task.md"),
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
        0,
    )
    .unwrap();
    assert!(f.open().is_err());
}
#[test]
fn root_replacement_between_pin_and_selected_file_is_rejected() {
    let f = Fixture::new();
    let outside = Fixture::new();
    let moved = f.0.with_extension("retired");
    let result = Prepared::open_with(
        &f.0,
        &RelativePath::parse("task.md").unwrap(),
        Kind::Codex,
        &f.path(),
        &cancel(),
        |phase| {
            if phase == Phase::Pinned {
                fs::rename(&f.0, &moved).unwrap();
                symlink(&outside.0, &f.0).unwrap();
            }
        },
    );
    assert!(matches!(result, Err(Error::Changed)));
    fs::remove_file(&f.0).unwrap();
    fs::rename(&moved, &f.0).unwrap();
}
#[test]
fn revalidation_rejects_project_replacement_and_kind_resolution_changes() {
    let f = Fixture::new();
    let prepared = f.open().unwrap();
    let moved = f.0.with_extension("retired");
    fs::rename(&f.0, &moved).unwrap();
    fs::create_dir(&f.0).unwrap();
    assert_eq!(
        prepared.revalidate(&f.path(), &cancel()),
        Err(Error::Changed)
    );
    fs::remove_dir(&f.0).unwrap();
    fs::rename(&moved, &f.0).unwrap();
    prepared.revalidate(&f.path(), &cancel()).unwrap();
    fs::remove_file(f.0.join("bin/codex")).unwrap();
    assert_eq!(
        prepared.revalidate(&f.path(), &cancel()),
        Err(Error::Changed)
    );
}
#[test]
fn held_launch_cwd_cannot_follow_replacement_and_closes_descriptor_on_exec() {
    let f = Fixture::new();
    let outside = Fixture::new();
    let launch = f.open().unwrap().into_launch();
    let expected = fs::metadata(&f.0).unwrap();
    let fd = launch.cwd().file_name().unwrap().to_str().unwrap();
    let retired = f.0.with_extension("retired");
    fs::rename(&f.0, &retired).unwrap();
    symlink(&outside.0, &f.0).unwrap();
    let output=Command::new("/usr/bin/python3").args(["-c",&format!("import os; s=os.stat('.'); assert (s.st_dev,s.st_ino)==({},{}); assert not os.path.exists('/proc/self/fd/{}'); print('PINNED')",expected.dev(),expected.ino(),fd)]).current_dir(launch.cwd()).env_clear().output().unwrap();
    fs::remove_file(&f.0).unwrap();
    fs::rename(&retired, &f.0).unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"PINNED\n");
}
#[test]
fn kind_presence_is_fixed_bounded_and_never_searches_current_directory() {
    let f = Fixture::new();
    let all = kinds(&f.path(), &cancel()).unwrap();
    for kind in Kind::ALL {
        assert!(all.available(kind));
    }
    fs::set_permissions(f.0.join("bin/muse"), fs::Permissions::from_mode(0o600)).unwrap();
    fs::remove_file(f.0.join("bin/agy")).unwrap();
    let found = kinds(&f.path(), &cancel()).unwrap();
    assert!(!found.available(Kind::Muse));
    assert!(!found.available(Kind::Agy));
    assert!(found.available(Kind::Codex));
    let relative = kinds(OsStr::new("bin::."), &cancel()).unwrap();
    for kind in Kind::ALL {
        assert!(!relative.available(kind));
    }
    assert!(matches!(
        kinds(OsStr::new(&vec!["/tmp"; 65].join(":")), &cancel()),
        Err(Error::Limit)
    ));
    assert!(matches!(
        kinds(OsStr::new(&"a".repeat(65537)), &cancel()),
        Err(Error::Limit)
    ));
}
#[test]
fn cancellation_prevents_selection_and_root_relative_input_is_invalid() {
    let f = Fixture::new();
    let cancelled = cancel();
    cancelled.cancel();
    assert!(matches!(
        Prepared::open(
            &f.0,
            &RelativePath::parse("task.md").unwrap(),
            Kind::Codex,
            &f.path(),
            &cancelled
        ),
        Err(Error::Cancelled)
    ));
    assert!(matches!(
        Prepared::open(
            Path::new("relative"),
            &RelativePath::parse("task.md").unwrap(),
            Kind::Codex,
            &f.path(),
            &cancel()
        ),
        Err(Error::Invalid)
    ));
}

#[test]
fn snapshot_project_identity_is_bound_to_the_pinned_cwd_even_with_root_aba() {
    let f = Fixture::new();
    let outside = Fixture::new();
    let retired = f.0.with_extension("retired");
    let result = Prepared::open_with(
        &f.0,
        &RelativePath::parse("task.md").unwrap(),
        Kind::Codex,
        &f.path(),
        &cancel(),
        |phase| match phase {
            Phase::Pinned => {
                fs::rename(&f.0, &retired).unwrap();
                symlink(&outside.0, &f.0).unwrap();
            }
            Phase::Read => {
                fs::remove_file(&f.0).unwrap();
                fs::rename(&retired, &f.0).unwrap();
            }
        },
    );
    if fs::symlink_metadata(&f.0).unwrap().file_type().is_symlink() {
        fs::remove_file(&f.0).unwrap();
        fs::rename(&retired, &f.0).unwrap();
    }
    assert!(matches!(result, Err(Error::Changed)));
}

#[test]
fn interactive_launch_uses_the_fixed_engine_without_a_task_file_or_arguments() {
    use sodashitsu_protocol::agent_report::Engine;

    let f = Fixture::new();
    fs::remove_file(f.0.join("task.md")).unwrap();
    let cancel = cancel();
    let launch = InitialLaunch::interactive(&f.0, Engine::Claude, &f.path(), &cancel).unwrap();
    assert_eq!(
        launch.program(),
        f.0.join("bin/claude").canonicalize().unwrap()
    );
    assert!(launch.args().is_empty());
    let root = fs::metadata(&f.0).unwrap();
    assert!(launch.matches_directory(root.dev(), root.ino()));
    assert!(!launch.matches_directory(root.dev(), root.ino().wrapping_add(1)));
    launch.revalidate(&f.path(), &cancel).unwrap();
    assert!(matches!(
        InitialLaunch::interactive(&f.0, Engine::Codex, OsStr::new("bin:."), &cancel),
        Err(Error::Unavailable)
    ));
    fs::remove_file(f.0.join("bin/claude")).unwrap();
    assert_eq!(launch.revalidate(&f.path(), &cancel), Err(Error::Changed));
}

#[test]
fn interactive_launch_does_not_follow_a_later_project_replacement() {
    use sodashitsu_protocol::agent_report::Engine;

    let f = Fixture::new();
    let neighbor = Fixture::new();
    let launch = InitialLaunch::interactive(&f.0, Engine::Codex, &f.path(), &cancel()).unwrap();
    let expected = fs::metadata(&f.0).unwrap();
    let retired = f.0.with_extension("retired");
    fs::rename(&f.0, &retired).unwrap();
    symlink(&neighbor.0, &f.0).unwrap();
    assert_eq!(launch.revalidate(&f.path(), &cancel()), Err(Error::Changed));
    let physical = fs::metadata(launch.cwd()).unwrap();
    fs::remove_file(&f.0).unwrap();
    fs::rename(retired, &f.0).unwrap();
    assert_eq!(
        (physical.dev(), physical.ino()),
        (expected.dev(), expected.ino())
    );
}

#[test]
fn interactive_uses_fixed_executable_and_revalidates_it() {
    use sodashitsu_protocol::agent_kind::AgentKind;
    let fixture = Fixture::new();
    for kind in [AgentKind::Cursor, AgentKind::Kiro] {
        let executable = fixture.0.join("bin").join(kind.executable());
        fs::write(&executable, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        let launch =
            InitialLaunch::interactive(&fixture.0, kind, &fixture.path(), &cancel()).unwrap();
        assert_eq!(launch.program(), fs::canonicalize(&executable).unwrap());
        assert!(launch.args().is_empty());
        assert!(launch.revalidate(&fixture.path(), &cancel()).is_ok());
        fs::remove_file(&executable).unwrap();
        assert!(matches!(
            launch.revalidate(&fixture.path(), &cancel()),
            Err(Error::Changed)
        ));
    }
}

#[test]
fn agy_resume_uses_fixed_conversation_argument() {
    use sodashitsu_protocol::{agent_history::ResumeSessionId, agent_report::ReportedEngine};
    let fixture = Fixture::new();
    let id = "12345678-1234-4234-8234-123456789abc";
    let launch = InitialLaunch::resume(
        &fixture.0,
        ReportedEngine::Agy,
        &ResumeSessionId::parse(id).unwrap(),
        &fixture.path(),
        &cancel(),
    )
    .unwrap();
    assert_eq!(launch.program().file_name().unwrap(), "agy");
    assert_eq!(
        launch.args(),
        &[OsString::from("--conversation"), OsString::from(id)]
    );
}

#[test]
fn muse_resume_uses_literal_uuid_v7() {
    use sodashitsu_protocol::{agent_history::ResumeSessionId, agent_report::ReportedEngine};
    let fixture = Fixture::new();
    let id = "01991b28-c400-7000-8000-000000000001";
    let launch = InitialLaunch::resume(
        &fixture.0,
        ReportedEngine::Muse,
        &ResumeSessionId::parse(id).unwrap(),
        &fixture.path(),
        &cancel(),
    )
    .unwrap();
    assert_eq!(launch.program().file_name().unwrap(), "muse");
    assert_eq!(
        launch.args(),
        &[OsString::from("resume"), OsString::from(id)]
    );
}
