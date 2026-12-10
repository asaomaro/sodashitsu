use super::*;
use sodashitsu_pty::{Geometry, Limits, Pty, SpawnSpec};
use std::{
    collections::BTreeMap,
    os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
};
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
struct Home(PathBuf);
impl Home {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("soda-agent-tracker-{}", Uuid::new_v4()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        Self(path)
    }
    fn program(&self, name: &str, source: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::copy(source, &path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path
    }
    fn start(&self, program: &Path, args: Vec<std::ffi::OsString>) -> Pty {
        Pty::spawn(
            SpawnSpec {
                program: program.to_owned(),
                args,
                cwd: self.0.clone(),
                env: BTreeMap::from([
                    ("HOME".into(), self.0.clone().into_os_string()),
                    ("PATH".into(), "/usr/bin:/bin".into()),
                    ("ENV".into(), "".into()),
                    ("BASH_ENV".into(), "".into()),
                    ("PS1".into(), "TRACKER_READY> ".into()),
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
        .unwrap()
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
async fn until(pty: &mut Pty, marker: &[u8]) -> Vec<u8> {
    tokio::time::timeout(Duration::from_secs(4), async {
        let mut bytes = Vec::new();
        loop {
            bytes.extend(pty.read().await.unwrap());
            if bytes.windows(marker.len()).any(|s| s == marker) {
                break bytes;
            }
            assert!(bytes.len() < 65536);
        }
    })
    .await
    .unwrap()
}
async fn finish(pty: &mut Pty) {
    pty.stop();
    let report = tokio::time::timeout(Duration::from_secs(4), pty.exit_observer().wait())
        .await
        .unwrap()
        .unwrap();
    assert!(report.leader_reaped);
    assert!(!report.timed_out);
}
fn sample(probe: &ObservationProbe) -> ObservationSample {
    probe
        .sample(Instant::now() + Duration::from_secs(1))
        .unwrap()
}
fn observe(
    tracker: &mut Tracker,
    probe: &ObservationProbe,
    screen: Option<&Screen>,
) -> Observation {
    let captured = Instant::now();
    let value = sample(probe);
    tracker
        .observe(tracker.run_id(), value, screen, captured, Instant::now())
        .unwrap()
}
async fn program_is(pty: &Pty, name: &str) {
    tokio::time::timeout(Duration::from_secs(2), async {
        while std::fs::read_link(format!("/proc/{}/exe", pty.pid()))
            .unwrap()
            .file_name()
            .unwrap()
            != name
        {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
}
async fn has_processes(probe: &ObservationProbe, names: &[&str]) -> ObservationSample {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Ok(value) = probe.sample(Instant::now() + Duration::from_secs(1)) {
                if names.iter().all(|name| {
                    value
                        .processes()
                        .iter()
                        .any(|p| p.executable_name() == Some(name))
                }) {
                    break value;
                }
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn actual_native_kinds_have_stable_uuid_but_no_invented_model_state() {
    let _serial = SERIAL.lock().await;
    for (name, kind) in [
        ("claude", Kind::Claude),
        ("codex", Kind::Codex),
        ("muse", Kind::Muse),
        ("muse-bin-0.1.0-R708.1", Kind::Muse),
        ("agy", Kind::Agy),
        ("antigravity-cli", Kind::Agy),
        ("copilot", Kind::Copilot),
        ("github-copilot", Kind::Copilot),
        ("bob", Kind::Bob),
        ("bobshell", Kind::Bob),
        ("grok", Kind::Grok),
        ("grok-build", Kind::Grok),
        ("cursor", Kind::Cursor),
        ("cursor-agent", Kind::Cursor),
    ] {
        let home = Home::new();
        let program = home.program(name, "/bin/cat");
        let mut pty = home.start(&program, vec![]);
        let probe = pty.observation_probe();
        let mut tracker = Tracker::new(Uuid::new_v4(), probe.clone()).unwrap();
        let first = observe(&mut tracker, &probe, None);
        let second = observe(&mut tracker, &probe, None);
        assert_eq!(first.status(), Status::Observed);
        let agent = first.agent().unwrap();
        assert_eq!(agent.kind(), kind);
        assert_eq!(agent.state(), crate::State::Unknown);
        assert_eq!(agent.evidence(), Evidence::None);
        assert!(!agent.id().is_nil());
        assert_eq!(agent.id(), second.agent().unwrap().id());
        finish(&mut pty).await;
    }
}
#[tokio::test]
async fn ordinary_observation_keeps_uuid_but_cannot_extend_an_input_image() {
    let _serial = SERIAL.lock().await;
    let home = Home::new();
    let program = home.program("claude", "/bin/cat");
    let mut pty = home.start(&program, vec![]);
    let probe = pty.observation_probe();
    let run = Uuid::new_v4();
    let mut tracker = Tracker::new(run, probe.clone()).unwrap();
    let captured = Instant::now();
    let mut input = sample(&probe);
    input
        .pin_images(Instant::now() + Duration::from_secs(1))
        .unwrap();
    let ready = tracker
        .observe(run, input, None, captured, Instant::now())
        .unwrap();
    let id = ready.agent().unwrap().id();
    let (foreground, image, expires) = tracker.actor_of(id, Kind::Claude, Instant::now()).unwrap();
    assert!(image.in_group(foreground));

    let normal = observe(&mut tracker, &probe, None);
    assert_eq!(normal.agent().unwrap().id(), id);
    assert_eq!(tracker.next_deadline(), Some(expires));
    assert!(tracker.actor_of(id, Kind::Claude, expires).is_none());
    assert!(!tracker.expire(expires));
    assert!(
        tracker
            .next_deadline()
            .is_some_and(|deadline| deadline > expires)
    );
    finish(&mut pty).await;
}

#[tokio::test]
async fn display_seen_is_bounded_and_graph_disable_keeps_display_timeline() {
    let _serial = SERIAL.lock().await;
    let home = Home::new();
    let program = home.program("codex", "/bin/cat");
    let mut pty = home.start(&program, vec![]);
    let probe = pty.observation_probe();
    let mut tracker = Tracker::new(Uuid::new_v4(), probe.clone()).unwrap();
    let id = observe(&mut tracker, &probe, None).agent().unwrap().id();
    let agent = |evidence| Agent::new(id, Kind::Codex, evidence).unwrap();
    let now = Instant::now();
    let start = now - Duration::from_secs(4);
    tracker.track_graph(true);
    tracker.adopt_display(agent(Evidence::ScreenWorking), start, 100);
    tracker.adopt_display(
        agent(Evidence::ScreenWorking),
        start + Duration::from_secs(3),
        103,
    );
    tracker.adopt_display(agent(Evidence::ScreenIdle), now, 104);
    assert_eq!(tracker.display_state(now).unwrap().completion_seq, 1);
    assert!(!tracker.mark_display_seen(id, 2, now));
    assert!(!tracker.mark_display_seen(Uuid::new_v4(), 1, now));
    assert!(tracker.mark_display_seen(id, 1, now));
    tracker.track_graph(false);
    let display = tracker.display_state(now).unwrap();
    assert_eq!(
        (display.completion_seq, display.seen_seq, display.since_ms),
        (1, 1, 104)
    );
    assert!(tracker.mark_display_seen(id, 0, now));
    assert_eq!(tracker.display_state(now).unwrap().seen_seq, 1);
    tracker.invalidate();
    assert!(tracker.display_state(now).is_none());
    assert!(!tracker.mark_display_seen(id, 1, now));
    finish(&mut pty).await;
}

#[tokio::test]
async fn actual_private_vt_output_combines_with_owned_kind_only_as_screen_inference() {
    let _serial = SERIAL.lock().await;
    for name in ["claude", "codex"] {
        let home = Home::new();
        let agent = home.program(name, "/bin/cat");
        let vt = if name == "codex" {
            "\x1b[2J\x1b[22;1H› \x1b[23;3H? for shortcuts\x1b[22;3H"
        } else {
            "\x1b[2J\x1b[21;1H────────────────\x1b[22;1H❯ \x1b[23;1H────────────────\x1b[24;3H? for shortcuts\x1b[22;3H"
        };
        let mut pty = home.start(
            Path::new("/bin/sh"),
            vec![
                "-c".into(),
                "stty -echo -icanon; printf '%s' \"$1\"; exec \"$2\"".into(),
                "fixture".into(),
                vt.into(),
                agent.into_os_string(),
            ],
        );
        let bytes = until(&mut pty, b"\x1b[22;3H").await;
        program_is(&pty, name).await;
        let mut terminal = crate::test_support::terminal(100, 24);
        for chunk in bytes.chunks(8192) {
            terminal.feed(chunk).unwrap();
        }
        let screen = Screen::capture(&terminal).unwrap();
        let probe = pty.observation_probe();
        let mut tracker = Tracker::new(Uuid::new_v4(), probe.clone()).unwrap();
        let observed = observe(&mut tracker, &probe, Some(&screen));
        assert_eq!(observed.agent().unwrap().evidence(), Evidence::ScreenIdle);
        let no_screen = observe(&mut tracker, &probe, None);
        assert_eq!(
            no_screen.agent().unwrap().id(),
            observed.agent().unwrap().id()
        );
        assert_eq!(no_screen.agent().unwrap().state(), crate::State::Unknown);
        finish(&mut pty).await;
    }
}
#[tokio::test]
async fn versioned_native_claude_is_identified_through_actual_argv0_symlink() {
    let _serial = SERIAL.lock().await;
    let home = Home::new();
    let version = home.program("2.1.319", "/bin/cat");
    let entry = home.0.join("claude");
    symlink(version, &entry).unwrap();
    let mut pty = home.start(&entry, vec![]);
    let probe = pty.observation_probe();
    let mut tracker = Tracker::new(Uuid::new_v4(), probe.clone()).unwrap();
    assert_eq!(
        observe(&mut tracker, &probe, None).agent().unwrap().kind(),
        Kind::Claude
    );
    finish(&mut pty).await;
}
#[tokio::test]
async fn name_substrings_and_generic_runtime_argv0_never_establish_a_kind() {
    let _serial = SERIAL.lock().await;
    for name in ["claude-helper", "codex-backup", "node"] {
        let home = Home::new();
        let binary = home.program(name, "/bin/cat");
        let program = if name == "node" {
            let alias = home.0.join("claude");
            symlink(binary, &alias).unwrap();
            alias
        } else {
            binary
        };
        let mut pty = home.start(&program, vec![]);
        let probe = pty.observation_probe();
        let mut tracker = Tracker::new(Uuid::new_v4(), probe.clone()).unwrap();
        let observed = observe(&mut tracker, &probe, None);
        assert_eq!(observed.status(), Status::Unrecognized);
        assert!(observed.agent().is_none());
        finish(&mut pty).await;
    }
}
#[tokio::test]
async fn conflicting_native_executable_and_argv0_are_unknown() {
    let _serial = SERIAL.lock().await;
    let home = Home::new();
    let program = home.program("claude", "/bin/cat");
    let mut pty = home.start(
        Path::new("/bin/bash"),
        vec![
            "--noprofile".into(),
            "--norc".into(),
            "-c".into(),
            "exec -a codex \"$1\"".into(),
            "fixture".into(),
            program.into_os_string(),
        ],
    );
    program_is(&pty, "claude").await;
    let probe = pty.observation_probe();
    let mut tracker = Tracker::new(Uuid::new_v4(), probe.clone()).unwrap();
    let observed = observe(&mut tracker, &probe, None);
    assert_eq!(observed.status(), Status::Unknown);
    assert!(observed.agent().is_none());
    finish(&mut pty).await;
}
#[tokio::test]
async fn actual_wrapper_child_is_detected_but_outer_agent_owns_nested_agent() {
    let _serial = SERIAL.lock().await;
    for root in ["wrapper", "claude", "codex"] {
        let home = Home::new();
        let wrapper = home.program(root, "/bin/sh");
        let inner = home.program("nested/codex", "/bin/cat");
        let mut pty = home.start(
            &wrapper,
            vec![
                "-c".into(),
                "\"$1\" < /dev/tty & printf 'WRAPPER_READY\\n'; wait".into(),
                "fixture".into(),
                inner.into_os_string(),
            ],
        );
        until(&mut pty, b"WRAPPER_READY").await;
        let probe = pty.observation_probe();
        let captured = Instant::now();
        let value = has_processes(&probe, &[root, "codex"]).await;
        assert!(value.processes().len() >= 2);
        let mut tracker = Tracker::new(Uuid::new_v4(), probe.clone()).unwrap();
        let observed = tracker
            .observe(tracker.run_id(), value, None, captured, Instant::now())
            .unwrap();
        assert_eq!(
            observed.agent().unwrap().kind(),
            if root == "claude" {
                Kind::Claude
            } else {
                Kind::Codex
            }
        );
        finish(&mut pty).await;
    }
}
#[tokio::test]
async fn independent_actual_agent_candidates_are_ambiguous_and_do_not_publish_an_id() {
    let _serial = SERIAL.lock().await;
    let home = Home::new();
    let claude = home.program("claude", "/bin/cat");
    let codex = home.program("codex", "/bin/cat");
    let mut pty = home.start(
        Path::new("/bin/sh"),
        vec![
            "-c".into(),
            "\"$1\" < /dev/tty & \"$2\" < /dev/tty & printf 'PAIR_READY\\n'; wait".into(),
            "fixture".into(),
            claude.into_os_string(),
            codex.into_os_string(),
        ],
    );
    until(&mut pty, b"PAIR_READY").await;
    let probe = pty.observation_probe();
    let captured = Instant::now();
    let value = has_processes(&probe, &["claude", "codex"]).await;
    let mut tracker = Tracker::new(Uuid::new_v4(), probe.clone()).unwrap();
    let observed = tracker
        .observe(tracker.run_id(), value, None, captured, Instant::now())
        .unwrap();
    assert_eq!(observed.status(), Status::Unknown);
    assert!(observed.agent().is_none());
    assert!(tracker.next_deadline().is_none());
    finish(&mut pty).await;
}
#[tokio::test]
async fn actual_different_pty_wrong_run_and_closed_owner_cannot_rebind_a_tracker() {
    let _serial = SERIAL.lock().await;
    let home = Home::new();
    let program = home.program("claude", "/bin/cat");
    let mut first = home.start(&program, vec![]);
    let mut second = home.start(&program, vec![]);
    let probe = first.observation_probe();
    let other = second.observation_probe();
    let mut tracker = Tracker::new(Uuid::new_v4(), probe.clone()).unwrap();
    let original = observe(&mut tracker, &probe, None).agent().unwrap().id();
    let captured = Instant::now();
    assert_eq!(
        tracker.observe(
            tracker.run_id(),
            sample(&other),
            None,
            captured,
            Instant::now()
        ),
        Err(Error::Changed)
    );
    assert!(tracker.next_deadline().is_none());
    let next = observe(&mut tracker, &probe, None).agent().unwrap().id();
    assert_ne!(next, original);
    let captured = Instant::now();
    assert_eq!(
        tracker.observe(
            Uuid::new_v4(),
            sample(&probe),
            None,
            captured,
            Instant::now()
        ),
        Err(Error::Changed)
    );
    assert!(tracker.next_deadline().is_none());
    let captured = Instant::now();
    let pending = sample(&probe);
    finish(&mut first).await;
    assert_eq!(
        tracker.observe(tracker.run_id(), pending, None, captured, Instant::now()),
        Err(Error::Changed)
    );
    finish(&mut second).await;
}
#[tokio::test]
async fn actual_same_kind_same_pid_exec_allocates_a_new_uuid() {
    let _serial = SERIAL.lock().await;
    let home = Home::new();
    let original = home.program("claude", "/bin/sh");
    let target = home.program("next/claude", "/bin/cat");
    let mut pty = home.start(&original, vec!["-i".into()]);
    until(&mut pty, b"TRACKER_READY> ").await;
    let probe = pty.observation_probe();
    let mut tracker = Tracker::new(Uuid::new_v4(), probe.clone()).unwrap();
    let first = observe(&mut tracker, &probe, None).agent().unwrap();
    let command = format!("exec {}\n", target.to_str().unwrap());
    pty.try_write(command.as_bytes()).unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while std::fs::read_link(format!("/proc/{}/exe", pty.pid())).unwrap() != target {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    let second = observe(&mut tracker, &probe, None).agent().unwrap();
    assert_eq!(first.kind(), second.kind());
    assert_ne!(first.id(), second.id());
    finish(&mut pty).await;
}
#[tokio::test]
async fn actual_foreground_departure_and_return_never_reuse_the_old_agent_uuid() {
    let _serial = SERIAL.lock().await;
    let home = Home::new();
    let program = home.program("claude", "/bin/sh");
    let mut pty = home.start(&program, vec!["-i".into()]);
    until(&mut pty, b"TRACKER_READY> ").await;
    let probe = pty.observation_probe();
    let mut tracker = Tracker::new(Uuid::new_v4(), probe.clone()).unwrap();
    let first = observe(&mut tracker, &probe, None).agent().unwrap().id();
    let original = probe.foreground().unwrap();
    pty.try_write(b"/bin/sleep 0.3\n").unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while probe.foreground().unwrap() == original {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        observe(&mut tracker, &probe, None).status(),
        Status::Unrecognized
    );
    until(&mut pty, b"TRACKER_READY> ").await;
    assert_ne!(
        observe(&mut tracker, &probe, None).agent().unwrap().id(),
        first
    );
    finish(&mut pty).await;
}
#[tokio::test]
async fn stale_or_future_snapshot_clears_identity_while_manual_invalidation_rekeys() {
    let _serial = SERIAL.lock().await;
    let home = Home::new();
    let program = home.program("codex", "/bin/cat");
    let mut pty = home.start(&program, vec![]);
    let probe = pty.observation_probe();
    let mut tracker = Tracker::new(Uuid::new_v4(), probe.clone()).unwrap();
    let first = observe(&mut tracker, &probe, None).agent().unwrap().id();
    let old = Instant::now() - Duration::from_secs(6);
    let value = sample(&probe);
    let stale = tracker
        .observe(tracker.run_id(), value, None, old, Instant::now())
        .unwrap();
    assert_eq!(stale.status(), Status::Stale);
    assert!(stale.agent().is_none());
    assert!(tracker.next_deadline().is_none());
    let second = observe(&mut tracker, &probe, None).agent().unwrap().id();
    assert_ne!(first, second);
    let value = sample(&probe);
    let future = Instant::now() + Duration::from_secs(1);
    assert_eq!(
        tracker
            .observe(tracker.run_id(), value, None, future, Instant::now())
            .unwrap()
            .status(),
        Status::Stale
    );
    let third = observe(&mut tracker, &probe, None).agent().unwrap().id();
    assert_ne!(second, third);
    let expiry = tracker.next_deadline().unwrap();
    assert!(!tracker.expire(Instant::now()));
    assert!(tracker.expire(expiry));
    assert!(tracker.next_deadline().is_none());
    tracker.invalidate();
    finish(&mut pty).await;
}

const GRAPH_SCREEN_READY: &str = "\x1b[?25h";

async fn graph_screen(
    pty: &mut Pty,
    terminal: &mut sodashitsu_terminal::LiveSession,
    state: &[u8],
) -> Screen {
    pty.try_write(state).unwrap();
    let bytes = until(pty, GRAPH_SCREEN_READY.as_bytes()).await;
    for chunk in bytes.chunks(8192) {
        terminal.feed(chunk).unwrap();
    }
    Screen::capture(terminal).unwrap()
}

#[tokio::test]
async fn graph_tracks_current_owned_frames_and_restarts_on_opt_in_and_exec() {
    let _serial = SERIAL.lock().await;
    let home = Home::new();
    let codex = home.program("codex", "/bin/sh");
    let claude = home.program("claude", "/bin/cat");
    let idle = "\x1b[2J\x1b[22;1H› \x1b[23;3H? for shortcuts\x1b[22;3H";
    let working = format!("{idle}\x1b[21;1H  ◦ Working (2s • esc to interrupt)\x1b[22;3H");
    let blocked = concat!(
        "\x1b[2J\x1b[20;1HWould you like to run the following command?",
        "\x1b[21;1H› 1. Yes, proceed (y)",
        "\x1b[22;1H  2. No, and tell Codex what to do differently (esc)",
        "\x1b[23;1HPress enter to confirm or esc to cancel\x1b[21;3H",
    );
    let script = r#"
        stty -echo
        printf 'GRAPH_FIXTURE_READY\n'
        while IFS= read -r state; do
            case "$state" in
                idle) printf '%s%s' "$1" "$5" ;;
                working) printf '%s%s' "$2" "$5" ;;
                blocked) printf '%s%s' "$3" "$5" ;;
                unknown) printf '%s%s' "$4" "$5" ;;
                replace) printf '%s%s' "$4" "$5"; exec "$6" ;;
                *) exit 2 ;;
            esac
        done
    "#;
    let mut pty = home.start(
        &codex,
        vec![
            "-c".into(),
            script.into(),
            "graph-observation-fixture".into(),
            idle.into(),
            working.into(),
            blocked.into(),
            "\x1b[2J\x1b[1;1HSign in to continue".into(),
            GRAPH_SCREEN_READY.into(),
            claude.into_os_string(),
        ],
    );
    until(&mut pty, b"GRAPH_FIXTURE_READY").await;
    program_is(&pty, "codex").await;
    let mut terminal = crate::test_support::terminal(100, 24);
    let probe = pty.observation_probe();
    let run = Uuid::new_v4();
    let mut tracker = Tracker::new(run, probe.clone()).unwrap();
    let screen = graph_screen(&mut pty, &mut terminal, b"idle\n").await;
    let original = observe(&mut tracker, &probe, Some(&screen))
        .agent()
        .unwrap();
    assert_eq!(original.evidence(), Evidence::ScreenIdle);
    assert_eq!(tracker.graph_state(Instant::now()), None);

    let captured_before_enable = Instant::now();
    let sampled_before_enable = sample(&probe);
    tracker.track_graph(true);
    let old_reply = tracker
        .observe(
            run,
            sampled_before_enable,
            Some(&screen),
            captured_before_enable,
            Instant::now(),
        )
        .unwrap();
    assert_eq!(old_reply.agent().unwrap().id(), original.id());
    assert_eq!(tracker.graph_state(Instant::now()), None);

    let started = observe(&mut tracker, &probe, Some(&screen))
        .agent()
        .unwrap();
    let graph = tracker.graph_state(Instant::now()).unwrap();
    assert_eq!((graph.run_id, graph.agent_id), (run, original.id()));
    assert_eq!(
        (started.id(), started.evidence()),
        (original.id(), Evidence::ScreenIdle)
    );
    assert_eq!(graph.evidence, Evidence::None);
    tracker.track_graph(true);
    tokio::time::sleep(Duration::from_secs(3)).await;

    let screen = graph_screen(&mut pty, &mut terminal, b"working\n").await;
    let active = observe(&mut tracker, &probe, Some(&screen))
        .agent()
        .unwrap();
    assert_eq!(
        (active.id(), active.evidence()),
        (original.id(), Evidence::ScreenWorking)
    );
    assert_eq!(tracker.graph_state(Instant::now()).unwrap().completed, 0);
    let screen = graph_screen(&mut pty, &mut terminal, b"idle\n").await;
    observe(&mut tracker, &probe, Some(&screen));
    assert_eq!(tracker.graph_state(Instant::now()).unwrap().completed, 1);

    for (state, evidence, approval) in [
        (&b"blocked\n"[..], Evidence::ScreenBlocked, Some(1)),
        (&b"unknown\n"[..], Evidence::None, None),
        (&b"blocked\n"[..], Evidence::ScreenBlocked, Some(1)),
        (&b"working\n"[..], Evidence::ScreenWorking, None),
        (&b"blocked\n"[..], Evidence::ScreenBlocked, Some(2)),
    ] {
        let screen = graph_screen(&mut pty, &mut terminal, state).await;
        let agent = observe(&mut tracker, &probe, Some(&screen))
            .agent()
            .unwrap();
        let graph = tracker.graph_state(Instant::now()).unwrap();
        assert_eq!(
            (
                agent.id(),
                graph.agent_id,
                graph.evidence,
                graph.completed,
                graph.approval_round
            ),
            (original.id(), original.id(), evidence, 1, approval)
        );
    }

    tracker.track_graph(false);
    assert_eq!(tracker.graph_state(Instant::now()), None);
    let screen = graph_screen(&mut pty, &mut terminal, b"idle\n").await;
    assert_eq!(
        observe(&mut tracker, &probe, Some(&screen))
            .agent()
            .unwrap()
            .id(),
        original.id()
    );
    assert_eq!(tracker.graph_state(Instant::now()), None);
    tracker.track_graph(true);
    assert_eq!(tracker.graph_state(Instant::now()), None);
    assert_eq!(
        observe(&mut tracker, &probe, Some(&screen))
            .agent()
            .unwrap()
            .id(),
        original.id()
    );
    let reenabled = tracker.graph_state(Instant::now()).unwrap();
    assert_eq!(
        (
            reenabled.agent_id,
            reenabled.evidence,
            reenabled.completed,
            reenabled.approval_round
        ),
        (original.id(), Evidence::None, 0, None)
    );

    let pid = pty.pid();
    let screen = graph_screen(&mut pty, &mut terminal, b"replace\n").await;
    program_is(&pty, "claude").await;
    assert_eq!(pty.pid(), pid);
    let replacement = observe(&mut tracker, &probe, Some(&screen))
        .agent()
        .unwrap();
    assert_eq!(replacement.kind(), Kind::Claude);
    assert_ne!(replacement.id(), original.id());
    let graph = tracker.graph_state(Instant::now()).unwrap();
    assert_eq!(
        (
            graph.run_id,
            graph.agent_id,
            graph.evidence,
            graph.completed,
            graph.approval_round
        ),
        (run, replacement.id(), Evidence::None, 0, None)
    );

    finish(&mut pty).await;
    tracker.invalidate();
    assert_eq!(tracker.graph_state(Instant::now()), None);
}

#[tokio::test]
async fn foreign_owned_pty_and_expired_sample_never_yield_a_graph_state() {
    let _serial = SERIAL.lock().await;
    let home = Home::new();
    let agent = home.program("claude", "/bin/cat");
    let mut pty = home.start(&agent, vec![]);
    let mut foreign = home.start(&agent, vec![]);
    let probe = pty.observation_probe();
    let foreign_probe = foreign.observation_probe();
    let run = Uuid::new_v4();
    let mut tracker = Tracker::new(run, probe.clone()).unwrap();
    tracker.track_graph(true);
    observe(&mut tracker, &probe, None);
    assert!(tracker.graph_state(Instant::now()).is_some());

    let captured = Instant::now();
    let outside_run = sample(&foreign_probe);
    assert_eq!(
        tracker.observe(run, outside_run, None, captured, Instant::now()),
        Err(Error::Changed)
    );
    assert_eq!(tracker.graph_state(Instant::now()), None);

    observe(&mut tracker, &probe, None);
    let current = tracker.graph_state(Instant::now()).unwrap();
    let deadline = current.captured_at + Duration::from_millis(limits::FRESH_MS);
    assert!(
        tracker
            .graph_state(deadline - Duration::from_millis(1))
            .is_some()
    );
    assert_eq!(tracker.graph_state(deadline), None);
    assert!(tracker.expire(deadline));
    assert_eq!(tracker.graph_state(deadline), None);

    finish(&mut foreign).await;
    finish(&mut pty).await;
}
