use super::*;
use crate::runtime::project_exec::tests::{TestDir, wait_for_file};
use sodashitsu_persist::operation::CancelDecision;
use std::{
    fs,
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    sync::mpsc,
};

const TIMEOUT: Duration = Duration::from_secs(5);

async fn request(project: &Path, directory: &str, script: &str) -> Request {
    let root = project.to_owned();
    let operation = OperationPool::new()
        .start(TIMEOUT, move |context| {
            Ok(workspace::project_instance(context, &root).unwrap())
        })
        .unwrap();
    let Outcome::Finished(Ok(expected)) = operation.wait().await else {
        panic!("cannot prepare fixture project");
    };
    Request {
        project: project.to_owned(),
        expected,
        directory: RelativePath::parse(directory).unwrap(),
        script: CommandText::new(script.into()).unwrap(),
        timeout: TIMEOUT,
        before_launch: None,
        before_spawn: None,
        after_collect: None,
    }
}

fn pause(request: &mut Request) -> (oneshot::Receiver<()>, mpsc::Sender<()>) {
    let (entered, wait) = oneshot::channel();
    let (release, paused) = mpsc::channel();
    request.before_spawn = Some(Box::new(move || {
        entered.send(()).unwrap();
        paused.recv_timeout(TIMEOUT).unwrap();
    }));
    (wait, release)
}

fn executor(dir: &TestDir) -> Executor {
    Executor::new("/usr/bin:/bin".into(), dir.0.clone())
}

fn assert_child_reaped(pid: i32) {
    assert_eq!(
        nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None),
        Err(nix::errno::Errno::ESRCH)
    );
}

#[tokio::test]
async fn fixed_project_uses_literal_nested_cwd_and_rejects_escapes() {
    let dir = TestDir::new();
    let exec = executor(&dir);
    let project = dir.0.join("project");
    let nested = project.join("space dir/日本語");
    fs::create_dir_all(&nested).unwrap();
    fs::create_dir(dir.0.join("outside")).unwrap();
    std::os::unix::fs::symlink(dir.0.join("outside"), project.join("link")).unwrap();
    for invalid in ["../outside", "space dir/../..", "/", ".git", "a//b"] {
        assert!(RelativePath::parse(invalid).is_err(), "{invalid}");
    }
    let wanted = fs::canonicalize(nested).unwrap();
    let outcome = exec
        .start(request(&project, "space dir/日本語", "pwd -P; exit 6").await)
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert_eq!(outcome.termination, Termination::Exited(6));
    assert_eq!(outcome.stdout.text.trim_end(), wanted.to_str().unwrap());
    let forbidden = exec
        .start(request(&project, "link", "/usr/bin/touch escaped").await)
        .unwrap()
        .wait()
        .await
        .unwrap_err();
    assert!(matches!(forbidden, Failure::Directory(_)));
    assert!(!dir.0.join("outside/escaped").exists());
}

#[tokio::test]
async fn fixed_project_rejects_replacement_before_open_and_before_spawn() {
    let dir = TestDir::new();
    let exec = executor(&dir);
    let project = dir.0.join("project");
    fs::create_dir_all(project.join("sub")).unwrap();
    let original = request(&project, "sub", "/usr/bin/touch launched").await;
    fs::rename(&project, dir.0.join("previous")).unwrap();
    fs::create_dir_all(project.join("sub")).unwrap();
    assert_eq!(
        exec.start(original).unwrap().wait().await.unwrap_err(),
        Failure::ProjectChanged
    );

    for path in [&project.join("sub"), &project] {
        let mut work = request(&project, "sub", "/usr/bin/touch launched").await;
        let (entered, release) = pause(&mut work);
        let execution = exec.start(work).unwrap();
        entered.await.unwrap();
        let retired = path.with_extension("retired");
        fs::rename(path, &retired).unwrap();
        fs::create_dir_all(project.join("sub")).unwrap();
        release.send(()).unwrap();
        assert!(matches!(
            execution.wait().await.unwrap_err(),
            Failure::Directory(_)
        ));
        assert!(!project.join("sub/launched").exists());
        assert!(!retired.join("launched").exists());
        assert!(!retired.join("sub/launched").exists());
    }
    assert_eq!(exec.workers.pool.in_flight(), 0);
}

#[tokio::test]
async fn stops_at_spawn_boundary_with_first_recorded_reason_and_releases_capacity() {
    let dir = TestDir::new();
    let exec = executor(&dir);
    for explicitly_first in [true, false] {
        let mut work = request(&dir.0, "", "/usr/bin/touch launched").await;
        work.timeout = Duration::from_millis(400);
        let (entered, release) = pause(&mut work);
        let execution = exec.start(work).unwrap();
        entered.await.unwrap();
        let cancellation = execution.owner.cancellation();
        if explicitly_first {
            assert_eq!(execution.cancel(), CancelDecision::Cancelled);
        }
        let wait = tokio::spawn(execution.wait());
        tokio::time::sleep(Duration::from_millis(470)).await;
        assert_eq!(cancellation.cancel(), CancelDecision::AlreadyCancelled);
        assert_eq!(exec.workers.pool.in_flight(), 1);
        assert!(!wait.is_finished());
        release.send(()).unwrap();
        let result = wait.await.unwrap().unwrap();
        let expected = if explicitly_first {
            Termination::Cancelled
        } else {
            Termination::TimedOut
        };
        assert_eq!(result, Completion::stopped(expected));
        assert!(!dir.0.join("launched").exists());
        assert_eq!(exec.workers.pool.in_flight(), 0);
    }
    for timeout in [Duration::ZERO, MAX_TIMEOUT + Duration::from_millis(1)] {
        let mut work = request(&dir.0, "", "exit 0").await;
        work.timeout = timeout;
        assert!(matches!(exec.start(work), Err(Failure::InvalidTimeout)));
    }
}

#[tokio::test]
async fn live_two_slot_shells_keep_ownership_on_observer_drop_and_reap_on_stop() {
    let dir = TestDir::new();
    let exec = executor(&dir);
    let a = dir.0.join("a");
    let b = dir.0.join("b");
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    let script = r#"
        printf 'partial-output'
        printf 'partial-error' >&2
        printf '%s' "$$" > pid
        /usr/bin/touch ready
        while [ ! -f release ]; do /bin/sleep .03; done
        printf 'complete'
    "#;
    let one = exec.start(request(&dir.0, "a", script).await).unwrap();
    let two = exec.start(request(&dir.0, "b", script).await).unwrap();
    wait_for_file(&a.join("ready")).await;
    wait_for_file(&b.join("ready")).await;
    let pid_a = fs::read_to_string(a.join("pid")).unwrap().parse().unwrap();
    let pid_b = fs::read_to_string(b.join("pid")).unwrap().parse().unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(80), two.settled())
            .await
            .is_err()
    );
    assert_eq!(exec.workers.pool.in_flight(), 2);
    assert!(matches!(
        exec.start(request(&dir.0, "", "exit 0").await),
        Err(Failure::Pool(PersistError {
            kind: Kind::PoolFull,
            ..
        }))
    ));
    assert_eq!(one.cancel(), CancelDecision::Cancelled);
    let result = one.wait().await.unwrap();
    assert_eq!(result.termination, Termination::Cancelled);
    assert_eq!(result.stdout.text, "partial-output");
    assert_eq!(result.stderr.text, "partial-error");
    assert_child_reaped(pid_a);
    assert_eq!(exec.workers.pool.in_flight(), 1);

    let three = exec.start(request(&dir.0, "a", "/usr/bin/rm -f ready; printf '%s' \"$$\" > owner; /usr/bin/touch owned; /bin/sleep 4; /usr/bin/touch owner_completed").await).unwrap();
    wait_for_file(&a.join("owned")).await;
    let owner_pid = fs::read_to_string(a.join("owner"))
        .unwrap()
        .parse()
        .unwrap();
    let observer = three.owner.cancellation();
    drop(three);
    let settlement = observer.settled().await;
    assert_eq!(settlement.cancel_cause, Some(CancelCause::Explicit));
    assert_child_reaped(owner_pid);
    assert!(!a.join("owner_completed").exists());

    fs::write(b.join("release"), "").unwrap();
    let result = two.wait().await.unwrap();
    assert_eq!(result.termination, Termination::Exited(0));
    assert_eq!(result.stdout.text, "partial-outputcomplete");
    assert_eq!(result.stderr.text, "partial-error");
    assert_child_reaped(pid_b);
    assert_eq!(exec.workers.pool.in_flight(), 0);
}

#[tokio::test]
async fn live_deadline_keeps_captured_output_and_reaps_child() {
    let dir = TestDir::new();
    let exec = executor(&dir);
    let mut work = request(
        &dir.0,
        "",
        r#"
        printf 'before-deadline'; printf 'error-before-deadline' >&2
        printf '%s' "$$" > pid
        while :; do /bin/sleep .03; done
    "#,
    )
    .await;
    work.timeout = Duration::from_millis(400);
    let result = exec.start(work).unwrap().wait().await.unwrap();
    assert_eq!(result.termination, Termination::TimedOut);
    assert_eq!(result.stdout.text, "before-deadline");
    assert_eq!(result.stderr.text, "error-before-deadline");
    let pid = fs::read_to_string(dir.0.join("pid"))
        .unwrap()
        .parse()
        .unwrap();
    assert_child_reaped(pid);
    assert_eq!(exec.workers.pool.in_flight(), 0);
}

#[tokio::test]
async fn deadline_reaps_direct_child_even_if_it_changed_process_groups() {
    let dir = TestDir::new();
    let exec = executor(&dir);
    let mut other_group = Command::new("/bin/cat")
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let script = format!(
        r#"
        exec /usr/bin/python3 -c '
import os, sys, time
from pathlib import Path
os.setpgid(0, {})
print("before-move-timeout", end="", flush=True)
print("moved-error", end="", file=sys.stderr, flush=True)
Path("moved").write_text(str(os.getpid()))
time.sleep(2)
Path("survived").touch()
'
    "#,
        other_group.id(),
    );
    let mut work = request(&dir.0, "", &script).await;
    work.timeout = Duration::from_secs(1);
    let result = exec.start(work).unwrap().wait().await;
    // Closing the fixture's stdin lets it exit normally only if the executor
    // did not signal the group that its direct child joined.
    assert!(other_group.wait().unwrap().success());
    let result = result.unwrap();
    let pid = fs::read_to_string(dir.0.join("moved"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(result.termination, Termination::TimedOut);
    assert_eq!(result.stdout.text, "before-move-timeout");
    assert_eq!(result.stderr.text, "moved-error");
    assert_child_reaped(pid);
    assert!(!dir.0.join("survived").exists());
    assert_eq!(exec.workers.pool.in_flight(), 0);
}

#[tokio::test]
async fn normal_exit_stops_same_group_pipe_holder_and_reuses_slot() {
    let dir = TestDir::new();
    let exec = executor(&dir);
    let mut work = request(&dir.0, "", r#"
        /bin/sh -c 'printf "%s" "$$" > holder; /usr/bin/touch holding; /bin/sleep 3; /usr/bin/touch leaked' &
        while [ ! -f holding ]; do /bin/sleep .01; done
        printf '%s' "$$"; printf 'exit-with-holder' >&2
        exit 29
    "#).await;
    work.timeout = Duration::from_secs(1);
    let result = exec.start(work).unwrap().wait().await.unwrap();
    assert_eq!(result.termination, Termination::Exited(29));
    assert_eq!(result.stderr.text, "exit-with-holder");
    assert_child_reaped(result.stdout.text.parse().unwrap());

    // The worker is the direct shell's parent. Another process owns the
    // killed background shell's eventual wait, so a zombie also proves exit.
    let holder: u32 = fs::read_to_string(dir.0.join("holder"))
        .unwrap()
        .parse()
        .unwrap();
    let stat = format!("/proc/{holder}/stat");
    tokio::time::timeout(Duration::from_millis(500), async {
        loop {
            match fs::read_to_string(&stat) {
                Ok(stat) if stat.rsplit_once(") ").unwrap().1.as_bytes()[0] == b'Z' => break,
                Ok(_) => tokio::time::sleep(Duration::from_millis(10)).await,
                Err(error) => {
                    // procfs can lose the process between opening stat and reading it.
                    assert!(
                        error.kind() == std::io::ErrorKind::NotFound
                            || error.raw_os_error() == Some(rustix::io::Errno::SRCH.raw_os_error()),
                        "could not observe the pipe holder: {error}"
                    );
                    break;
                }
            }
        }
    })
    .await
    .unwrap();
    assert!(!dir.0.join("leaked").exists());
    assert_eq!(exec.workers.pool.in_flight(), 0);
    let again = exec
        .start(request(&dir.0, "", "exit 0").await)
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert_eq!(again.termination, Termination::Exited(0));
}

#[tokio::test]
async fn accepted_stop_after_collection_keeps_both_outputs_and_matches_settlement() {
    let dir = TestDir::new();
    let exec = executor(&dir);
    let mut work = request(&dir.0, "", "printf out; printf err >&2; exit 17").await;
    let (entered, wait) = oneshot::channel();
    let (release, paused) = mpsc::channel();
    work.after_collect = Some(Box::new(move |result| {
        assert!(
            matches!(&result, Ok(completion) if completion.termination == Termination::Exited(17))
        );
        entered.send(()).unwrap();
        paused.recv_timeout(TIMEOUT).unwrap();
        result
    }));
    let execution = exec.start(work).unwrap();
    wait.await.unwrap();
    assert_eq!(execution.cancel(), CancelDecision::Cancelled);
    assert_eq!(exec.workers.pool.in_flight(), 1);
    release.send(()).unwrap();
    let result = execution.wait().await.unwrap();
    assert_eq!(result.termination, Termination::Cancelled);
    assert_eq!(result.stdout.text, "out");
    assert_eq!(result.stderr.text, "err");
    assert_eq!(exec.workers.pool.in_flight(), 0);
}

#[tokio::test]
async fn unconfirmed_child_cleanup_disables_further_starts_even_after_pool_returns() {
    let dir = TestDir::new();
    let exec = executor(&dir);
    let mut work = request(&dir.0, "", "exit 0").await;
    work.after_collect = Some(Box::new(|_| {
        Err(Failure::Process(process::Failure::Cleanup))
    }));
    let result = exec.start(work).unwrap().wait().await;
    assert_eq!(result, Err(Failure::Process(process::Failure::Cleanup)));
    assert_eq!(exec.workers.pool.in_flight(), 0);
    let again = request(&dir.0, "", "/usr/bin/touch reopened").await;
    assert!(matches!(
        exec.start(again),
        Err(Failure::CleanupUnconfirmed)
    ));
    assert!(!dir.0.join("reopened").exists());
}
