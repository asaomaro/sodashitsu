#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    use sodashitsu_extension_host::{
        flow::{Delivery, Enqueued, Outbox},
        lines::LineItem,
        process::{Cause, LaunchSpec, SendError, spawn},
    };
    use std::{collections::BTreeMap, path::PathBuf};
    use tokio::time::{Duration, timeout};
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    assert_eq!(args.len(), 4, "flow_smoke FIXTURE CWD NODE SCRIPT");
    let native = PathBuf::from(&args[0]);
    let cwd = PathBuf::from(&args[1]);
    let node = PathBuf::from(&args[2]);
    let specs = [
        LaunchSpec {
            program: native,
            args: vec!["echo".into()],
            cwd: cwd.clone(),
            env: BTreeMap::new(),
        },
        LaunchSpec {
            program: node,
            args: vec![args[3].clone()],
            cwd,
            env: BTreeMap::new(),
        },
    ];
    for spec in specs {
        let mut child = spawn(spec).await.unwrap();
        let mut out = child.take_stdout().unwrap();
        let mut err = child.take_stderr().unwrap();
        let ready = timeout(Duration::from_secs(2), out.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(ready.item(), LineItem::Line { .. }));
        drop(ready);
        let mut diagnostic = Vec::new();
        while !diagnostic.ends_with(b"\n") {
            let p = timeout(Duration::from_secs(2), err.recv())
                .await
                .unwrap()
                .unwrap();
            diagnostic.extend_from_slice(p.bytes());
            assert!(diagnostic.len() <= 4096);
        }
        assert!(diagnostic.ends_with(b"diagnostic\n"));
        let mut queue = Outbox::default();
        for i in 0..600 {
            assert_eq!(
                queue
                    .enqueue(
                        format!("{{\"type\":\"display.closed\",\"n\":{i}}}"),
                        Delivery::Droppable
                    )
                    .unwrap(),
                Enqueued::Queued
            );
        }
        let mut expected = Vec::new();
        let mut received = Vec::new();
        // Keep front ownership on Full; read responses to let the child and pipe progress.
        while let Some(front) = queue.front() {
            match child.try_send_line(front) {
                Ok(()) => {
                    expected.push(front.to_owned());
                    queue.ack_front();
                }
                Err(SendError::Full) => {
                    let p = timeout(Duration::from_secs(3), out.recv())
                        .await
                        .unwrap()
                        .unwrap();
                    match p.item() {
                        LineItem::Line { text, .. } => received.push(text.clone()),
                        _ => panic!("bad echo"),
                    }
                }
                Err(error) => panic!("send failed: {error:?}"),
            }
        }
        child.close_stdin();
        while received.len() < expected.len() {
            let p = timeout(Duration::from_secs(3), out.recv())
                .await
                .unwrap()
                .unwrap();
            match p.item() {
                LineItem::Line { text, .. } => received.push(text.clone()),
                _ => panic!("bad echo"),
            }
        }
        assert_eq!(received, expected);
        let mut events = 0;
        let mut dropped = 0;
        for text in &received {
            let v: serde_json::Value = serde_json::from_str(text).unwrap();
            if v["type"] == "ext.dropped" {
                dropped += v["count"].as_u64().unwrap();
            } else {
                events += 1;
            }
        }
        assert_eq!(events + dropped, 600);
        assert_eq!(dropped, 88);
        let report = timeout(Duration::from_secs(4), child.wait()).await.unwrap();
        assert_eq!(report.cause, Cause::Exited);
        assert_eq!(report.code, Some(0));
        assert!(report.leader_reaped);
        assert!(!report.timed_out);
        assert!(!report.group_signal_error);
    }
    println!(
        "flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed"
    );
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("flow smoke: unsupported platform");
    std::process::exit(2);
}
