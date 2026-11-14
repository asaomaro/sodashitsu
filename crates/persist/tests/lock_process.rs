#![cfg(all(feature = "test-support", target_os = "linux"))]
mod common;
use common::{Temp, run};
use sodashitsu_persist::{
    file::ParentDir,
    lock::{LockLease, LockOptions},
};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
};
struct Peer {
    child: Child,
    stdout: BufReader<std::process::ChildStdout>,
}
impl Peer {
    fn spawn(args: &[&std::ffi::OsStr]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_soda-persist-fixture"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self { child, stdout }
    }
    fn ready(&mut self) {
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        assert_eq!(line, "ready\n");
    }
    fn go(&mut self) {
        self.child.stdin.as_mut().unwrap().write_all(b"g").unwrap();
    }
    fn done(&mut self) {
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        assert_eq!(line, "done\n");
        assert!(self.child.wait().unwrap().success());
    }
}
impl Drop for Peer {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
#[test]
fn two_processes_preserve_every_read_modify_write() {
    let temp = Temp::new();
    std::fs::write(temp.0.join("state"), b"0").unwrap();
    let mut a = Peer::spawn(&["counter".as_ref(), temp.0.as_os_str(), "12".as_ref()]);
    let mut b = Peer::spawn(&["counter".as_ref(), temp.0.as_os_str(), "12".as_ref()]);
    a.ready();
    b.ready();
    a.go();
    b.go();
    a.done();
    b.done();
    assert_eq!(std::fs::read(temp.0.join("state")).unwrap(), b"24");
    assert_eq!(std::fs::read_dir(&temp.0).unwrap().count(), 1);
}
#[tokio::test]
async fn crashed_process_leaves_recoverable_lock() {
    let temp = Temp::new();
    let mut peer = Peer::spawn(&["hold".as_ref(), temp.0.as_os_str()]);
    peer.ready();
    assert!(temp.0.join("state.lock").exists());
    peer.child.kill().unwrap();
    peer.child.wait().unwrap();
    let root = temp.0.clone();
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        LockLease::acquire(
            ctx,
            &parent,
            Path::new("state"),
            LockOptions {
                stale_after: std::time::Duration::ZERO,
                ..LockOptions::default()
            },
        )?
        .release()
    })
    .await
    .unwrap();
    assert!(!temp.0.join("state.lock").exists());
}
