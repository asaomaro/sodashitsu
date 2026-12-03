//! Read-only, bounded monitoring for the desktop portrait.
use super::actions::{Fault, Rejection, Socket};
use sodashitsu_management_client::loopback::{self, Loopback};
use sodashitsu_protocol::desktop_conversation::{Current, State};
use std::time::Duration;
use tokio::{
    sync::{oneshot, watch},
    time::{Instant, sleep, sleep_until},
};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetKey {
    pub boot: Uuid,
    pub revision: Uuid,
    pub run: Uuid,
    pub actor: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Observation {
    Connecting,
    Disconnected,
    AuthorizationRequired,
    Uncreated,
    Starting,
    Observing,
    Ready(TargetKey),
    Unavailable(TargetKey),
    Stopping,
    Stopped,
    Changed,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub generation: u64,
    pub observation: Observation,
    /// A successful authenticated GET on this connection, including unknown states.
    /// RPC/transport/authentication errors revoke the ability to open a conversation.
    pub get_succeeded: bool,
}
impl Default for Update {
    fn default() -> Self {
        Self {
            generation: 0,
            observation: Observation::Connecting,
            get_succeeded: false,
        }
    }
}

fn normalize(current: Current) -> Observation {
    let target = current.binding.as_ref().and_then(|b| {
        Some(TargetKey {
            boot: current.boot_id,
            revision: b.binding_revision,
            run: b.run_id,
            actor: b.agent_id?,
        })
    });
    match current.state {
        State::Uncreated => Observation::Uncreated,
        State::Starting => Observation::Starting,
        State::Observing => Observation::Observing,
        State::Ready => target
            .map(Observation::Ready)
            .unwrap_or(Observation::Unknown),
        State::Unavailable => target
            .map(Observation::Unavailable)
            .unwrap_or(Observation::Unknown),
        State::Stopping => Observation::Stopping,
        State::Stopped => Observation::Stopped,
        State::Changed => Observation::Changed,
        State::Unknown => Observation::Unknown,
    }
}

pub async fn follow(
    endpoint: Loopback,
    session: &str,
    device: Uuid,
    updates: watch::Sender<Update>,
    mut stop: oneshot::Receiver<()>,
) {
    let mut generation = 0u64;
    let mut delay = 1u64;
    loop {
        generation = generation.wrapping_add(1);
        updates.send_replace(Update {
            generation,
            observation: Observation::Connecting,
            get_succeeded: false,
        });
        let opened = tokio::select! { biased; _ = &mut stop => break, _ = updates.closed() => break, result = endpoint.open(session) => result };
        let mut socket = match opened {
            Ok(socket) => Socket::new(socket),
            Err(loopback::Error::Unauthorized) => {
                updates.send_replace(Update {
                    generation,
                    observation: Observation::AuthorizationRequired,
                    get_succeeded: false,
                });
                break;
            }
            Err(_) => {
                updates.send_replace(Update {
                    generation,
                    observation: Observation::Disconnected,
                    get_succeeded: false,
                });
                tokio::select! { biased; _ = &mut stop => break, _ = updates.closed() => break, _ = sleep(Duration::from_secs(delay)) => {} }
                delay = (delay * 2).min(30);
                continue;
            }
        };
        let result = tokio::select! { biased; _ = &mut stop => break, _ = updates.closed() => break, result = connected(&mut socket, device, generation, &updates, &mut delay) => result };
        drop(socket);
        let observation = if result == Fault::Unauthorized {
            Observation::AuthorizationRequired
        } else {
            Observation::Disconnected
        };
        updates.send_replace(Update {
            generation,
            observation,
            get_succeeded: false,
        });
        if result == Fault::Unauthorized {
            break;
        }
        tokio::select! { biased; _ = &mut stop => break, _ = updates.closed() => break, _ = sleep(Duration::from_secs(delay)) => {} }
        delay = (delay * 2).min(30);
    }
}

async fn connected(
    socket: &mut Socket,
    device: Uuid,
    generation: u64,
    updates: &watch::Sender<Update>,
    delay: &mut u64,
) -> Fault {
    if let Err(fault) = socket.welcome().await {
        return fault;
    }
    loop {
        let (observation, get_succeeded) = match socket.get(device).await {
            Ok(current) => {
                *delay = 1;
                (normalize(current), true)
            }
            Err(Fault::Rejected(Rejection::Changed)) => (Observation::Changed, false),
            Err(Fault::Rejected(_)) | Err(Fault::Unknown) => (Observation::Unknown, false),
            Err(fault) => return fault,
        };
        updates.send_replace(Update {
            generation,
            observation,
            get_succeeded,
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            tokio::select! {
                _ = sleep_until(deadline) => break,
                result = socket.idle() => if let Err(fault) = result { return fault; },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use serde_json::{Value, json};
    use sodashitsu_management_client::PROTOCOL;
    use tokio::{
        net::{TcpListener, TcpStream},
        time::timeout,
    };
    use tokio_tungstenite::{
        WebSocketStream, accept_hdr_async,
        tungstenite::{
            Message,
            handshake::server::{Request, Response},
            http::{HeaderValue, header},
        },
    };
    const SESSION: &str = "Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X";
    type Peer = WebSocketStream<TcpStream>;
    async fn accept(listener: &TcpListener) -> Peer {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut peer = accept_hdr_async(tcp, |_: &Request, mut response: Response| {
            response.headers_mut().insert(
                header::SEC_WEBSOCKET_PROTOCOL,
                HeaderValue::from_static(PROTOCOL),
            );
            Ok(response)
        })
        .await
        .unwrap();
        peer.send(Message::Text(
            json!({"event":"welcome","connection_id":Uuid::from_u128(1)})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        peer
    }
    async fn request(peer: &mut Peer) -> Value {
        let value: Value =
            serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap())
                .unwrap();
        assert_eq!(value["method"], "desktop_conversation_get");
        assert_eq!(value["params"], json!({"device_id":Uuid::from_u128(3)}));
        value
    }
    async fn send(peer: &mut Peer, value: Value) {
        peer.send(Message::Text(value.to_string().into()))
            .await
            .unwrap();
    }
    async fn until(
        rx: &mut watch::Receiver<Update>,
        predicate: impl Fn(&Update) -> bool,
    ) -> Update {
        timeout(Duration::from_secs(12), async {
            loop {
                let value = rx.borrow_and_update().clone();
                if predicate(&value) {
                    return value;
                }
                rx.changed().await.unwrap();
            }
        })
        .await
        .unwrap()
    }
    fn current(actor: Option<Uuid>) -> Value {
        json!({"boot_id":Uuid::from_u128(4),"engines":["claude"],"binding":{"binding_revision":Uuid::from_u128(5),"engine":"claude","workspace_id":Uuid::from_u128(6),"tab_id":Uuid::from_u128(7),"pane_id":Uuid::from_u128(8),"run_id":Uuid::from_u128(9),"agent_id":actor},"state":"ready","operation_id":Uuid::from_u128(10)})
    }
    #[tokio::test]
    async fn serial_get_only_errors_and_disconnect_invalidate_target() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let server = tokio::spawn(async move {
            let mut peer = accept(&listener).await;
            let first = request(&mut peer).await;
            assert!(
                timeout(Duration::from_millis(250), peer.next())
                    .await
                    .is_err(),
                "second request while first is pending"
            );
            send(
                &mut peer,
                json!({"id":first["id"],"result":current(Some(Uuid::from_u128(11)))}),
            )
            .await;
            assert!(
                timeout(Duration::from_millis(1500), peer.next())
                    .await
                    .is_err(),
                "GET was sent before the two-second interval"
            );
            let second = request(&mut peer).await;
            send(
                &mut peer,
                json!({"id":second["id"],"error":{"code":"run_changed"}}),
            )
            .await;
            let third = request(&mut peer).await;
            send(
                &mut peer,
                json!({"id":third["id"],"error":{"code":"future_error"}}),
            )
            .await;
            let fourth = request(&mut peer).await;
            send(&mut peer, json!({"id":fourth["id"],"result":current(None)})).await;
            let fifth = request(&mut peer).await;
            send(&mut peer, json!({"id":fifth["id"],"error":{"code":42}})).await;
            let mut next = accept(&listener).await;
            let req = request(&mut next).await;
            send(
                &mut next,
                json!({"id":req["id"],"error":{"code":"authentication_required"}}),
            )
            .await;
        });
        let (tx, mut rx) = watch::channel(Update::default());
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(async move {
            follow(endpoint, SESSION, Uuid::from_u128(3), tx, stopped).await
        });
        let ready = until(&mut rx, |u| matches!(u.observation, Observation::Ready(_))).await;
        assert_eq!(ready.generation, 1);
        until(&mut rx, |u| u.observation == Observation::Changed).await;
        until(&mut rx, |u| u.observation == Observation::Unknown).await;
        // The missing actor remains unknown, and malformed errors force reconnection.
        let auth = until(&mut rx, |u| {
            u.observation == Observation::AuthorizationRequired
        })
        .await;
        assert_eq!(auth.generation, 2);
        worker.await.unwrap();
        let _ = stop.send(());
        server.await.unwrap();
    }
    #[tokio::test]
    async fn wrong_id_disconnects_and_stop_cancels_pending_reply() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let (pending, wait_pending) = oneshot::channel();
        let server = tokio::spawn(async move {
            let mut first = accept(&listener).await;
            let req = request(&mut first).await;
            send(&mut first, json!({"id":req["id"].as_u64().unwrap()+1,"result":current(Some(Uuid::from_u128(11)))})).await;
            let mut second = accept(&listener).await;
            let _ = request(&mut second).await;
            let _ = pending.send(());
            timeout(Duration::from_secs(3), async {
                while second.next().await.is_some() {}
            })
            .await
            .unwrap();
        });
        let (tx, mut rx) = watch::channel(Update::default());
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(async move {
            follow(endpoint, SESSION, Uuid::from_u128(3), tx, stopped).await
        });
        until(&mut rx, |u| u.observation == Observation::Disconnected).await;
        timeout(Duration::from_secs(5), wait_pending)
            .await
            .unwrap()
            .unwrap();
        stop.send(()).unwrap();
        timeout(Duration::from_secs(3), worker)
            .await
            .unwrap()
            .unwrap();
        server.await.unwrap();
    }
    #[test]
    fn every_wire_state_is_normalized_and_actor_is_required() {
        for (wire, expected) in [
            ("uncreated", Observation::Uncreated),
            ("starting", Observation::Starting),
            ("observing", Observation::Observing),
            ("stopping", Observation::Stopping),
            ("stopped", Observation::Stopped),
            ("changed", Observation::Changed),
            ("unknown", Observation::Unknown),
            ("ready", Observation::Unknown),
            ("unavailable", Observation::Unknown),
        ] {
            let mut value = current(None);
            value["state"] = json!(wire);
            assert_eq!(normalize(serde_json::from_value(value).unwrap()), expected);
        }
        let mut value = current(Some(Uuid::from_u128(11)));
        let key = TargetKey {
            boot: Uuid::from_u128(4),
            revision: Uuid::from_u128(5),
            run: Uuid::from_u128(9),
            actor: Uuid::from_u128(11),
        };
        assert_eq!(
            normalize(serde_json::from_value(value.clone()).unwrap()),
            Observation::Ready(key.clone())
        );
        value["state"] = json!("unavailable");
        assert_eq!(
            normalize(serde_json::from_value(value).unwrap()),
            Observation::Unavailable(key)
        );
    }

    #[tokio::test]
    async fn deadline_discards_old_target_and_old_connection_cannot_replace_new_target() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let (proceed, wait_proceed) = oneshot::channel();
        let (old_reply, received_old_reply) = oneshot::channel();
        let server = tokio::spawn(async move {
            let mut old = accept(&listener).await;
            let first = request(&mut old).await;
            send(
                &mut old,
                json!({"id":first["id"],"result":current(Some(Uuid::from_u128(11)))}),
            )
            .await;
            let delayed = request(&mut old).await;
            let mut new = accept(&listener).await;
            let req = request(&mut new).await;
            send(
                &mut new,
                json!({"id":req["id"],"result":current(Some(Uuid::from_u128(12)))}),
            )
            .await;
            wait_proceed.await.unwrap();
            // The original socket has been dropped; a late frame cannot re-enter the owner.
            let _ = old
                .send(Message::Text(
                    json!({"id":delayed["id"],"result":current(Some(Uuid::from_u128(11)))})
                        .to_string()
                        .into(),
                ))
                .await;
            let _ = old_reply.send(());
            timeout(Duration::from_secs(3), async {
                while new.next().await.is_some() {}
            })
            .await
            .unwrap();
        });
        let (tx, mut rx) = watch::channel(Update::default());
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(async move {
            follow(endpoint, SESSION, Uuid::from_u128(3), tx, stopped).await
        });
        until(
            &mut rx,
            |u| matches!(&u.observation, Observation::Ready(k) if k.actor == Uuid::from_u128(11)),
        )
        .await;
        let disconnected = until(&mut rx, |u| u.observation == Observation::Disconnected).await;
        assert_eq!(disconnected.generation, 1);
        let ready = until(
            &mut rx,
            |u| matches!(&u.observation, Observation::Ready(k) if k.actor == Uuid::from_u128(12)),
        )
        .await;
        assert_eq!(ready.generation, 2);
        proceed.send(()).unwrap();
        received_old_reply.await.unwrap();
        assert!(
            matches!(&rx.borrow().observation, Observation::Ready(k) if k.actor == Uuid::from_u128(12))
        );
        stop.send(()).unwrap();
        worker.await.unwrap();
        server.await.unwrap();
    }

    #[tokio::test]
    async fn receiver_drop_cancels_inflight_and_closes_socket() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let (pending, started) = oneshot::channel();
        let server = tokio::spawn(async move {
            let mut peer = accept(&listener).await;
            let _ = request(&mut peer).await;
            pending.send(()).unwrap();
            timeout(Duration::from_secs(3), async {
                while peer.next().await.is_some() {}
            })
            .await
            .unwrap();
        });
        let (tx, rx) = watch::channel(Update::default());
        let (_stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(async move {
            follow(endpoint, SESSION, Uuid::from_u128(3), tx, stopped).await
        });
        started.await.unwrap();
        drop(rx);
        timeout(Duration::from_secs(3), worker)
            .await
            .unwrap()
            .unwrap();
        server.await.unwrap();
    }

    #[tokio::test]
    async fn http_auth_rejection_ends_without_retry() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for code in [401, 403] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint =
                Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request).await.unwrap();
                stream.write_all(format!("HTTP/1.1 {code} Denied\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
                assert!(
                    timeout(Duration::from_secs(2), listener.accept())
                        .await
                        .is_err(),
                    "authentication rejection was retried"
                );
            });
            let (tx, mut rx) = watch::channel(Update::default());
            let (_stop, stopped) = oneshot::channel();
            let worker = tokio::spawn(async move {
                follow(endpoint, SESSION, Uuid::from_u128(3), tx, stopped).await
            });
            until(&mut rx, |u| {
                u.observation == Observation::AuthorizationRequired
            })
            .await;
            timeout(Duration::from_secs(3), worker)
                .await
                .unwrap()
                .unwrap();
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn oversized_valid_current_is_protocol_failure() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let server = tokio::spawn(async move {
            let mut peer = accept(&listener).await;
            let req = request(&mut peer).await;
            let value = current(Some(Uuid::from_u128(11)));
            let text = format!(
                "{}{}",
                json!({"id":req["id"],"result":value}),
                " ".repeat(8192)
            );
            peer.send(Message::Text(text.into())).await.unwrap();
            timeout(Duration::from_secs(3), async {
                while peer.next().await.is_some() {}
            })
            .await
            .unwrap();
        });
        let (tx, mut rx) = watch::channel(Update::default());
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(async move {
            follow(endpoint, SESSION, Uuid::from_u128(3), tx, stopped).await
        });
        until(&mut rx, |u| u.observation == Observation::Disconnected).await;
        let _ = stop.send(());
        worker.await.unwrap();
        server.await.unwrap();
    }
    #[tokio::test]
    async fn successful_unknown_and_changed_are_distinct_from_rpc_errors() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let server = tokio::spawn(async move {
            let mut peer = accept(&listener).await;
            for (state, error) in [("unknown", "future_error"), ("changed", "run_changed")] {
                for is_error in [false, true, false] {
                    let req = request(&mut peer).await;
                    if is_error {
                        send(
                            &mut peer,
                            json!({"id": req["id"], "error": {"code": error}}),
                        )
                        .await;
                    } else {
                        let mut value = current(None);
                        value["state"] = json!(state);
                        send(&mut peer, json!({"id": req["id"], "result": value})).await;
                    }
                }
            }
            timeout(Duration::from_secs(3), async {
                while peer.next().await.is_some() {}
            })
            .await
            .unwrap();
        });
        let (tx, mut rx) = watch::channel(Update::default());
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(async move {
            follow(endpoint, SESSION, Uuid::from_u128(3), tx, stopped).await
        });
        for expected in [Observation::Unknown, Observation::Changed] {
            let success = until(&mut rx, |u| u.observation == expected).await;
            timeout(Duration::from_secs(5), rx.changed())
                .await
                .unwrap()
                .unwrap();
            let error = rx.borrow_and_update().clone();
            assert_eq!(success.generation, error.generation);
            assert_eq!(success.observation, error.observation);
            assert_ne!(
                success, error,
                "successful GET and RPC error must be distinguishable"
            );
            timeout(Duration::from_secs(5), rx.changed())
                .await
                .unwrap()
                .unwrap();
            let recovered = rx.borrow_and_update().clone();
            assert_eq!(
                success, recovered,
                "next successful GET restores confirmation"
            );
        }
        stop.send(()).unwrap();
        worker.await.unwrap();
        server.await.unwrap();
    }
}
