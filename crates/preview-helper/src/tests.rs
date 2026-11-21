use super::*;
use crate::fixture::{pair, welcome};
use futures_util::{SinkExt, StreamExt};
use sodashitsu_protocol::web_preview::helper::{ATTACH, RENEW};
use std::cell::RefCell;
use tokio_tungstenite::tungstenite::Message;

#[tokio::test]
async fn helper_emits_no_ready_line_when_initial_attachment_loses_the_reply() {
    let viewer = Uuid::from_u128(3);
    let (socket, server) = pair(welcome(), move |mut ws| async move {
        let request: Value =
            serde_json::from_str(ws.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(
            request,
            json!({"id":1,"method":ATTACH,"params":{"viewer_id":viewer}})
        );
    })
    .await;
    let lines = RefCell::new(Vec::new());
    let error = drive(
        socket.unwrap(),
        viewer,
        Duration::from_millis(1),
        std::future::pending(),
        |value| {
            lines.borrow_mut().push(value.clone());
            Ok(())
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(error, Error::Call(CallError::Transport)));
    assert!(lines.into_inner().is_empty());
    server.await.unwrap();
}

#[tokio::test]
async fn helper_rejects_malformed_origin_authority_before_emitting_ready() {
    let viewer = Uuid::from_u128(3);
    for origin in [
        "https://[not-ip]",
        "https://example.test:nope",
        "https://example.test:65536",
    ] {
        let (socket, server) = pair(welcome(), move |mut ws| async move {
            let request: Value = serde_json::from_str(ws.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(request["method"], ATTACH);
            ws.send(Message::Text(json!({"id":1,"result":{
                "helper_id":Uuid::from_u128(4), "viewer_id":viewer, "origin":origin,
                "target":{"workspace_id":Uuid::from_u128(5),"pane_id":Uuid::from_u128(6),"run_id":Uuid::from_u128(7)},
            }}).to_string().into())).await.unwrap();
        }).await;
        let lines = RefCell::new(Vec::new());
        let error = drive(
            socket.unwrap(),
            viewer,
            Duration::from_millis(1),
            std::future::pending(),
            |value| {
                lines.borrow_mut().push(value.clone());
                Ok(())
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(error, Error::Unavailable));
        assert!(
            lines.into_inner().is_empty(),
            "ready was emitted for {origin}"
        );
        server.await.unwrap();
    }
}

#[tokio::test]
async fn helper_returns_one_ready_line_and_never_retries_a_rejected_renewal() {
    let viewer = Uuid::from_u128(3);
    let lease = Lease {
        viewer_id: viewer,
        helper_id: Uuid::from_u128(4),
    };
    let target = json!({"workspace_id":Uuid::from_u128(5),"pane_id":Uuid::from_u128(6),"run_id":Uuid::from_u128(7)});
    let wire_target = target.clone();
    let origin = "https://browser.test";
    let (socket, server) = pair(welcome(), move |mut ws| async move {
        let request: Value = serde_json::from_str(ws.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(request["method"], ATTACH);
        ws.send(Message::Text(json!({"id":1,"result":{"helper_id":lease.helper_id,"viewer_id":viewer,"target":wire_target,"origin":origin}}).to_string().into())).await.unwrap();
        let request: Value = serde_json::from_str(ws.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(request, json!({"id":2,"method":RENEW,"params":lease}));
        ws.send(Message::Text(json!({"id":2,"error":{"code":"preview_not_found"}}).to_string().into())).await.unwrap();
        let next = tokio::time::timeout(Duration::from_secs(2), ws.next()).await.unwrap();
        assert!(!matches!(next, Some(Ok(Message::Text(_)))), "helper retried: {next:?}");
    }).await;
    let lines = RefCell::new(Vec::new());
    let error = drive(
        socket.unwrap(),
        viewer,
        Duration::from_millis(1),
        std::future::pending(),
        |value| {
            lines.borrow_mut().push(value.clone());
            Ok(())
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(error, Error::Call(CallError::Rejected(code)) if code == "preview_not_found"));
    assert_eq!(
        lines.into_inner(),
        vec![Attached {
            lease,
            target: sodashitsu_protocol::web_preview::Target {
                workspace_id: Uuid::from_u128(5),
                pane_id: Uuid::from_u128(6),
                run_id: Uuid::from_u128(7)
            },
            origin: origin.to_owned()
        }]
    );
    server.await.unwrap();
}

#[tokio::test]
async fn aborting_a_shared_run_closes_the_active_control_socket() {
    let lease = Lease {
        viewer_id: Uuid::from_u128(3),
        helper_id: Uuid::from_u128(4),
    };
    let attached = Attached {
        lease,
        target: sodashitsu_protocol::web_preview::Target {
            workspace_id: Uuid::from_u128(5),
            pane_id: Uuid::from_u128(6),
            run_id: Uuid::from_u128(7),
        },
        origin: "https://browser.test".to_owned(),
    };
    let (working, next) = tokio::sync::oneshot::channel();
    let (socket, peer) = pair(welcome(), move |mut ws| async move {
        let request = ws.next().await.unwrap().unwrap().into_text().unwrap();
        let row: Value = serde_json::from_str(&request).unwrap();
        assert_eq!(row["method"], ATTACH);
        ws.send(Message::Text(
            json!({"id":row["id"],"result":attached}).to_string().into(),
        ))
        .await
        .unwrap();
        let request = ws.next().await.unwrap().unwrap().into_text().unwrap();
        let row: Value = serde_json::from_str(&request).unwrap();
        assert_eq!(row["method"], "preview_helper_work");
        working.send(()).unwrap();
        assert!(!matches!(ws.next().await, Some(Ok(Message::Text(_)))));
    })
    .await;
    let owned = tokio::spawn(run(
        socket.unwrap(),
        lease.viewer_id,
        std::future::pending(),
        |_| Ok(()),
    ));
    tokio::time::timeout(Duration::from_secs(3), next)
        .await
        .unwrap()
        .unwrap();
    owned.abort();
    assert!(owned.await.unwrap_err().is_cancelled());
    tokio::time::timeout(Duration::from_secs(3), peer)
        .await
        .unwrap()
        .unwrap();
}

enum AttachReply {
    Pending,
    Late,
    Current,
}

struct DelayedRpc {
    reply: AttachReply,
    attached: Attached,
    closed: Option<tokio::sync::oneshot::Sender<()>>,
}

impl DelayedRpc {
    fn new(reply: AttachReply) -> (Self, tokio::sync::oneshot::Receiver<()>) {
        let (closed, ended) = tokio::sync::oneshot::channel();
        let attached = Attached {
            lease: Lease {
                viewer_id: Uuid::from_u128(3),
                helper_id: Uuid::from_u128(4),
            },
            target: sodashitsu_protocol::web_preview::Target {
                workspace_id: Uuid::from_u128(5),
                pane_id: Uuid::from_u128(6),
                run_id: Uuid::from_u128(7),
            },
            origin: "https://browser.test".to_owned(),
        };
        (
            Self {
                reply,
                attached,
                closed: Some(closed),
            },
            ended,
        )
    }
}

impl Drop for DelayedRpc {
    fn drop(&mut self) {
        let _ = self.closed.take().unwrap().send(());
    }
}

impl Rpc for DelayedRpc {
    async fn call_with_start(
        &mut self,
        method: PreviewMethod,
        _params: Value,
        _start_by: Instant,
        reply_by: Instant,
    ) -> Result<Option<Value>, CallError> {
        if matches!(method, PreviewMethod::Attach) {
            match self.reply {
                AttachReply::Pending => std::future::pending().await,
                AttachReply::Late => {
                    tokio::time::sleep_until(reply_by + Duration::from_millis(1)).await
                }
                AttachReply::Current => {}
            }
            return Ok(Some(json!(self.attached)));
        }
        assert!(matches!(method, PreviewMethod::Work));
        std::future::pending().await
    }
}

#[tokio::test(start_paused = true)]
async fn injected_attachment_is_bounded_and_does_not_publish_late_ready() {
    let mut outcomes = Vec::new();
    for timing in [AttachReply::Pending, AttachReply::Late] {
        let (rpc, ended) = DelayedRpc::new(timing);
        let viewer = rpc.attached.lease.viewer_id;
        let ready = std::cell::Cell::new(false);
        let began = Instant::now();
        let result = tokio::time::timeout(
            REPLY_TIME + Duration::from_secs(1),
            run(rpc, viewer, std::future::pending(), |_| {
                ready.set(true);
                Ok(())
            }),
        )
        .await;
        let elapsed = Instant::now() - began;
        let closed = tokio::time::timeout(Duration::from_secs(1), ended).await;
        outcomes.push((
            matches!(result, Ok(Err(Error::Call(CallError::Transport)))),
            elapsed,
            ready.get(),
            matches!(closed, Ok(Ok(()))),
        ));
    }
    assert_eq!(outcomes, [(true, REPLY_TIME, false, true); 2]);
}

#[tokio::test(start_paused = true)]
async fn injected_transport_is_retired_if_session_work_never_replies() {
    let (rpc, ended) = DelayedRpc::new(AttachReply::Current);
    let viewer = rpc.attached.lease.viewer_id;
    let ready = std::cell::Cell::new(false);
    let began = Instant::now();
    let result = tokio::time::timeout(
        REPLY_TIME + Duration::from_secs(1),
        run(rpc, viewer, std::future::pending(), |_| {
            ready.set(true);
            Ok(())
        }),
    )
    .await;
    assert!(matches!(result, Ok(Err(Error::Call(CallError::Transport)))));
    assert_eq!(
        Instant::now() - began,
        REPLY_TIME + Duration::from_millis(500)
    );
    assert!(ready.get());
    ended.await.unwrap();
}
