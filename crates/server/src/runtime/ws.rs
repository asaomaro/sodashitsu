use super::{
    Shared,
    lifecycle::{ClientLease, Window},
};
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use serde::{Deserialize, Serialize};
use sodashitsu_domain::SessionDocument;
use std::{sync::Arc, time::Duration};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    id: u32,
    method: Method,
}
#[derive(Deserialize)]
enum Method {
    #[serde(rename = "state_read")]
    StateRead,
}
#[derive(Serialize)]
struct Reply<'a> {
    id: u32,
    result: &'a SessionDocument,
}
pub(super) async fn run(mut socket: WebSocket, shared: Arc<Shared>, mut lease: ClientLease) {
    let mut rate = Window::new();
    loop {
        if !lease.authorized(&shared.auth) {
            break;
        }
        let incoming = tokio::select! { biased;
            _=lease.cancelled()=>break,
            incoming=tokio::time::timeout(Duration::from_secs(60), socket.recv())=>incoming,
        };
        let message = match incoming {
            Ok(Some(Ok(message))) => message,
            _ => break,
        };
        let reply = match message {
            Message::Text(text) => {
                if !rate.take(20) || !lease.authorized(&shared.auth) {
                    break;
                }
                let Ok(request) = serde_json::from_str::<Request>(&text) else {
                    break;
                };
                let result = match request.method {
                    Method::StateRead => match shared.panes.current() {
                        Ok(document) => document,
                        Err(_) => break,
                    },
                };
                let Ok(text) = serde_json::to_string(&Reply {
                    id: request.id,
                    result: result.as_ref(),
                }) else {
                    break;
                };
                if text.len() > sodashitsu_domain::MAX_DOCUMENT_BYTES + 8192 {
                    break;
                }
                Message::Text(text.into())
            }
            Message::Ping(data) => Message::Pong(data),
            Message::Pong(_) => continue,
            Message::Close(_) | Message::Binary(_) => break,
        };
        let sent = tokio::select! { biased;
            _=lease.cancelled()=>break,
            result=tokio::time::timeout(Duration::from_secs(3), socket.send(reply))=>result,
        };
        if !matches!(sent, Ok(Ok(()))) {
            break;
        }
    }
    // The close handshake itself cannot hold the process or its connection slot forever.
    let _ = tokio::time::timeout(
        Duration::from_secs(1),
        socket.send(Message::Close(Some(CloseFrame {
            code: 1000,
            reason: "closed".into(),
        }))),
    )
    .await;
}
