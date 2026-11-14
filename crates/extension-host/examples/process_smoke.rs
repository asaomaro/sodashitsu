#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    use sodashitsu_extension_host::{
        lines::LineItem,
        process::{Cause, LaunchSpec, spawn},
    };
    use std::{collections::BTreeMap, path::PathBuf};
    use tokio::time::{Duration, timeout};
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    assert!(args.len() >= 2, "process_smoke FIXTURE CWD [NODE SCRIPT]");
    let native = PathBuf::from(&args[0]);
    let cwd = PathBuf::from(&args[1]);
    let mut specs = vec![LaunchSpec {
        program: native,
        args: vec!["echo".into()],
        cwd: cwd.clone(),
        env: BTreeMap::new(),
    }];
    if args.len() == 4 {
        specs.push(LaunchSpec {
            program: PathBuf::from(&args[2]),
            args: vec![args[3].clone()],
            cwd,
            env: BTreeMap::new(),
        });
    }
    let runtime_count = specs.len();
    for spec in specs {
        let mut p = spawn(spec).await.unwrap();
        let mut out = p.take_stdout().unwrap();
        let mut err = p.take_stderr().unwrap();
        let ready = timeout(Duration::from_secs(2), out.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(ready.item(), LineItem::Line { .. }));
        drop(ready);
        let mut diagnostic = Vec::new();
        while !diagnostic.ends_with(b"\n") {
            let packet = timeout(Duration::from_secs(2), err.recv())
                .await
                .unwrap()
                .unwrap();
            diagnostic.extend_from_slice(packet.bytes());
            assert!(diagnostic.len() <= 4096);
        }
        assert!(diagnostic.ends_with(b"diagnostic\n"));
        let text = "{\"echo\":\"操舵室\"}";
        p.try_send_line(text).unwrap();
        let echo = timeout(Duration::from_secs(2), out.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(echo.item(),LineItem::Line{text:t,..} if t==text));
        drop(echo);
        p.close_stdin();
        let report = timeout(Duration::from_secs(4), p.wait()).await.unwrap();
        assert_eq!(report.cause, Cause::Exited);
        assert_eq!(report.code, Some(0));
        assert!(report.leader_reaped);
        assert!(!report.group_signal_error);
        assert!(!report.timed_out);
    }
    println!(
        "process smoke: {runtime_count} explicit runtimes, UTF-8, stderr and EOF cleanup passed"
    );
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("process smoke: unsupported platform");
    std::process::exit(2);
}
