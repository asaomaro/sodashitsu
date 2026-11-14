#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    use sodashitsu_extension_host::{
        flow::Rate,
        lines::LineItem,
        logs::LogBuffer,
        process::{LaunchSpec, ReadLimits, SharedInput, spawn_limited},
        request::parse_request,
    };
    use std::{collections::BTreeMap, path::PathBuf};
    use tokio::time::{Duration, Instant, timeout};
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    assert_eq!(args.len(), 4, "input_smoke FIXTURE CWD NODE SCRIPT");
    let specs = [
        LaunchSpec {
            program: PathBuf::from(&args[0]),
            args: vec!["input".into()],
            cwd: PathBuf::from(&args[1]),
            env: BTreeMap::new(),
        },
        LaunchSpec {
            program: PathBuf::from(&args[2]),
            args: vec![args[3].clone()],
            cwd: PathBuf::from(&args[1]),
            env: BTreeMap::new(),
        },
    ];
    let shared = SharedInput::new();
    for (runtime_index, spec) in specs.into_iter().enumerate() {
        let flood_spec = LaunchSpec {
            program: spec.program.clone(),
            args: if runtime_index == 0 {
                vec!["flood-stdout".into()]
            } else {
                vec![args[3].clone(), "flood".into()]
            },
            cwd: spec.cwd.clone(),
            env: BTreeMap::new(),
        };
        // Only request rate is reduced to make the real timing check short.
        let limits = ReadLimits::new(
            sodashitsu_extension_host::flow::INPUT_BYTE_RATE,
            sodashitsu_extension_host::flow::STDERR_BYTE_RATE,
            Rate::new(5, 5).unwrap(),
            shared.clone(),
        );
        let mut child = spawn_limited(spec, limits).await.unwrap();
        let mut out = child.take_stdout().unwrap();
        let mut err = child.take_stderr().unwrap();
        tokio::time::sleep(Duration::from_millis(800)).await;
        let ready = timeout(Duration::from_secs(3), out.recv())
            .await
            .unwrap()
            .unwrap();
        match ready.item() {
            LineItem::Line { text, .. } => assert_eq!(
                serde_json::from_str::<serde_json::Value>(text).unwrap()["ready"],
                "input"
            ),
            _ => panic!("no ready"),
        };
        drop(ready);
        let start = Instant::now();
        child.try_send_line("go").unwrap();
        for i in 0..6 {
            let p = timeout(Duration::from_secs(3), out.recv())
                .await
                .unwrap()
                .unwrap();
            match p.item() {
                LineItem::Line { text, .. } => {
                    let r = parse_request(text).unwrap();
                    assert!(r.method().matches("m"));
                    assert_eq!(r.id().unwrap().number(), Some(f64::from(i)));
                }
                _ => panic!("bad request"),
            }
        }
        assert!(
            start.elapsed() >= Duration::from_millis(150),
            "line rate was bypassed"
        );
        child.close_stdin();
        let mut log = LogBuffer::default();
        while let Some(p) = timeout(Duration::from_secs(5), err.recv()).await.unwrap() {
            log.push(p.bytes()).unwrap();
        }
        log.finish();
        let snapshot = log.snapshot();
        let lines: Vec<_> = snapshot
            .lines
            .iter()
            .map(|s| String::from_utf16(s).unwrap())
            .collect();
        assert_eq!(lines, ["fixture diagnostic", "操", "�", "?safe?", "tail"]);
        assert_eq!(snapshot.dropped, 0);
        let report = timeout(Duration::from_secs(5), child.wait()).await.unwrap();
        assert!(report.leader_reaped);
        assert!(report.io_drained);
        assert!(!report.timed_out);
        assert!(!report.group_signal_error);
        assert_eq!(report.code, Some(0));
        let buffers = child.buffers();
        assert_eq!(buffers.stdout_bytes, 0);
        assert_eq!(buffers.stderr_bytes, 0);
        // A child producing no complete lines must remain stoppable while its
        // next read is delayed for far longer than the process cleanup deadline.
        let limits = ReadLimits::new(
            Rate::new(1, 1).unwrap(),
            sodashitsu_extension_host::flow::STDERR_BYTE_RATE,
            Rate::new(50, 100).unwrap(),
            shared.clone(),
        );
        let mut flood = spawn_limited(flood_spec, limits).await.unwrap();
        let mut output = flood.take_stdout().unwrap();
        let _stderr = flood.take_stderr().unwrap();
        let ready = timeout(Duration::from_secs(3), output.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(ready.item(), LineItem::Line { .. }));
        drop(ready);
        assert!(
            timeout(Duration::from_millis(50), output.recv())
                .await
                .is_err()
        );
        let stop_started = Instant::now();
        let report = timeout(Duration::from_secs(4), flood.stop()).await.unwrap();
        assert!(stop_started.elapsed() < Duration::from_secs(4));
        assert!(report.leader_reaped);
        assert!(!report.timed_out);
        assert!(!report.group_signal_error);
        assert_eq!(
            report.cause,
            sodashitsu_extension_host::process::Cause::StopRequested
        );
        assert!(flood.buffers().stdout_bytes <= sodashitsu_extension_host::process::OUTPUT_BYTES);
    }
    println!(
        "input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and stop during rate wait passed"
    );
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("input smoke: unsupported platform");
    std::process::exit(2);
}
