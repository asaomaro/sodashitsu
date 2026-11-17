//! Private-fixture executable for the core seam, not a server route or a model invocation.
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    use sodashitsu_agent_observation::{Evidence, Kind, Reply, Request, Screen, Status, Tracker};
    use sodashitsu_pty::{Geometry, Limits, Pty, SpawnSpec};
    use sodashitsu_terminal::{LiveConfig, LiveSession, QueryContext, ResponseRole};
    use std::{
        collections::BTreeMap,
        os::unix::fs::PermissionsExt,
        path::PathBuf,
        time::{Duration, Instant},
    };
    use uuid::Uuid;
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let root = PathBuf::from(&args[1]);
    assert!(root.is_absolute());
    assert!(std::fs::read_dir(&root).unwrap().next().is_none());
    let executable = root.join("codex");
    let mut target = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&executable)
        .unwrap();
    std::io::copy(&mut std::fs::File::open("/bin/cat").unwrap(), &mut target).unwrap();
    drop(target);
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
    let vt = "\x1b[2J\x1b[22;1H› \x1b[23;3H? for shortcuts\x1b[22;3H";
    let mut pty = Pty::spawn(
        SpawnSpec {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                "stty -echo -icanon; printf '%s' \"$1\"; exec \"$2\"".into(),
                "fixture".into(),
                vt.into(),
                executable.into_os_string(),
            ],
            cwd: root.clone(),
            env: BTreeMap::from([
                ("HOME".into(), root.clone().into_os_string()),
                ("PATH".into(), "/usr/bin:/bin".into()),
                ("ENV".into(), "".into()),
                ("BASH_ENV".into(), "".into()),
            ]),
            geometry: Geometry {
                cols: 100,
                rows: 24,
                ..Geometry::default()
            },
        },
        Limits {
            grace: Duration::from_millis(10),
            ..Limits::default()
        },
    )
    .unwrap();
    let mut terminal = LiveSession::new(
        LiveConfig {
            cols: 100,
            rows: 24,
            ..LiveConfig::default()
        },
        QueryContext::default(),
        ResponseRole::Owner,
    )
    .unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        let mut bytes = Vec::new();
        loop {
            let chunk = pty.read().await.unwrap();
            terminal.feed(&chunk).unwrap();
            bytes.extend(chunk);
            assert!(bytes.len() <= 32768);
            if bytes
                .windows(b"\x1b[22;3H".len())
                .any(|b| b == b"\x1b[22;3H")
            {
                break;
            }
        }
    })
    .await
    .unwrap();
    let screen = Screen::capture(&terminal).unwrap();
    let captured = Instant::now();
    let probe = pty.observation_probe();
    let deadline = Instant::now() + Duration::from_secs(2);
    let sample = loop {
        assert!(Instant::now() < deadline);
        let worker = probe.clone();
        let value = tokio::task::spawn_blocking(move || worker.sample(deadline))
            .await
            .unwrap();
        match value {
            Ok(value)
                if value
                    .processes()
                    .iter()
                    .any(|p| p.executable_name() == Some("codex")) =>
            {
                break value;
            }
            Ok(_)
            | Err(
                sodashitsu_pty::ObservationError::Changed
                | sodashitsu_pty::ObservationError::Unavailable,
            ) => {}
            Err(error) => panic!("private fixture observation failed: {error:?}"),
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    };
    let request = Request::new(Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()).unwrap();
    let mut tracker = Tracker::new(request.run_id(), probe.clone()).unwrap();
    let observed = tracker
        .observe(
            request.run_id(),
            sample,
            Some(&screen),
            captured,
            Instant::now(),
        )
        .unwrap();
    assert_eq!(observed.status(), Status::Observed);
    let first = observed.agent().unwrap();
    assert_eq!(first.kind(), Kind::Codex);
    assert_eq!(first.evidence(), Evidence::ScreenIdle);
    let captured = Instant::now();
    let worker = probe.clone();
    let sample =
        tokio::task::spawn_blocking(move || worker.sample(Instant::now() + Duration::from_secs(1)))
            .await
            .unwrap()
            .unwrap();
    let second = tracker
        .observe(
            request.run_id(),
            sample,
            Some(&screen),
            captured,
            Instant::now(),
        )
        .unwrap();
    assert_eq!(second.agent().unwrap().id(), first.id());
    let reply = Reply::new(request, 1000, second.status(), second.agent()).unwrap();
    assert_eq!(Reply::parse(&reply.encode().unwrap()).unwrap(), reply);
    tracker.invalidate();
    pty.stop();
    let mut exit = pty.exit_observer();
    let report = tokio::time::timeout(Duration::from_secs(4), exit.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(report.leader_reaped && !report.timed_out);
    assert!(probe.foreground().is_err());
    println!(
        "agent-observation-core: pass (owned PTY, finite snapshot, inference, stable UUID, reaped)"
    );
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("agent observation core smoke requires Linux; other OS not verified");
    std::process::exit(2);
}
