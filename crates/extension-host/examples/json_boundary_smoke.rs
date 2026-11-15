//! Fixture dispatcher only; production scope authorization/routing comes later.
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    use sodashitsu_extension_host::{
        flow::{Enqueued, Outbox},
        lines::LineItem,
        process::{LaunchSpec, ReadLimits, SharedInput, spawn_limited},
        reply,
        request::{Decoded, RequestDecoder, RequestError},
    };
    use sodashitsu_protocol::json::{Error, Limits};
    use std::{collections::BTreeMap, path::PathBuf};
    use tokio::time::{Duration, timeout};
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    assert_eq!(args.len(), 4, "json_boundary_smoke FIXTURE CWD NODE SCRIPT");
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/process/native-rpc.json")).unwrap();
    let specs = [
        LaunchSpec {
            program: PathBuf::from(&args[0]),
            args: vec!["json-boundary".into()],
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
    for spec in specs {
        let mut child = spawn_limited(spec, ReadLimits::standard(shared.clone()))
            .await
            .unwrap();
        let mut out = child.take_stdout().unwrap();
        let mut err = child.take_stderr().unwrap();
        let ready = timeout(Duration::from_secs(3), out.recv())
            .await
            .unwrap()
            .unwrap();
        match ready.item() {
            LineItem::Line { text, .. } => assert_eq!(
                serde_json::from_str::<serde_json::Value>(text).unwrap()["ready"],
                "json-boundary"
            ),
            _ => panic!("no ready"),
        }
        drop(ready);
        child.try_send_line("go").unwrap();
        let mut decoder = RequestDecoder::default();
        let mut queue = Outbox::default();
        for peer in data["cases"].as_array().unwrap() {
            let packet = timeout(Duration::from_secs(5), out.recv())
                .await
                .unwrap()
                .unwrap();
            let line = match decoder.decode_line(packet.item()) {
                Decoded::Request(r) => {
                    assert_eq!(decoder.bad_lines(), 0);
                    let params = r.params().unwrap();
                    match r.method() {
                        "fixture.limit" => {
                            let before = queue.stats();
                            let limits = Limits {
                                output_bytes: 256,
                                ..Limits::default()
                            };
                            let failure = reply::success_with_limits(
                                r.id(),
                                params.get("value").cloned(),
                                limits,
                            )
                            .unwrap_err();
                            assert_eq!(failure, Error::OutputLimit);
                            assert_eq!(before, queue.stats());
                            assert_eq!(decoder.bad_lines(), 0);
                            reply::failure(r.id(), "internal", "fixture output byte limit").unwrap()
                        }
                        "fixture.fail" => reply::failure(
                            r.id(),
                            params["code"].as_str().unwrap(),
                            params["message"].as_str().unwrap(),
                        )
                        .unwrap(),
                        "fixture.echo" => {
                            reply::success(r.id(), params.get("value").cloned()).unwrap()
                        }
                        _ => panic!("unexpected method"),
                    }
                }
                Decoded::Fault(f) => {
                    assert_eq!(f.error, RequestError::InvalidJson);
                    assert_eq!(decoder.bad_lines(), 1);
                    Some(reply::bad_line(f.error).unwrap())
                }
                Decoded::Stopped => panic!("unexpected stop"),
            };
            assert_eq!(
                line.as_ref()
                    .map(|v| serde_json::from_str::<serde_json::Value>(v.as_str()).unwrap()),
                if peer["expected"].is_null() {
                    None
                } else {
                    Some(peer["expected"].clone())
                }
            );
            if let Some(line) = line {
                let size = line.as_str().len();
                assert_eq!(line.enqueue_required(&mut queue).unwrap(), Enqueued::Queued);
                assert_eq!(queue.stats().bytes, size + 1);
                child.try_send_line(queue.front().unwrap()).unwrap();
                queue.ack_front().unwrap();
            }
            assert_eq!(queue.stats().bytes, 0);
        }
        let done = timeout(Duration::from_secs(5), out.recv())
            .await
            .unwrap()
            .unwrap();
        match decoder.decode_line(done.item()) {
            Decoded::Request(r) => {
                assert_eq!(r.method(), "fixture.done");
                assert!(r.id().is_none());
            }
            _ => panic!("no completion"),
        }
        assert_eq!(decoder.bad_lines(), 0);
        drop(done);
        child.close_stdin();
        assert!(
            timeout(Duration::from_secs(5), out.recv())
                .await
                .unwrap()
                .is_none()
        );
        let mut diagnostic = Vec::new();
        while let Some(p) = timeout(Duration::from_secs(5), err.recv()).await.unwrap() {
            diagnostic.extend_from_slice(p.bytes());
            assert!(diagnostic.len() <= 4096);
        }
        assert_eq!(diagnostic, b"fixture diagnostic\n");
        let report = timeout(Duration::from_secs(5), child.wait()).await.unwrap();
        assert!(
            report.leader_reaped
                && report.io_drained
                && !report.timed_out
                && !report.group_signal_error
        );
        assert_eq!(report.code, Some(0));
    }
    println!(
        "JSON boundary smoke: 2 explicit runtimes, native replies/notifications, budget failure, bad-line reset, LF and cleanup passed"
    );
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("JSON boundary smoke: unsupported platform");
    std::process::exit(2);
}
