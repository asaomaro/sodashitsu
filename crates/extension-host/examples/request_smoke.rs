#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    use sodashitsu_extension_host::{
        lines::LineItem,
        process::{LaunchSpec, spawn},
        request::{Decoded, RequestDecoder, RequestError},
    };
    use std::{collections::BTreeMap, path::PathBuf};
    use tokio::time::{Duration, timeout};
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    assert_eq!(args.len(), 4, "request_smoke FIXTURE CWD NODE SCRIPT");
    let specs = [
        LaunchSpec {
            program: PathBuf::from(&args[0]),
            args: vec!["requests".into()],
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
    for spec in specs {
        let mut child = spawn(spec).await.unwrap();
        let mut out = child.take_stdout().unwrap();
        let mut err = child.take_stderr().unwrap();
        let ready = timeout(Duration::from_secs(3), out.recv())
            .await
            .unwrap()
            .unwrap();
        match ready.item() {
            LineItem::Line { text, .. } => assert_eq!(
                serde_json::from_str::<serde_json::Value>(text).unwrap()["ready"],
                "requests"
            ),
            _ => panic!("no ready"),
        }
        drop(ready);
        let mut diagnostic = Vec::new();
        while !diagnostic.ends_with(b"\n") {
            let p = timeout(Duration::from_secs(3), err.recv())
                .await
                .unwrap()
                .unwrap();
            diagnostic.extend_from_slice(p.bytes());
            assert!(diagnostic.len() <= 4096);
        }
        assert_eq!(diagnostic, b"fixture diagnostic\n");
        let mut decoder = RequestDecoder::default();
        for index in 0..45 {
            let packet = timeout(Duration::from_secs(5), out.recv())
                .await
                .unwrap()
                .unwrap();
            match decoder.decode_line(packet.item()) {
                Decoded::Request(r) => {
                    assert!(matches!(index, 3 | 23));
                    assert!(r.method().matches("m"));
                    if index == 3 {
                        assert_eq!(r.id().unwrap().string().unwrap().units(), &[0xd800]);
                        assert_eq!(r.params().unwrap().as_str(), r#"{"x":1e400}"#);
                    }
                    assert_eq!(decoder.bad_lines(), 0);
                }
                Decoded::Fault(f) => {
                    let expected = match index {
                        0 => RequestError::BadUtf8,
                        2 => RequestError::TooLong,
                        _ => RequestError::InvalidJson,
                    };
                    assert_eq!(f.error, expected);
                    assert_eq!(f.stop_required, index == 43);
                    assert_eq!(
                        decoder.bad_lines(),
                        match index {
                            0..=2 => index + 1,
                            4..=22 => index - 3,
                            24..=43 => index - 23,
                            _ => panic!("unexpected fault"),
                        }
                    );
                }
                Decoded::Stopped => assert_eq!(index, 44),
            }
        }
        assert!(decoder.stopped());
        child.close_stdin();
        let report = timeout(Duration::from_secs(5), child.wait()).await.unwrap();
        assert!(report.leader_reaped);
        assert!(!report.timed_out);
        assert!(!report.group_signal_error);
        assert_eq!(report.code, Some(0));
    }
    println!(
        "request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed"
    );
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("request smoke: unsupported platform");
    std::process::exit(2);
}
