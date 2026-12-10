#![cfg(target_os = "linux")]

#[test]
fn statusline_preserves_input_output_exit_and_settles_signal_or_retained_pipe() {
    let output = std::process::Command::new("/usr/bin/python3")
        .args([
            "-c",
            include_str!("fixtures/statusline_producer.py"),
            env!("CARGO_BIN_EXE_sodactl"),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
