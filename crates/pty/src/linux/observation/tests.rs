use super::*;
use crate::{Geometry, Limits, SpawnSpec};
use std::{
    collections::BTreeMap,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    sync::atomic::AtomicU64,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Home(PathBuf);
impl Home {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-owned-observation-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        Self(path)
    }
    fn spec(&self, program: &str, args: &[&str]) -> SpawnSpec {
        SpawnSpec {
            program: program.into(),
            args: args.iter().map(|s| (*s).into()).collect(),
            cwd: self.0.clone(),
            env: BTreeMap::from([
                ("HOME".into(), self.0.clone().into_os_string()),
                ("PATH".into(), "/usr/bin:/bin".into()),
                ("PS1".into(), "T2_READY> ".into()),
                ("ENV".into(), "".into()),
            ]),
            geometry: Geometry {
                cols: 100,
                rows: 24,
                ..Geometry::default()
            },
        }
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
fn limits() -> Limits {
    Limits {
        grace: Duration::from_millis(10),
        ..Limits::default()
    }
}
async fn until(pty: &mut Pty, text: &str) {
    tokio::time::timeout(Duration::from_secs(4), async {
        let mut output = Vec::new();
        loop {
            let chunk = pty.read().await.expect("owned fixture output");
            output.extend(chunk);
            if output.windows(text.len()).any(|w| w == text.as_bytes()) {
                break;
            }
            assert!(output.len() < 65536);
        }
    })
    .await
    .expect("owned fixture output deadline");
}
async fn finish(pty: &mut Pty) {
    pty.stop();
    let mut observer = pty.exit_observer();
    let report = tokio::time::timeout(Duration::from_secs(4), observer.wait())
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

#[tokio::test]
async fn actual_owned_shell_has_pinned_stable_identity_without_caller_pid_or_arguments() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let mut pty = Pty::spawn(home.spec("/bin/sh", &["-i"]), limits()).unwrap();
    until(&mut pty, "T2_READY> ").await;
    let probe = pty.observation_probe();
    let first = sample(&probe);
    let mut second = sample(&probe);
    assert_eq!(first.foreground(), second.foreground());
    assert!(first.same_run_root(&second));
    assert_eq!(first.processes().len(), 1);
    assert_eq!(first.processes()[0].pid(), pty.pid());
    assert!(first.processes()[0].same_process(&second.processes()[0]));
    second
        .pin_images(Instant::now() + Duration::from_secs(1))
        .unwrap();
    let image = second.into_processes()[0].take_input_image().unwrap();
    assert!(first.processes()[0].matches_image(&image));
    assert_eq!(first.processes()[0].argv0_name(), Some("sh"));
    assert!(first.captured_at() <= Instant::now());
    finish(&mut pty).await;
    assert_eq!(probe.foreground(), Err(E::Closed));
    assert!(matches!(
        probe.sample(Instant::now() + Duration::from_secs(1)),
        Err(E::Closed)
    ));
}
#[tokio::test]
async fn actual_foreground_job_is_bound_to_owned_root_and_returns_to_shell() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let mut pty = Pty::spawn(home.spec("/bin/sh", &["-i"]), limits()).unwrap();
    until(&mut pty, "T2_READY> ").await;
    let probe = pty.observation_probe();
    let shell = sample(&probe);
    pty.try_write(b"/bin/sleep 0.3\n").unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while probe.foreground().unwrap() == shell.foreground() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    let mut child = sample(&probe);
    assert_ne!(child.foreground(), shell.foreground());
    assert!(child.same_run_root(&shell));
    assert_eq!(child.processes().len(), 1);
    assert_eq!(child.processes()[0].executable_name(), Some("sleep"));
    assert_eq!(child.processes()[0].parent_pid(), pty.pid());
    assert!(!child.processes()[0].same_process(&shell.processes()[0]));
    child
        .pin_images(Instant::now() + Duration::from_secs(1))
        .unwrap();
    let image = child.into_processes()[0].take_input_image().unwrap();
    assert!(!shell.processes()[0].matches_image(&image));
    until(&mut pty, "T2_READY> ").await;
    let returned = sample(&probe);
    assert_eq!(returned.foreground(), shell.foreground());
    assert!(returned.processes()[0].same_process(&shell.processes()[0]));
    finish(&mut pty).await;
}
#[tokio::test]
async fn same_pid_exec_changes_agent_identity_but_keeps_the_owned_root_pin() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let mut pty = Pty::spawn(home.spec("/bin/sh", &["-i"]), limits()).unwrap();
    until(&mut pty, "T2_READY> ").await;
    let probe = pty.observation_probe();
    let mut before = sample(&probe);
    before
        .pin_images(Instant::now() + Duration::from_secs(1))
        .unwrap();
    pty.try_write(b"/bin/stty -echo; exec /bin/cat\n").unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while std::fs::read_link(format!("/proc/{}/exe", pty.pid()))
            .unwrap()
            .file_name()
            .unwrap()
            != "cat"
        {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    // procfs can expose the new executable name while argv is still being
    // established. With echo disabled, this output has to come from cat.
    pty.try_write(b"CAT_IMAGE_READY\n").unwrap();
    until(&mut pty, "CAT_IMAGE_READY").await;
    let after = sample(&probe);
    let closed = AtomicBool::new(false);
    let mut budget = proc::Budget::new(Instant::now() + Duration::from_secs(1), &closed);
    assert!(matches!(
        before.processes()[0].process.check(&mut budget),
        Err(E::Changed)
    ));
    assert!(before.same_run_root(&after));
    assert_eq!(before.foreground(), after.foreground());
    assert_eq!(before.processes()[0].pid(), after.processes()[0].pid());
    assert!(!before.processes()[0].same_process(&after.processes()[0]));

    let foreground = before.foreground();
    let old_image = before.into_processes()[0].take_input_image().unwrap();
    assert!(!after.processes()[0].matches_image(&old_image));
    let receipt = pty
        .try_write_split_tracked_when(
            b"old image",
            b"\n",
            Duration::from_millis(50),
            Instant::now() + Duration::from_secs(2),
            Arc::new(crate::InputGate::default()),
            move |write| {
                if probe.foreground().ok() == Some(foreground)
                    && old_image.in_group(foreground)
                    && old_image.executable_matches()
                {
                    write.perform()
                } else {
                    Ok(None)
                }
            },
        )
        .unwrap();
    assert_eq!(receipt.wait().await, crate::InputWrite::Unwritten);
    assert!(
        tokio::time::timeout(Duration::from_millis(80), pty.read())
            .await
            .is_err()
    );
    finish(&mut pty).await;
}
#[tokio::test]
async fn unchanged_executable_path_does_not_authorize_a_new_inode() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let actor = home.0.join("actor");
    let replacement = home.0.join("replacement");
    std::fs::copy("/bin/sh", &actor).unwrap();
    std::fs::copy("/bin/bash", &replacement).unwrap();
    let mut pty = Pty::spawn(home.spec(actor.to_str().unwrap(), &["-i"]), limits()).unwrap();
    until(&mut pty, "T2_READY> ").await;
    let probe = pty.observation_probe();
    let mut observed = sample(&probe);
    observed
        .pin_images(Instant::now() + Duration::from_secs(1))
        .unwrap();
    let foreground = observed.foreground();
    let image = observed.into_processes()[0].take_input_image().unwrap();
    let exe_link = format!("/proc/{}/exe", pty.pid());
    assert_eq!(std::fs::read_link(&exe_link).unwrap(), actor);
    assert!(image.executable_matches());

    std::fs::rename(&replacement, &actor).unwrap();
    pty.try_write(b"PS1='REPLACED> '; export PS1; exec \"$HOME/actor\" --noprofile --norc -i\n")
        .unwrap();
    until(&mut pty, "REPLACED> ").await;
    tokio::time::timeout(Duration::from_secs(2), async {
        while std::fs::read_link(&exe_link).unwrap() != actor {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(probe.foreground().unwrap(), foreground);
    assert!(image.in_group(foreground));
    let original = rustix::fs::fstat(image._held_executable.as_ref()).unwrap();
    assert_eq!(original.st_nlink, 0);
    let current = rustix::fs::stat(&actor).unwrap();
    assert_ne!(
        (original.st_dev, original.st_ino),
        (current.st_dev, current.st_ino)
    );

    let gate = Arc::new(crate::InputGate::default());
    assert!(gate.prepare_with(move || {
        let image = image.clone();
        async move { image.executable_matches().then(Instant::now) }
    }));
    let received = pty
        .try_write_split_tracked_when(
            b"old actor",
            b"\n",
            Duration::from_millis(25),
            Instant::now() + Duration::from_secs(2),
            gate,
            move |write| {
                if probe.foreground().ok() == Some(foreground) {
                    write.perform()
                } else {
                    Ok(None)
                }
            },
        )
        .unwrap()
        .wait()
        .await;
    assert_eq!(received, crate::InputWrite::Unwritten);
    finish(&mut pty).await;
}

#[tokio::test]
async fn unchanged_foreground_rejects_a_live_actor_that_left_its_group() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let program = r#"
import os,signal,tty
tty.setraw(0)
if os.fork() == 0:
    def leave(*_):
        os.setpgid(0, 0)
        os.write(1,b'ACTOR_LEFT')
    signal.signal(signal.SIGUSR1,leave)
    os.write(1,b'ACTOR_READY')
    while True: signal.pause()
else:
    while True: os.write(1,os.read(0,4096))
"#;
    let mut pty = Pty::spawn(home.spec("/usr/bin/python3", &["-c", program]), limits()).unwrap();
    until(&mut pty, "ACTOR_READY").await;
    let probe = pty.observation_probe();
    let mut snapshot = sample(&probe);
    snapshot
        .pin_images(Instant::now() + Duration::from_secs(1))
        .unwrap();
    let foreground = snapshot.foreground();
    let mut actor = snapshot
        .into_processes()
        .into_iter()
        .find(|actor| actor.pid() != pty.pid())
        .unwrap();
    let image = actor.take_input_image().unwrap();
    assert!(image.in_group(foreground));
    let pid = rustix::process::Pid::from_raw(actor.pid() as i32).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::USR1).unwrap();
    until(&mut pty, "ACTOR_LEFT").await;
    assert_eq!(probe.foreground().unwrap(), foreground);

    let receipt = pty
        .try_write_split_tracked_when(
            b"left group",
            b"\n",
            Duration::from_millis(50),
            Instant::now() + Duration::from_secs(2),
            Arc::new(crate::InputGate::default()),
            move |write| {
                if probe.foreground().ok() == Some(foreground) && image.in_group(foreground) {
                    write.perform()
                } else {
                    Ok(None)
                }
            },
        )
        .unwrap()
        .wait()
        .await;
    rustix::process::kill_process(pid, rustix::process::Signal::TERM).unwrap();
    assert_eq!(receipt, crate::InputWrite::Unwritten);
    assert!(
        tokio::time::timeout(Duration::from_millis(80), pty.read())
            .await
            .is_err()
    );
    finish(&mut pty).await;
}

#[tokio::test]
async fn root_exec_then_foreground_child_uses_current_root_executable_evidence() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let mut pty = Pty::spawn(home.spec("/bin/sh", &["-i"]), limits()).unwrap();
    until(&mut pty, "T2_READY> ").await;
    let probe = pty.observation_probe();
    let initial = sample(&probe);
    pty.try_write(b"exec /bin/bash --noprofile --norc -i\n")
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while std::fs::read_link(format!("/proc/{}/exe", pty.pid()))
            .unwrap()
            .file_name()
            .unwrap()
            != "bash"
        {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    until(&mut pty, "T2_READY> ").await;
    pty.try_write(b"/bin/sleep 0.3\n").unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while probe.foreground().unwrap() == initial.foreground() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    let child = sample(&probe);
    assert!(child.same_run_root(&initial));
    assert_ne!(child.foreground(), initial.foreground());
    assert_eq!(child.processes()[0].executable_name(), Some("sleep"));
    until(&mut pty, "T2_READY> ").await;
    assert_eq!(
        sample(&probe).processes()[0].executable_name(),
        Some("bash")
    );
    finish(&mut pty).await;
}
#[tokio::test]
async fn closed_probe_cannot_adopt_a_later_unrelated_pty_or_extend_deadline() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let mut first = Pty::spawn(home.spec("/bin/sh", &["-i"]), limits()).unwrap();
    until(&mut first, "T2_READY> ").await;
    let old = first.observation_probe();
    let old_sample = sample(&old);
    finish(&mut first).await;
    let mut next = Pty::spawn(home.spec("/bin/sh", &["-i"]), limits()).unwrap();
    until(&mut next, "T2_READY> ").await;
    let probe = next.observation_probe();
    let current = sample(&probe);
    assert!(!old_sample.same_run_root(&current));
    assert!(!old_sample.processes()[0].same_process(&current.processes()[0]));
    assert!(matches!(
        old.sample(Instant::now() + Duration::from_secs(60)),
        Err(E::Closed)
    ));
    assert!(matches!(
        probe.sample(Instant::now() - Duration::from_millis(1)),
        Err(E::Deadline)
    ));
    finish(&mut next).await;
}
#[tokio::test]
async fn finite_process_tree_rejects_excess_candidates_and_owned_fixture_finishes() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let script =
        "for n in $(seq 1 40); do /bin/sleep 0.4 & done; printf 'TREE_READY\\n'; wait; read line";
    let mut pty = Pty::spawn(home.spec("/bin/sh", &["-c", script]), limits()).unwrap();
    until(&mut pty, "TREE_READY").await;
    assert!(matches!(
        pty.observation_probe()
            .sample(Instant::now() + Duration::from_secs(1)),
        Err(E::Limit)
    ));
    // All descendants are in this owned leader group; stop/reap owns their actual lifetime.
    finish(&mut pty).await;
}
async fn threaded_pane(home: &Home, threads: usize) -> Pty {
    let script = "import threading,sys,time\nthreads=[threading.Thread(target=lambda: time.sleep(30),daemon=True) for _ in range(int(sys.argv[1]))]\nfor t in threads:t.start()\nprint('THREADS_READY',flush=True)\nsys.stdin.readline()";
    let count = threads.to_string();
    let mut pty = Pty::spawn(
        home.spec("/usr/bin/python3", &["-c", script, &count]),
        limits(),
    )
    .unwrap();
    until(&mut pty, "THREADS_READY").await;
    pty
}

#[tokio::test]
async fn observation_covers_a_current_threaded_agent_group() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let mut pty = threaded_pane(&home, 95).await;
    let observed = pty
        .observation_probe()
        .sample(Instant::now() + Duration::from_secs(1));
    assert_eq!(observed.unwrap().processes().len(), 1);
    finish(&mut pty).await;
}

#[tokio::test]
async fn finite_thread_enumeration_rejects_excess_without_a_global_proc_scan() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    // The Python main thread brings the foreground total to one over the cap.
    let mut pty = threaded_pane(&home, proc::THREAD_LIMIT).await;
    assert!(matches!(
        pty.observation_probe()
            .sample(Instant::now() + Duration::from_secs(1)),
        Err(E::Limit)
    ));
    finish(&mut pty).await;
}

#[tokio::test]
async fn repeated_samples_keep_only_the_root_pin_after_results_are_dropped() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let mut pty = Pty::spawn(home.spec("/bin/sh", &["-i"]), limits()).unwrap();
    until(&mut pty, "T2_READY> ").await;
    let count = || std::fs::read_dir("/proc/self/fd").unwrap().count();
    let before = count();
    let probe = pty.observation_probe();
    for _ in 0..40 {
        drop(sample(&probe));
    }
    assert!(count() <= before + 2, "sample result descriptors leaked");
    finish(&mut pty).await;
}

#[tokio::test]
async fn finite_actual_descendant_depth_rejects_an_overlong_owned_chain() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let script = home.0.join("chain.py");
    std::fs::write(&script,"import subprocess,sys\nlevel=int(sys.argv[1])\nif level: subprocess.run(['/usr/bin/python3',__file__,str(level-1)])\nelse:\n print('DEPTH_READY',flush=True)\n sys.stdin.readline()\n").unwrap();
    let mut pty = Pty::spawn(
        home.spec("/usr/bin/python3", &[script.to_str().unwrap(), "11"]),
        limits(),
    )
    .unwrap();
    until(&mut pty, "DEPTH_READY").await;
    assert!(matches!(
        pty.observation_probe()
            .sample(Instant::now() + Duration::from_secs(1)),
        Err(E::Limit)
    ));
    finish(&mut pty).await;
}

#[tokio::test]
async fn finite_actual_argument_prefix_reads_share_one_global_byte_budget() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let script = home.0.join("bytes.py");
    std::fs::write(&script,"import subprocess,sys\nchildren=[subprocess.Popen(['/usr/bin/python3','-c','import time; time.sleep(30)','x'*4000]) for _ in range(28)]\nprint('BYTES_READY',flush=True)\nsys.stdin.readline()\n").unwrap();
    let mut pty = Pty::spawn(
        home.spec("/usr/bin/python3", &[script.to_str().unwrap()]),
        limits(),
    )
    .unwrap();
    until(&mut pty, "BYTES_READY").await;
    assert!(matches!(
        pty.observation_probe()
            .sample(Instant::now() + Duration::from_secs(1)),
        Err(E::Limit)
    ));
    finish(&mut pty).await;
}

#[test]
fn proc_stat_handles_parentheses_and_spaces_without_exposing_comm() {
    let text = format!(
        "42 (a ) b ( c) S 12 42 42 34816 42 {} 12345 0\n",
        ["0"; 13].join(" ")
    );
    let parsed = proc::Stat::parse(text.as_bytes()).unwrap();
    assert_eq!(parsed.pid, 42);
    assert_eq!(parsed.ppid, 12);
    assert_eq!(parsed.start, 12345);
    let changed = proc::Stat::parse(text.replace("12345", "12346").as_bytes()).unwrap();
    assert!(parsed != changed);
    assert!(proc::Stat::parse(b"42 (bad) Z 1 1 1 1 1").is_err());
    assert!(proc::Stat::parse(b"not a proc stat").is_err());
}

#[tokio::test]
async fn owned_foreground_working_directory_tracks_the_shell_and_its_live_job() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let shell_directory = home.0.join("shell worktree");
    let job_directory = home.0.join("job worktree");
    std::fs::create_dir(&shell_directory).unwrap();
    std::fs::create_dir(&job_directory).unwrap();
    let mut pty = Pty::spawn(home.spec("/bin/sh", &["-i"]), limits()).unwrap();
    until(&mut pty, "T2_READY> ").await;
    let probe = pty.observation_probe();
    let directory = || probe.working_directory(Instant::now() + Duration::from_secs(1));
    assert_eq!(directory().unwrap(), home.0);
    assert_eq!(probe.working_directory(Instant::now()), Err(E::Deadline));

    pty.try_write(b"cd 'shell worktree' && printf 'CWD_%s\\n' CHANGED\n")
        .unwrap();
    until(&mut pty, "CWD_CHANGED").await;
    assert_eq!(directory().unwrap(), shell_directory);
    let shell = probe.foreground().unwrap();

    pty.try_write(
        b"/bin/sh -c \"cd '../job worktree' && printf 'JOB_%s\\n' READY && read answer\"\n",
    )
    .unwrap();
    until(&mut pty, "JOB_READY").await;
    assert_ne!(probe.foreground().unwrap(), shell);
    assert_eq!(directory().unwrap(), job_directory);
    pty.try_write(b"done\n").unwrap();
    until(&mut pty, "T2_READY> ").await;
    assert_eq!(probe.foreground().unwrap(), shell);
    assert_eq!(directory().unwrap(), shell_directory);

    let literal_suffix = home.0.join("visible (deleted)");
    std::fs::create_dir(&literal_suffix).unwrap();
    pty.try_write(b"cd '../visible (deleted)' && printf 'LITERAL_%s\n' READY\n")
        .unwrap();
    until(&mut pty, "LITERAL_READY").await;
    assert_eq!(directory().unwrap(), literal_suffix);
    std::fs::remove_dir(&literal_suffix).unwrap();
    assert_eq!(directory(), Err(E::Unavailable));

    finish(&mut pty).await;
    assert_eq!(directory(), Err(E::Closed));
}

#[tokio::test]
async fn report_root_evidence_requires_its_cached_owned_birth_and_live_terminal() {
    let _serial = super::super::SERIAL.lock().await;
    let home = Home::new();
    let mut pty = Pty::spawn(home.spec("/bin/sh", &["-i"]), limits()).unwrap();
    until(&mut pty, "T2_READY> ").await;
    let probe = pty.observation_probe();
    let observed = reporter_ancestry(pty.pid(), Instant::now() + Duration::from_secs(1))
        .unwrap()
        .remove(0);
    // Capturing an authenticated process does not initialize the owned PTY proof.
    assert_eq!(
        probe.cached_report_root_status(&observed),
        Err(E::Unavailable)
    );
    probe
        .resource_root_identity(Instant::now() + Duration::from_secs(1))
        .unwrap();
    assert_eq!(probe.cached_report_root_status(&observed), Ok(Some(true)));
    // This is report evidence only; the ordinary root shell never becomes a job.
    assert!(!probe.has_foreground_job(pty.pid()));
    assert_eq!(probe.foreground_job_matches(pty.pid()), Ok(false));
    let mut other = Pty::spawn(home.spec("/bin/sh", &["-i"]), limits()).unwrap();
    until(&mut other, "T2_READY> ").await;
    assert_eq!(
        other
            .observation_probe()
            .cached_report_root_status(&observed),
        Ok(None)
    );
    finish(&mut other).await;
    finish(&mut pty).await;
    assert_eq!(probe.cached_report_root_status(&observed), Err(E::Closed));
}
