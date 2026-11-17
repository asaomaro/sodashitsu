use serde_json::{Value, json};
use sodashitsu_extension_sdk::{CallOptions, ErrorKind, Options, Session};
use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll, Waker},
    time::Duration,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf};
use tokio::time::timeout;

type PeerReader = BufReader<ReadHalf<DuplexStream>>;
type PeerWriter = WriteHalf<DuplexStream>;
fn hello() -> Value {
    json!({"type":"ext.hello","v":1,"runId":"9909396f-0463-4099-82af-95ac6815ec65",
      "extension":{"id":"test","scope":"user"},"allow":[],"onUnresponsive":"pass",
      "methods":["ext.features","ext.panes"],"events":["ext.hello","ext.result","ext.error","ext.dropped","ext.panes"],
      "display":{"features":[],"scriptEnabled":false,"limits":{}},
      "limits":{"lineBytes":4194304,"requestsPerSec":50,"inputBytesPerSec":2097152,"outQueueLines":512,"displays":16,"displayBytes":8388608}})
}
async fn send(writer: &mut PeerWriter, value: Value) {
    let mut wire = serde_json::to_vec(&value).unwrap();
    wire.push(b'\n');
    writer.write_all(&wire).await.unwrap();
}
async fn request(reader: &mut PeerReader) -> Value {
    let mut line = String::new();
    assert!(
        timeout(Duration::from_secs(2), reader.read_line(&mut line))
            .await
            .unwrap()
            .unwrap()
            > 0
    );
    serde_json::from_str(&line).unwrap()
}
async fn connected(capacity: usize) -> (Session, PeerReader, PeerWriter) {
    let (sdk, peer) = tokio::io::duplex(capacity);
    let (r, w) = tokio::io::split(sdk);
    let (pr, mut pw) = tokio::io::split(peer);
    let hello = tokio::spawn(async move {
        send(&mut pw, hello()).await;
        pw
    });
    let session = Session::connect(r, w, Options::default()).await.unwrap();
    let pw = hello.await.unwrap();
    (session, BufReader::new(pr), pw)
}
fn poll_once<F: Future>(future: Pin<&mut F>) -> Poll<F::Output> {
    future.poll(&mut Context::from_waker(Waker::noop()))
}
async fn barrier(session: &mut Session, writer: &mut PeerWriter) {
    send(
        writer,
        json!({"type":"ext.error","code":"barrier","message":"private"}),
    )
    .await;
    assert_eq!(
        timeout(Duration::from_secs(2), session.next_event())
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .kind(),
        "ext.error"
    );
}
#[tokio::test]
async fn concurrent_calls_correlate_out_of_order_and_preserve_missing_null() {
    let (session, mut reader, mut writer) = connected(16384).await;
    let client = session.client();
    let other = client.clone();
    let a = tokio::spawn(async move {
        client
            .call("ext.features", None, CallOptions::default())
            .await
    });
    let b = tokio::spawn(async move {
        other
            .call("ext.panes", Some(json!({})), CallOptions::default())
            .await
    });
    let first = request(&mut reader).await;
    let second = request(&mut reader).await;
    assert_ne!(first["id"], second["id"]);
    for request in [second, first] {
        let mut response = json!({"type":"ext.result","id":request["id"],"ok":true});
        if request["method"] == "ext.panes" {
            response["result"] = Value::Null;
        }
        send(&mut writer, response).await;
    }
    assert_eq!(a.await.unwrap().unwrap(), None);
    assert_eq!(b.await.unwrap().unwrap(), Some(Value::Null));
    assert!(session.close().await.unwrap().transport_closed);
}
#[tokio::test]
async fn unpolled_ready_responses_keep_all_eight_admission_slots() {
    let (mut session, mut reader, mut writer) = connected(16384).await;
    let client = session.client();
    let mut calls = Vec::new();
    for _ in 0..8 {
        let mut future = Box::pin(client.call("ext.features", None, CallOptions::default()));
        assert!(poll_once(future.as_mut()).is_pending());
        let request = request(&mut reader).await;
        send(
            &mut writer,
            json!({"type":"ext.result","id":request["id"],"ok":true,"result":{"private":true}}),
        )
        .await;
        barrier(&mut session, &mut writer).await;
        calls.push(future);
    }
    assert_eq!(
        client
            .call("ext.panes", None, CallOptions::default())
            .await
            .unwrap_err()
            .kind(),
        ErrorKind::Busy
    );
    calls.remove(0).await.unwrap();
    let mut accepted = Box::pin(client.call("ext.panes", None, CallOptions::default()));
    assert!(poll_once(accepted.as_mut()).is_pending());
    let request = request(&mut reader).await;
    send(
        &mut writer,
        json!({"type":"ext.result","id":request["id"],"ok":true}),
    )
    .await;
    assert_eq!(accepted.await.unwrap(), None);
    drop(calls);
    session.close().await.unwrap();
}
#[tokio::test]
async fn sent_timeouts_keep_tombstones_and_late_replies_do_not_mix_calls() {
    let (mut session, mut reader, mut writer) = connected(16384).await;
    let client = session.client();
    let worker = client.clone();
    let call = tokio::spawn(async move {
        worker
            .call(
                "ext.features",
                None,
                CallOptions {
                    timeout: Duration::from_millis(30),
                },
            )
            .await
    });
    let first = request(&mut reader).await;
    assert_eq!(
        call.await.unwrap().unwrap_err().kind(),
        ErrorKind::OutcomeUnknown
    );
    let worker = client.clone();
    let call =
        tokio::spawn(async move { worker.call("ext.panes", None, CallOptions::default()).await });
    let second = request(&mut reader).await;
    send(
        &mut writer,
        json!({"type":"ext.result","id":first["id"],"ok":true,"result":"old"}),
    )
    .await;
    barrier(&mut session, &mut writer).await;
    assert!(!call.is_finished());
    send(
        &mut writer,
        json!({"type":"ext.result","id":second["id"],"ok":true,"result":"new"}),
    )
    .await;
    assert_eq!(call.await.unwrap().unwrap(), Some(json!("new")));
    session.close().await.unwrap();
}
#[tokio::test]
async fn dropped_sent_future_keeps_slot_until_late_reply_or_eof() {
    let (mut session, mut reader, mut writer) = connected(16384).await;
    let client = session.client();
    for _ in 0..8 {
        let mut call = Box::pin(client.call("ext.features", None, CallOptions::default()));
        assert!(poll_once(call.as_mut()).is_pending());
        request(&mut reader).await;
        drop(call);
    }
    barrier(&mut session, &mut writer).await;
    assert_eq!(
        client
            .call("ext.panes", None, CallOptions::default())
            .await
            .unwrap_err()
            .kind(),
        ErrorKind::Busy
    );
    drop(reader);
    drop(writer);
    let report = timeout(Duration::from_secs(2), session.closed())
        .await
        .unwrap();
    assert!(report.transport_closed);
    assert_eq!(report.unresolved, Some(8));
    assert!(session.next_event().await.unwrap().is_none());
}
#[tokio::test]
async fn pane_events_coalesce_and_required_events_overflow_explicitly_after_drain() {
    let (mut session, _reader, mut writer) = connected(65536).await;
    for n in 0..100 {
        send(&mut writer, json!({"type":"ext.panes","panes":[n]})).await;
    }
    send(
        &mut writer,
        json!({"type":"ext.error","code":"barrier","message":"private"}),
    )
    .await;
    // Wait until the ordered barrier has been parsed without consuming pane snapshots.
    // A result for a normal call synchronizes the event producer instead of sleeping.
    let client = session.client();
    let mut call = Box::pin(client.call("ext.features", None, CallOptions::default()));
    assert!(poll_once(call.as_mut()).is_pending());
    let mut reader = _reader;
    let req = request(&mut reader).await;
    send(
        &mut writer,
        json!({"type":"ext.result","id":req["id"],"ok":true}),
    )
    .await;
    call.await.unwrap();
    let event = session.next_event().await.unwrap().unwrap();
    assert_eq!(event.value()["panes"], json!([99]));
    assert_eq!(
        session.next_event().await.unwrap().unwrap().kind(),
        "ext.error"
    );
    for n in 0..33 {
        send(
            &mut writer,
            json!({"type":"ext.error","code":"diagnostic","message":n.to_string()}),
        )
        .await;
    }
    let report = timeout(Duration::from_secs(2), session.closed())
        .await
        .unwrap();
    assert_eq!(report.reason, Some(ErrorKind::ObservationLimit));
    for _ in 0..32 {
        assert_eq!(
            session.next_event().await.unwrap().unwrap().kind(),
            "ext.error"
        );
    }
    assert_eq!(
        session.next_event().await.unwrap_err().kind(),
        ErrorKind::ObservationLimit
    );
    assert!(session.next_event().await.unwrap().is_none());
}
#[tokio::test]
async fn unknown_or_duplicate_response_is_terminal_and_never_matches_another_call() {
    for duplicate in [false, true] {
        let (mut session, mut reader, mut writer) = connected(16384).await;
        let client = session.client();
        let task = tokio::spawn(async move {
            client
                .call("ext.features", None, CallOptions::default())
                .await
        });
        let req = request(&mut reader).await;
        let response = json!({"type":"ext.result","id":req["id"],"ok":true});
        if duplicate {
            send(&mut writer, response.clone()).await;
            assert!(task.await.unwrap().is_ok());
        } else {
            task.abort();
        }
        let response = if duplicate {
            response
        } else {
            json!({"type":"ext.result","id":"2a91c3e8-012c-4455-971d-f5102e7469f8","ok":true})
        };
        send(&mut writer, response).await;
        assert_eq!(
            timeout(Duration::from_secs(2), session.closed())
                .await
                .unwrap()
                .reason,
            Some(ErrorKind::Protocol)
        );
        assert_eq!(
            session.next_event().await.unwrap_err().kind(),
            ErrorKind::Protocol
        );
        assert!(session.next_event().await.unwrap().is_none());
    }
}
#[tokio::test]
async fn eof_partial_tail_fault_and_hello_order_are_strict() {
    for payload in [
        b"{}".as_slice(),
        b"{\"type\":\"ext.error\",\"code\":\"x\",\"message\":\"y\"}\n",
    ] {
        let (sdk, mut peer) = tokio::io::duplex(4096);
        let (r, w) = tokio::io::split(sdk);
        peer.write_all(payload).await.unwrap();
        peer.shutdown().await.unwrap();
        let error = Session::connect(r, w, Options::default())
            .await
            .unwrap_err();
        assert_eq!(
            error.kind(),
            if payload == b"{}" {
                ErrorKind::Truncated
            } else {
                ErrorKind::Protocol
            }
        );
    }
    let (session, _reader, mut writer) = connected(16384).await;
    send(&mut writer, hello()).await;
    assert_eq!(
        timeout(Duration::from_secs(2), session.closed())
            .await
            .unwrap()
            .reason,
        Some(ErrorKind::Protocol)
    );
}
#[tokio::test]
async fn close_drops_actual_io_and_wakes_pending_event_readers() {
    let (mut session, mut reader, mut writer) = connected(16384).await;
    let wait = tokio::spawn(async move { session.next_event().await });
    writer.shutdown().await.unwrap();
    // Peer half-close is actual EOF while keeping its reader open.
    assert!(
        timeout(Duration::from_secs(2), wait)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .is_none()
    );
    let mut bytes = Vec::new();
    use tokio::io::AsyncReadExt;
    assert_eq!(
        timeout(Duration::from_secs(2), reader.read_to_end(&mut bytes))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    let (session, mut reader, _writer) = connected(16384).await;
    let client = session.client();
    let report = session.close().await.unwrap();
    assert!(report.transport_closed);
    assert_eq!(
        timeout(Duration::from_secs(2), reader.read_to_end(&mut bytes))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    assert_eq!(
        client
            .call("ext.panes", None, CallOptions::default())
            .await
            .unwrap_err()
            .kind(),
        ErrorKind::ClosedBeforeSend
    );
}

#[tokio::test]
async fn blocked_partial_writer_keeps_read_and_deadlines_live_and_discards_queued_cancel() {
    use tokio::io::AsyncReadExt;
    let (mut session, mut reader, mut writer) = connected(1024).await;
    let client = session.client();
    let c = client.clone();
    let first = tokio::spawn(async move {
        c.call(
            "first",
            Some(json!({"text":"x".repeat(65536)})),
            CallOptions {
                timeout: Duration::from_millis(150),
            },
        )
        .await
    });
    let mut prefix = [0; 1];
    reader.read_exact(&mut prefix).await.unwrap();
    assert_eq!(prefix[0], b'{');
    barrier(&mut session, &mut writer).await;
    let second = client
        .call(
            "queued-timeout",
            None,
            CallOptions {
                timeout: Duration::from_millis(20),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(second.kind(), ErrorKind::TimedOutBeforeSend);
    assert_eq!(
        first.await.unwrap().unwrap_err().kind(),
        ErrorKind::OutcomeUnknown
    );
    let mut cancelled = Box::pin(client.call("queued-cancel", None, CallOptions::default()));
    assert!(poll_once(cancelled.as_mut()).is_pending());
    drop(cancelled);
    barrier(&mut session, &mut writer).await;
    let mut rest = String::new();
    timeout(Duration::from_secs(2), reader.read_line(&mut rest))
        .await
        .unwrap()
        .unwrap();
    let first: Value = serde_json::from_str(&format!("{{{rest}")).unwrap();
    assert_eq!(first["method"], "first");
    send(
        &mut writer,
        json!({"type":"ext.result","id":first["id"],"ok":true}),
    )
    .await;
    let c = client.clone();
    let next = tokio::spawn(async move { c.call("after", None, CallOptions::default()).await });
    let next_request = request(&mut reader).await;
    assert_eq!(next_request["method"], "after");
    send(
        &mut writer,
        json!({"type":"ext.result","id":next_request["id"],"ok":true}),
    )
    .await;
    next.await.unwrap().unwrap();
    session.close().await.unwrap();
}

#[tokio::test]
async fn handshake_timeout_or_cancel_releases_actual_transport() {
    use tokio::io::AsyncReadExt;
    let (sdk, mut peer) = tokio::io::duplex(1024);
    let (r, w) = tokio::io::split(sdk);
    assert_eq!(
        Session::connect(
            r,
            w,
            Options {
                handshake_timeout: Duration::from_millis(10)
            }
        )
        .await
        .unwrap_err()
        .kind(),
        ErrorKind::TimedOutBeforeSend
    );
    let mut byte = [0; 1];
    assert_eq!(
        timeout(Duration::from_secs(2), peer.read(&mut byte))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    let (sdk, mut peer) = tokio::io::duplex(1024);
    let (r, w) = tokio::io::split(sdk);
    let mut connect = Box::pin(Session::connect(r, w, Options::default()));
    assert!(poll_once(connect.as_mut()).is_pending());
    drop(connect);
    assert_eq!(
        timeout(Duration::from_secs(2), peer.read(&mut byte))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn encoded_bytes_are_bounded_even_when_request_slots_are_available() {
    use tokio::io::AsyncReadExt;
    let (session, mut reader, _writer) = connected(1024).await;
    let client = session.client();
    let params = json!({"text":"x".repeat(3*1024*1024)});
    let mut first = Box::pin(client.call("large", Some(params.clone()), CallOptions::default()));
    assert!(poll_once(first.as_mut()).is_pending());
    let mut byte = [0; 1];
    reader.read_exact(&mut byte).await.unwrap();
    let mut second = Box::pin(client.call("large", Some(params.clone()), CallOptions::default()));
    assert!(poll_once(second.as_mut()).is_pending());
    assert_eq!(
        client
            .call("large", Some(params), CallOptions::default())
            .await
            .unwrap_err()
            .kind(),
        ErrorKind::Busy
    );
    let report = session.close().await.unwrap();
    assert!(report.transport_closed);
    assert_eq!(first.await.unwrap_err().kind(), ErrorKind::OutcomeUnknown);
    assert_eq!(
        second.await.unwrap_err().kind(),
        ErrorKind::ClosedBeforeSend
    );
}

#[tokio::test]
async fn large_pane_coalescing_releases_reader_budget_but_required_event_bytes_overflow() {
    let (mut session, mut reader, mut writer) = connected(65536).await;
    let client = session.client();
    for n in 0..2 {
        send(
            &mut writer,
            json!({"type":"ext.panes","panes":[n,"x".repeat(5*1024*1024)]}),
        )
        .await;
    }
    let c = client.clone();
    let call =
        tokio::spawn(async move { c.call("ext.features", None, CallOptions::default()).await });
    let req = request(&mut reader).await;
    send(
        &mut writer,
        json!({"type":"ext.result","id":req["id"],"ok":true}),
    )
    .await;
    call.await.unwrap().unwrap();
    assert_eq!(
        session.next_event().await.unwrap().unwrap().value()["panes"][0],
        1
    );
    send(
        &mut writer,
        json!({"type":"ext.error","code":"large","message":"x".repeat(5*1024*1024)}),
    )
    .await;
    send(
        &mut writer,
        json!({"type":"ext.error","code":"large","message":"x".repeat(4*1024*1024)}),
    )
    .await;
    assert_eq!(
        timeout(Duration::from_secs(2), session.closed())
            .await
            .unwrap()
            .reason,
        Some(ErrorKind::ObservationLimit)
    );
    assert_eq!(
        session.next_event().await.unwrap().unwrap().kind(),
        "ext.error"
    );
    assert_eq!(
        session.next_event().await.unwrap_err().kind(),
        ErrorKind::ObservationLimit
    );
}

struct PanicWriter(std::sync::Arc<std::sync::atomic::AtomicBool>);
impl Drop for PanicWriter {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}
impl tokio::io::AsyncWrite for PanicWriter {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        _: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        panic!("injected writer panic")
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
#[tokio::test]
async fn panicking_io_owner_triggers_cleanup_and_publishes_closed_after_actual_drop() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use tokio::io::AsyncReadExt;
    let dropped = Arc::new(AtomicBool::new(false));
    let (sdk, peer) = tokio::io::duplex(16384);
    let (reader, _unused) = tokio::io::split(sdk);
    drop(_unused);
    let (mut peer_reader, mut writer) = tokio::io::split(peer);
    send(&mut writer, hello()).await;
    let session = Session::connect(reader, PanicWriter(dropped.clone()), Options::default())
        .await
        .unwrap();
    let error = session
        .client()
        .call("ext.features", None, CallOptions::default())
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::OutcomeUnknown);
    let report = timeout(Duration::from_secs(2), session.closed())
        .await
        .unwrap();
    assert_eq!(report.reason, Some(ErrorKind::Internal));
    assert!(dropped.load(Ordering::Acquire));
    let mut byte = [0; 1];
    assert_eq!(
        timeout(Duration::from_secs(2), peer_reader.read(&mut byte))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn artifact_calls_use_current_transport_and_unknown_open_is_not_replayed() {
    use sodashitsu_extension_sdk::artifact::Open;
    let (session, mut reader, mut writer) = connected(16384).await;
    let request_value = json!({"pane_id":"9909396f-0463-4099-82af-95ac6815ec65","instance_id":"9909396f-0463-4099-82af-95ac6815ec66","path":"report.html","kind":"html","stamp":{"size":"7","device":"18446744073709551615","inode":"18446744073709551615","modified_seconds":"-1","modified_nanos":999999999}});
    let open = Open::from_value(request_value.clone()).unwrap();
    let client = session.client();
    let job =
        tokio::spawn(async move { client.artifact_open(&open, CallOptions::default()).await });
    let wire = request(&mut reader).await;
    assert_eq!(wire["method"], "artifact.open");
    assert_eq!(wire["params"], request_value);
    let token = "a".repeat(64);
    send(&mut writer,json!({"type":"ext.result","id":wire["id"],"ok":true,"result":{"token":token,"path":format!("/display-artifacts/{token}"),"expires_in_ms":900000}})).await;
    let reference = job.await.unwrap().unwrap();
    let client = session.client();
    let close = tokio::spawn(async move {
        client
            .artifact_close(&reference, CallOptions::default())
            .await
    });
    let wire = request(&mut reader).await;
    assert_eq!(wire["method"], "artifact.close");
    assert_eq!(wire["params"], json!({"token":token}));
    send(
        &mut writer,
        json!({"type":"ext.result","id":wire["id"],"ok":true,"result":{}}),
    )
    .await;
    close.await.unwrap().unwrap();
    let client = session.client();
    let open = Open::from_value(request_value).unwrap();
    let unknown = tokio::spawn(async move {
        client
            .artifact_open(
                &open,
                CallOptions {
                    timeout: Duration::from_millis(100),
                },
            )
            .await
    });
    assert_eq!(request(&mut reader).await["method"], "artifact.open");
    assert_eq!(
        unknown.await.unwrap().unwrap_err().kind(),
        ErrorKind::OutcomeUnknown
    );
    let mut extra = String::new();
    assert!(
        timeout(Duration::from_millis(100), reader.read_line(&mut extra))
            .await
            .is_err()
    );
    session.close().await.unwrap();
}
