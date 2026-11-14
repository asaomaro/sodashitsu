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
    use sodashitsu_protocol::{
        json_values::{ErrorKind, Limits, number_semantic},
        raw_json::{RawJson, Utf16String},
    };
    use std::{collections::BTreeMap, path::PathBuf};
    use tokio::time::{Duration, timeout};
    fn field<'a>(object: RawJson<'a>, name: &str) -> Option<RawJson<'a>> {
        let mut result = None;
        object
            .visit_object_fields(|k, v| {
                if k.string_matches(name) {
                    result = Some(v);
                }
            })
            .unwrap();
        result
    }
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    assert_eq!(args.len(), 4, "json_boundary_smoke FIXTURE CWD NODE SCRIPT");
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/extensions/json-values.json"
    ))
    .unwrap();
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
        for peer in data["peers"].as_array().unwrap() {
            let packet = timeout(Duration::from_secs(5), out.recv())
                .await
                .unwrap()
                .unwrap();
            let line = match decoder.decode_line(packet.item()) {
                Decoded::Request(r) => {
                    assert_eq!(decoder.bad_lines(), 0);
                    let params = r.params().unwrap();
                    if r.method().matches("compat.limit") {
                        let before = queue.stats();
                        let limits = Limits {
                            output_bytes: 256,
                            ..Limits::outbound()
                        };
                        let failure =
                            reply::success_with_limits(r.id(), field(params, "value"), limits)
                                .unwrap_err();
                        assert_eq!(failure.0, ErrorKind::OutputLimit);
                        assert_eq!(before, queue.stats());
                        assert_eq!(decoder.bad_lines(), 0);
                        reply::failure(
                            r.id(),
                            &Utf16String::from("internal"),
                            &Utf16String::from("fixture output budget"),
                        )
                        .unwrap()
                    } else {
                        assert!(r.method().matches("compat.echo"));
                        if let Some(failure) = field(params, "failure") {
                            let internal =
                                field(failure, "kind").is_some_and(|v| v.string_matches("error"));
                            let (code, message) = if internal {
                                (
                                    Utf16String::from("internal"),
                                    Utf16String::from("internal error"),
                                )
                            } else {
                                (
                                    field(failure, "code").unwrap().string_utf16(256).unwrap(),
                                    field(failure, "message")
                                        .unwrap()
                                        .string_utf16(256)
                                        .unwrap(),
                                )
                            };
                            reply::failure(r.id(), &code, &message).unwrap()
                        } else {
                            let value = field(params, "value");
                            if let Some(z) = value
                                .filter(|v| v.kind() == sodashitsu_protocol::raw_json::Kind::Object)
                                .and_then(|v| field(v, "z"))
                            {
                                assert!(number_semantic(z).unwrap().is_infinite());
                            }
                            reply::success(r.id(), value).unwrap()
                        }
                    }
                }
                Decoded::Fault(f) => {
                    assert_eq!(f.error, RequestError::InvalidJson);
                    assert_eq!(decoder.bad_lines(), 1);
                    Some(reply::bad_line(f.error).unwrap())
                }
                Decoded::Stopped => panic!("unexpected stop"),
            };
            assert_eq!(line.as_ref().map(|v| v.as_str()), peer["expected"].as_str());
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
                assert!(r.method().matches("compat.done"));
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
        "JSON boundary smoke: 2 explicit runtimes, 90 replies/notifications, budget failure, bad-line reset, LF and cleanup passed"
    );
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("JSON boundary smoke: unsupported platform");
    std::process::exit(2);
}
