#[cfg(target_os = "linux")]
#[path = "../tests/common/mod.rs"]
mod common;

#[cfg(target_os = "linux")]
mod parent_signals {
    use nix::sys::signal::{self, SaFlags, SigAction, SigHandler, SigSet, SigmaskHow, Signal};
    pub struct Guard {
        actions: Vec<(Signal, SigAction)>,
        mask: Option<SigSet>,
    }
    impl Guard {
        pub fn altered() -> nix::Result<Self> {
            let mut guard = Self {
                actions: Vec::new(),
                mask: None,
            };
            let ignored = SigAction::new(SigHandler::SigIgn, SaFlags::empty(), SigSet::empty());
            for sig in [Signal::SIGHUP, Signal::SIGINT] {
                // SAFETY: this standalone, single-thread smoke process owns these dispositions;
                // no pointer callback is installed, and the RAII guard restores each previous action.
                let old = unsafe { signal::sigaction(sig, &ignored) }?;
                guard.actions.push((sig, old));
            }
            let mut blocked = SigSet::empty();
            blocked.add(Signal::SIGTERM);
            let mut old = SigSet::empty();
            signal::sigprocmask(SigmaskHow::SIG_BLOCK, Some(&blocked), Some(&mut old))?;
            guard.mask = Some(old);
            Ok(guard)
        }
    }
    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(mask) = &self.mask {
                let _ = signal::sigprocmask(SigmaskHow::SIG_SETMASK, Some(mask), None);
            }
            for (sig, action) in &self.actions {
                // SAFETY: restore the exact action obtained by this process before spawning.
                let _ = unsafe { signal::sigaction(*sig, action) };
            }
        }
    }
}

#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use common::*;
    use serde_json::{Value, json};
    use sodashitsu_pty::{Geometry, Pty, StartError};
    use std::path::{Path, PathBuf};
    let source = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(common::source);
    let fd_count = || std::fs::read_dir("/proc/self/fd").unwrap().count();
    let altered = parent_signals::Guard::altered()?;
    let mut pty = Pty::spawn(
        spec(
            &source,
            "metadata",
            Path::new("/tmp"),
            &["literal a;$(b)".into()],
        ),
        limits(),
    )?;
    drop(altered);
    let observed: Value = serde_json::from_slice(&line(&mut pty).await)?;
    assert_eq!(observed["tty"], json!([true, true, true]));
    for key in ["pid", "sid", "pgid", "foreground"] {
        assert_eq!(observed[key], json!(pty.pid()));
    }
    assert_eq!(observed["size"], json!([3, 12, 108, 51]));
    assert_eq!(
        observed["argvHex"],
        json!([b"literal a;$(b)"
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()])
    );
    assert!(
        observed["ignored"]
            .as_object()
            .unwrap()
            .values()
            .all(|v| v == false)
    );
    assert_eq!(observed["blocked"], json!([]));
    for (fd, target) in observed["fds"].as_object().unwrap() {
        if fd.parse::<u32>()? > 2 {
            assert!(!target.as_str().unwrap().starts_with("/dev/pts"));
        }
    }
    pty.try_write(b"\xff\0AB")?;
    let (raw, report) = finish(&mut pty, 8192).await;
    assert_eq!(raw, b"ECHO\xff\0AB");
    assert_eq!(report.code, Some(23));
    assert!(
        report.leader_reaped
            && report.io_drained
            && !report.timed_out
            && !report.group_signal_error
    );
    drop(pty);
    // Warm the runtime/signal machinery before measuring all descriptors in this isolated process.
    let baseline = fd_count();
    for _ in 0..3 {
        let mut pty = Pty::spawn(spec(&source, "resize", Path::new("/tmp"), &[]), limits())?;
        assert_eq!(line(&mut pty).await, b"READY\n");
        pty.resize(Geometry {
            cols: 17,
            rows: 5,
            pixel_width: 153,
            pixel_height: 85,
        })?;
        assert_eq!(
            serde_json::from_slice::<Value>(&line(&mut pty).await)?,
            json!([5, 17, 153, 85])
        );
        pty.try_write(b"Q")?;
        let (_, report) = finish(&mut pty, 1024).await;
        assert_eq!(report.code, Some(0));
        assert!(report.leader_reaped && report.io_drained);
        drop(pty);
        assert_eq!(fd_count(), baseline);
    }
    for _ in 0..8 {
        let mut missing = spec(&source, "resize", Path::new("/tmp"), &[]);
        missing.program = "/nonexistent-soda-pty-smoke-program".into();
        assert!(matches!(
            Pty::spawn(missing, limits()),
            Err(StartError::Io(_))
        ));
        assert_eq!(fd_count(), baseline);
    }
    println!(
        "PTY smoke: real Linux TTY/session/group, exact argv boundary, raw ff00, inherited ignored signals/mask reset, WINCH/pixel resize, exit23/0 and all-FD cleanup; no server/live/adoption integration"
    );
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("PTY adoption smoke requires Linux; this OS is not verified");
    std::process::exit(2);
}
