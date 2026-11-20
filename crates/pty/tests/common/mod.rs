use sodashitsu_pty::{ExitReport, Geometry, Limits, Pty, SpawnSpec};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::timeout;

pub fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pty/child.py")
}
pub fn spec(source: &Path, mode: &str, cwd: &Path, extra: &[OsString]) -> SpawnSpec {
    let mut args = vec![source.as_os_str().to_owned(), mode.into()];
    args.extend_from_slice(extra);
    SpawnSpec {
        program: "/usr/bin/python3".into(),
        args,
        cwd: cwd.into(),
        env: [
            ("TERM".into(), "xterm-256color".into()),
            ("LC_ALL".into(), "C.UTF-8".into()),
            ("SODA_PTY_MARKER".into(), "isolated-fixture".into()),
        ]
        .into(),
        geometry: Geometry {
            cols: 12,
            rows: 3,
            pixel_width: 108,
            pixel_height: 51,
        },
    }
}
pub fn limits() -> Limits {
    Limits {
        chunk_bytes: 1024,
        tracked_split_bytes: None,
        input_chunks: 2,
        output_chunks: 2,
        grace: Duration::from_millis(20),
        shutdown_timeout: Duration::from_secs(2),
    }
}
pub async fn line(pty: &mut Pty) -> Vec<u8> {
    timeout(Duration::from_secs(4), async {
        let mut bytes = Vec::new();
        while !bytes.ends_with(b"\n") {
            let chunk = pty.read().await.expect("fixture EOF before line");
            assert!(!chunk.is_empty());
            bytes.extend(chunk);
            assert!(bytes.len() < 32 * 1024);
        }
        bytes
    })
    .await
    .expect("fixture line deadline")
}
pub async fn finish(pty: &mut Pty, max_bytes: usize) -> (Vec<u8>, ExitReport) {
    let mut observer = pty.exit_observer();
    timeout(Duration::from_secs(5), async {
        let mut bytes = Vec::new();
        while let Some(chunk) = pty.read().await {
            assert!(!chunk.is_empty());
            bytes.extend(chunk);
            assert!(bytes.len() <= max_bytes, "fixture exceeded output budget");
        }
        (bytes, observer.wait().await.unwrap())
    })
    .await
    .expect("fixture finish deadline")
}
