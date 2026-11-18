use super::*;
use sodashitsu_machines::{RemoteDirectory, Target};
use std::{os::unix::fs::DirBuilderExt, path::PathBuf, process::Stdio};
use tokio::io::{AsyncBufReadExt, BufReader};
const DIRECTORY: &str = "/状態 ' $(touch MUST_NOT_RUN)";
fn profile() -> Profile {
    Profile::new(
        sodashitsu_domain::new_id().unwrap(),
        "private SSH",
        Target::parse("fixture").unwrap(),
        RemoteDirectory::parse(DIRECTORY).unwrap(),
        true,
    )
    .unwrap()
}
pub(in crate::runtime::machines) struct Fixture {
    path: PathBuf,
    config: PathBuf,
    peer: Uuid,
    process: tokio::process::Child,
}
impl Fixture {
    pub(in crate::runtime::machines) async fn new(mode: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-machine-ssh-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../../.aidev/works/20261118-native-machine-connections/03-ssh/fixtures/ssh_peer.py",
        );
        // Tool dependencies may live in a user cache; the SSH peer itself still
        // receives only its private HOME/config/keys. Private outer test runners
        // provide SODA_TEST_PYTHONPATH explicitly.
        let pythonpath = std::env::var_os("SODA_TEST_PYTHONPATH").unwrap_or_else(|| {
            let output = std::process::Command::new("/usr/bin/python3")
                .args(["-c", "import site; print(site.getusersitepackages())"])
                .output()
                .unwrap();
            assert!(output.status.success());
            String::from_utf8(output.stdout)
                .unwrap()
                .trim()
                .to_owned()
                .into()
        });
        let mut process = tokio::process::Command::new("/usr/bin/python3")
            .args([script.as_os_str(), path.as_os_str(), mode.as_ref()])
            .env_clear()
            .env("HOME", &path)
            .env("PYTHONPATH", pythonpath)
            .env("TMPDIR", &path)
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C.UTF-8")
            .current_dir(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            Duration::from_secs(5),
            BufReader::new(process.stdout.take().unwrap()).read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        Self {
            path,
            config: PathBuf::from(value["config"].as_str().unwrap()),
            peer: Uuid::parse_str(value["peer"].as_str().unwrap()).unwrap(),
            process,
        }
    }
    pub(in crate::runtime::machines) fn command(&self, profile: &Profile) -> Command {
        let configured = command(profile);
        let mut cmd = Command::new("/usr/bin/ssh");
        cmd.arg("-F").arg(&self.config).args(configured.get_args());
        cmd.env_clear()
            .env("HOME", &self.path)
            .env("TMPDIR", &self.path)
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C.UTF-8")
            .current_dir(&self.path);
        cmd
    }
    pub(in crate::runtime::machines) fn observed_directory(&self) -> String {
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(self.path.join("observed.json")).unwrap())
                .unwrap();
        value["state_dir"].as_str().unwrap().to_owned()
    }
    pub(in crate::runtime::machines) fn connect_seen(&self) -> bool {
        self.path.join("observed.json").exists()
    }
    pub(in crate::runtime::machines) async fn finish_if_used(mut self) {
        if self.path.join("observed.json").exists() {
            self.finish().await;
            return;
        }
        if self.process.try_wait().unwrap().is_none() {
            self.process.start_kill().unwrap();
            self.process.wait().await.unwrap();
        }
        std::fs::remove_dir_all(self.path).unwrap();
    }
    async fn saw_connect(&self) {
        tokio::time::timeout(Duration::from_secs(3), async {
            while !self.path.join("observed.json").exists() {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .unwrap();
    }
    pub(in crate::runtime::machines) async fn finish(mut self) {
        let result = tokio::time::timeout(Duration::from_secs(4), self.process.wait()).await;
        let successful = if result.is_err() {
            self.process.start_kill().unwrap();
            self.process.wait().await.unwrap();
            false
        } else {
            result.unwrap().unwrap().success()
        };
        std::fs::remove_dir_all(self.path).unwrap();
        assert!(successful, "private SSH contract fixture failed");
    }
}
#[tokio::test]
async fn private_real_openssh_auth_fixed_command_fragmented_hello_and_both_sequences_continue() {
    let f = Fixture::new("ok").await;
    let p = profile();
    let pool = Pool::new();
    let mut attempt = Attempt::spawn(&p, f.command(&p), pool.reserve().unwrap()).unwrap();
    let (_cancel, rx) = watch::channel(false);
    assert_eq!(attempt.handshake(rx).await.unwrap(), f.peer);
    let after_hello = pool.used();
    let mut connected = attempt.into_connected().unwrap();
    let incoming = io::read(&mut connected.io, &mut connected.decoder)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(incoming.sequence(), 2);
    assert!(matches!(incoming.control().unwrap(),Control::Ping{id} if id==f.peer));
    let pong = Control::Pong { id: f.peer };
    io::write(
        &mut connected.io,
        &mut connected.encoder,
        pong.kind(),
        connected.nonce,
        &pong.encode().unwrap(),
    )
    .await
    .unwrap();
    let incoming = io::read(&mut connected.io, &mut connected.decoder)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(incoming.sequence(), 3);
    assert!(matches!(incoming.control().unwrap(),Control::Pong{id} if id==f.peer));
    let observed: serde_json::Value =
        serde_json::from_slice(&std::fs::read(f.path.join("observed.json")).unwrap()).unwrap();
    assert_eq!(observed["state_dir"], DIRECTORY);
    assert!(!f.path.join("MUST_NOT_RUN").exists());
    // Close the pipes and let the authenticated peer send its exit status.
    // Receiving Pong only proves delivery of that frame, not peer shutdown.
    drop(connected.io);
    let natural_exit =
        match tokio::time::timeout(Duration::from_secs(5), connected.process.wait()).await {
            Ok(exit) => exit.complete && exit.error.is_none(),
            Err(_) => {
                connected.process.stop();
                connected.process.wait().await;
                false
            }
        };
    drop(connected.process);
    let after_close = pool.used();
    f.finish().await;
    assert_eq!(after_hello, (1, 0));
    assert_eq!(after_close, (0, 0));
    assert!(
        natural_exit,
        "SSH child was not reaped after closing the pipes"
    );
}
#[tokio::test]
async fn unproven_hello_nonce_capability_eof_unknown_host_and_stderr_overflow_never_become_connected()
 {
    for mode in [
        "bad-nonce",
        "unknown-capability",
        "eof",
        "unknown-host",
        "stderr-overflow",
    ] {
        let f = Fixture::new(mode).await;
        let p = profile();
        let pool = Pool::new();
        let mut attempt = Attempt::spawn(&p, f.command(&p), pool.reserve().unwrap()).unwrap();
        let (_cancel, rx) = watch::channel(false);
        let result = tokio::time::timeout(Duration::from_secs(5), attempt.handshake(rx)).await;
        let denied = matches!(result, Ok(Err(_))) && attempt.peer.is_none();
        let complete = attempt.close().await;
        drop(attempt);
        let released = pool.used() == (0, 0);
        let host_unchanged = mode != "unknown-host"
            || (!f.path.join("observed.json").exists()
                && std::fs::read(f.path.join("known_hosts"))
                    .unwrap()
                    .is_empty());
        f.finish().await;
        assert!(
            denied && complete && released && host_unchanged,
            "unproven SSH peer was accepted, exceeded deadline, or changed trust"
        );
    }
}
#[tokio::test]
async fn actual_cancel_during_hello_joins_child_and_stderr_before_budget_is_returned() {
    let f = Fixture::new("cancel").await;
    let p = profile();
    let pool = Pool::new();
    let mut attempt = Attempt::spawn(&p, f.command(&p), pool.reserve().unwrap()).unwrap();
    let (cancel, rx) = watch::channel(false);
    let (result, ()) = tokio::join!(attempt.handshake(rx), async {
        f.saw_connect().await;
        cancel.send_replace(true);
    });
    let complete = attempt.close().await;
    drop(attempt);
    let released = pool.used() == (0, 0);
    f.finish().await;
    assert_eq!(result, Err(Error::Closed));
    assert!(complete && released);
}
#[tokio::test]
async fn dropping_handshake_observer_keeps_actual_child_and_cannot_replay_partial_handshake() {
    let f = Fixture::new("cancel").await;
    let p = profile();
    let pool = Pool::new();
    let mut attempt = Attempt::spawn(&p, f.command(&p), pool.reserve().unwrap()).unwrap();
    let (_cancel, rx) = watch::channel(false);
    let mut waiting = Box::pin(attempt.handshake(rx.clone()));
    tokio::select! {biased;_ = &mut waiting => panic!("peer has not sent Hello"),_ = f.saw_connect()=>()};
    drop(waiting);
    let retained = pool.used() == (1, 1);
    let no_replay = matches!(
        tokio::time::timeout(Duration::from_millis(50), attempt.handshake(rx)).await,
        Ok(Err(Error::Conflict))
    );
    let mut close = Box::pin(attempt.close());
    let pending = tokio::time::timeout(Duration::from_millis(20), &mut close)
        .await
        .is_err();
    drop(close);
    let retained_after_cancel = pool.used() == (1, 1);
    let complete = attempt.close().await;
    drop(attempt);
    let released = tokio::time::timeout(Duration::from_secs(3), async {
        while pool.used() != (0, 0) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .is_ok();
    f.finish().await;
    assert!(
        retained && no_replay && retained_after_cancel && released && pending && complete,
        "cancelled close waiter must retain actual reaper JoinHandle"
    );
}
#[test]
fn profile_path_never_reaches_remote_command_and_ssh_modes_are_explicit() {
    let p = profile();
    let c = command(&p);
    let args: Vec<_> = c.get_args().map(|a| a.to_str().unwrap()).collect();
    assert_eq!(
        &args[args.len() - 4..],
        &["--", "fixture", "soda", "bridge"]
    );
    assert!(!args.contains(&DIRECTORY));
    for flag in [
        "BatchMode=yes",
        "StrictHostKeyChecking=yes",
        "ControlPath=none",
        "ForkAfterAuthentication=no",
        "PermitLocalCommand=no",
        "ClearAllForwardings=yes",
        "StdinNull=no",
    ] {
        assert!(args.contains(&flag));
    }
}

#[tokio::test]
async fn real_child_budget_limits_two_unproven_handshakes_and_four_proven_connections() {
    let pool = Pool::new();
    let p = profile();
    let mut connections = vec![];
    for _ in 0..2 {
        let f = Fixture::new("hold").await;
        let attempt = Attempt::spawn(&p, f.command(&p), pool.reserve().unwrap()).unwrap();
        connections.push((f, attempt));
    }
    let connect_limited = pool.reserve().is_err();
    let (_cancel, rx) = watch::channel(false);
    for (_, attempt) in &mut connections {
        attempt.handshake(rx.clone()).await.unwrap();
    }
    for _ in 0..2 {
        let f = Fixture::new("hold").await;
        let mut attempt = Attempt::spawn(&p, f.command(&p), pool.reserve().unwrap()).unwrap();
        attempt.handshake(rx.clone()).await.unwrap();
        connections.push((f, attempt));
    }
    let active_limited = pool.reserve().is_err();
    let mut all_complete = true;
    for (f, mut attempt) in connections {
        all_complete &= attempt.close().await;
        drop(attempt);
        f.finish().await;
    }
    assert!(connect_limited && active_limited && all_complete);
    assert_eq!(pool.used(), (0, 0));
}

#[tokio::test]
async fn dropping_attempt_keeps_actual_child_budget_until_background_reaper_really_finishes() {
    let f = Fixture::new("cancel").await;
    let p = profile();
    let pool = Pool::new();
    let mut attempt = Attempt::spawn(&p, f.command(&p), pool.reserve().unwrap()).unwrap();
    let (_cancel, rx) = watch::channel(false);
    let mut handshake = Box::pin(attempt.handshake(rx));
    tokio::select! {biased;_ = &mut handshake => panic!("no Hello has been sent"),_ = f.saw_connect()=>()};
    drop(handshake);
    drop(attempt);
    let held = pool.used() == (1, 1);
    let settled = tokio::time::timeout(Duration::from_secs(3), async {
        while pool.used() != (0, 0) {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .is_ok();
    f.finish().await;
    assert!(
        held && settled,
        "observer/owner drop must retain the actual child lease through reap"
    );
}
