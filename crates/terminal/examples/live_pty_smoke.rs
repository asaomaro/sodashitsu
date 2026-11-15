//! Real, isolated PTY/continuous terminal integration. No existing pane is adopted.
#[cfg(target_os = "linux")]
mod linux {
    use sodashitsu_pty::{Geometry, InputError, Limits, Pty, SpawnSpec};
    use sodashitsu_terminal::{LiveConfig, LiveSession, QueryContext, ResponseRole};
    use std::{
        path::Path,
        time::{Duration, Instant},
    };
    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
    fn spawn(source: &Path, stop: bool) -> Result<Pty> {
        let mut args = vec![source.as_os_str().to_owned()];
        if stop {
            args.push("stop".into());
        }
        Ok(Pty::spawn(
            SpawnSpec {
                program: "/usr/bin/python3".into(),
                args,
                cwd: "/tmp".into(),
                env: [
                    ("TERM".into(), "xterm-256color".into()),
                    ("LC_ALL".into(), "C.UTF-8".into()),
                ]
                .into(),
                geometry: Geometry {
                    cols: 12,
                    rows: 3,
                    pixel_width: 108,
                    pixel_height: 51,
                },
            },
            Limits {
                input_chunks: 2,
                output_chunks: 2,
                grace: Duration::from_millis(20),
                shutdown_timeout: Duration::from_secs(2),
                ..Limits::default()
            },
        )?)
    }
    async fn input(pty: &Pty, bytes: &[u8]) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match pty.try_write(bytes) {
                Ok(()) => return Ok(()),
                Err(InputError::Full) if Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(1)).await
                }
                Err(error) => return Err(error.into()),
            }
        }
    }
    fn session(role: ResponseRole) -> Result<LiveSession> {
        Ok(LiveSession::new(
            LiveConfig {
                cols: 12,
                rows: 3,
                scrollback: 8,
                ..LiveConfig::default()
            },
            QueryContext::default(),
            role,
        )?)
    }
    async fn run(source: &Path) -> Result<()> {
        let mut pty = spawn(source, false)?;
        let mut observer = pty.exit_observer();
        let mut owner = session(ResponseRole::Owner)?;
        let mut replica = session(ResponseRole::Replica)?;
        let (mut resized, mut bulk) = (false, false);
        let mut bytes = 0;
        let mut replies = 0;
        loop {
            let deadline = [owner.next_deadline(), replica.next_deadline()]
                .into_iter()
                .flatten()
                .min()
                .unwrap_or_else(|| Instant::now() + Duration::from_secs(3));
            tokio::select! {
                chunk=pty.read()=>{
                    let Some(chunk)=chunk else {break;};
                    bytes+=chunk.len();assert!(bytes<=512*1024);
                    owner.feed(&chunk)?;replica.feed(&chunk)?;
                },
                _=tokio::time::sleep_until(deadline.into())=>{
                    let now=Instant::now();owner.flush_expired(now)?;replica.flush_expired(now)?;
                }
            }
            assert!(replica.take_responses().is_empty());
            for response in owner.take_responses() {
                replies += 1;
                input(&pty, response.as_bytes()).await?;
            }
            if !resized && owner.metadata().title() == "ready-resize" {
                let geometry = Geometry {
                    cols: 17,
                    rows: 5,
                    pixel_width: 153,
                    pixel_height: 85,
                };
                pty.resize(geometry)?;
                owner.resize(17, 5)?;
                replica.resize(17, 5)?;
                resized = true;
                input(&pty, b"R").await?;
            }
            if !bulk && owner.metadata().title() == "ready-bulk" {
                pty.pause();
                input(&pty, b"B").await?;
                tokio::time::sleep(Duration::from_millis(40)).await;
                assert!(
                    tokio::time::timeout(Duration::from_millis(10), observer.wait())
                        .await
                        .is_err()
                );
                pty.resume();
                bulk = true;
            }
        }
        let report = observer.wait().await?;
        assert_eq!(report.code, Some(23));
        assert!(
            report.leader_reaped
                && report.io_drained
                && !report.timed_out
                && !report.group_signal_error
        );
        assert!(resized && bulk && bytes > 256 * 1024);
        assert_eq!(replies, 3);
        assert_eq!(owner.metadata().title(), "done");
        assert_eq!(owner.view().projection()?, replica.view().projection()?);
        let text = (0..4)
            .map(|x| owner.view().active().cell(0, x).unwrap().character())
            .collect::<String>();
        assert_eq!(text, "SYNC");
        Ok(())
    }
    async fn stop_paused(source: &Path) -> Result<()> {
        let mut pty = spawn(source, true)?;
        let mut observer = pty.exit_observer();
        assert!(pty.read().await.is_some());
        pty.pause();
        pty.stop();
        let mut bytes = 0;
        while let Some(chunk) = pty.read().await {
            bytes += chunk.len();
            assert!(bytes <= 512 * 1024);
        }
        let report = observer.wait().await?;
        assert!(
            report.leader_reaped
                && report.io_drained
                && !report.timed_out
                && !report.group_signal_error
        );
        Ok(())
    }
    pub async fn main() -> Result<()> {
        let source = std::env::args_os()
            .nth(1)
            .map(std::path::PathBuf::from)
            .ok_or("expected owned fixture path")?
            .canonicalize()?;
        tokio::time::timeout(Duration::from_secs(6), run(&source)).await??;
        let descriptors = || std::fs::read_dir("/proc/self/fd").unwrap().count();
        let baseline = descriptors();
        for _ in 0..2 {
            tokio::time::timeout(Duration::from_secs(6), run(&source)).await??;
            assert_eq!(descriptors(), baseline);
        }
        tokio::time::timeout(Duration::from_secs(4), stop_paused(&source)).await??;
        assert_eq!(descriptors(), baseline);
        println!(
            "native live PTY smoke passed: Unicode/raw bytes, unique query owner, resize, backpressure/resume, idle synchronized deadline, exit/paused stop and all FD cleanup"
        );
        Ok(())
    }
}
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    linux::main().await
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("live PTY verification requires Linux");
    std::process::exit(2);
}
