use sodashitsu_terminal::{LiveConfig, LiveSession, QueryContext, ResponseRole};
pub fn terminal(cols: usize, rows: usize) -> LiveSession {
    LiveSession::new(
        LiveConfig {
            cols,
            rows,
            ..LiveConfig::default()
        },
        QueryContext::default(),
        ResponseRole::Owner,
    )
    .unwrap()
}
pub fn draw(terminal: &mut LiveSession, lines: &[(usize, &str)], cursor: (usize, usize)) {
    let mut text = String::from("\x1b[2J");
    for (row, line) in lines {
        text.push_str(&format!("\x1b[{};1H{line}", row + 1));
    }
    text.push_str(&format!("\x1b[{};{}H", cursor.1 + 1, cursor.0 + 1));
    feed(terminal, &text);
}
pub fn feed(terminal: &mut LiveSession, text: &str) {
    for chunk in text.as_bytes().chunks(8192) {
        terminal.feed(chunk).unwrap();
    }
}

#[cfg(target_os = "linux")]
pub async fn muse_fixture(
    program: &std::path::Path,
    code: &str,
    args: Vec<std::ffi::OsString>,
) -> (sodashitsu_pty::Pty, u32) {
    use sodashitsu_pty::{Geometry, Limits, Pty, SpawnSpec};
    let mut argv = vec!["-c".into(), code.into()];
    argv.extend(args);
    let mut pty = Pty::spawn(
        SpawnSpec {
            program: program.into(),
            args: argv,
            cwd: std::env::temp_dir(),
            geometry: Geometry::default(),
            env: [
                ("SODA_PANE_SOCKET".into(), "fixture-socket".into()),
                ("SODA_PANE_ID".into(), "fixture-pane".into()),
                ("SODA_PANE_RUN_ID".into(), "fixture-run".into()),
                ("SODA_PANE_CAPABILITY".into(), "fixture-cap".into()),
            ]
            .into(),
        },
        Limits::default(),
    )
    .unwrap();
    let line = tokio::time::timeout(std::time::Duration::from_secs(3), async {
        let mut bytes = Vec::new();
        while !bytes.contains(&b'\n') {
            bytes.extend(pty.read().await.expect("fixture exited"));
        }
        bytes
    })
    .await
    .unwrap();
    let pid = std::str::from_utf8(&line).unwrap().trim().parse().unwrap();
    (pty, pid)
}

#[cfg(target_os = "linux")]
pub async fn stop_muse_fixture(pty: &mut sodashitsu_pty::Pty) {
    let mut observer = pty.exit_observer();
    pty.stop();
    let report = tokio::time::timeout(std::time::Duration::from_secs(5), observer.wait())
        .await
        .expect("fixture shutdown deadline")
        .expect("fixture shutdown report");
    assert!(report.leader_reaped && !report.timed_out);
}
