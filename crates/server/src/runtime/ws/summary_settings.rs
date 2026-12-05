//! Per-management-connection interest and bounded in-flight settings save.
use super::{
    ClientLease, Error, Method, Request, Shared, WebSocket, encode, graph, publication, wait_writer,
};
use crate::runtime::lifecycle::ConnectionGrant;
use serde_json::json;
use sodashitsu_protocol::agent_summary::{SetSettings, SettingsSnapshot};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, watch};

#[derive(Default)]
pub(super) struct Screen {
    watch: Option<(ConnectionGrant, watch::Receiver<SettingsSnapshot>)>,
    pending: Option<(
        u32,
        ConnectionGrant,
        oneshot::Receiver<super::super::Result<SettingsSnapshot>>,
    )>,
}

pub(super) enum Event {
    Changed(Option<SettingsSnapshot>),
    Saved(super::super::Result<SettingsSnapshot>),
}

impl Screen {
    pub(super) async fn next(&mut self) -> Event {
        tokio::select! {
            value = async {
                match &mut self.watch {
                    Some((_, watch)) => match watch.changed().await {
                        Ok(()) => Some(watch.borrow_and_update().clone()),
                        Err(_) => None,
                    },
                    None => std::future::pending().await,
                }
            } => Event::Changed(value),
            value = async {
                match &mut self.pending {
                    Some((_, _, rx)) => rx.await.unwrap_or(Err(Error::Unavailable)),
                    None => std::future::pending().await,
                }
            } => Event::Saved(value),
        }
    }

    pub(super) async fn request(
        &mut self,
        request: Request,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let id = request.id;
        let result = (|| {
            if shared.actor.is_some() {
                return Err(Error::Unauthorized);
            }
            let grant = lease.grant(&shared.auth)?;
            match request.method {
                Method::AgentSummarySettingsGet => {
                    if !matches!(request.params, Some(ref params) if params.as_object().is_some_and(|fields| fields.is_empty()))
                    {
                        return Err(Error::InvalidInput);
                    }
                    let receiver = shared.summary_settings.subscribe(&grant)?;
                    let snapshot = shared.summary_settings.get(&grant)?;
                    self.watch = Some((grant.clone(), receiver));
                    Ok(Some((grant, snapshot)))
                }
                Method::AgentSummarySettingsSet => {
                    if self.pending.is_some() {
                        return Err(Error::Busy);
                    }
                    let params = request.params.ok_or(Error::InvalidInput)?;
                    let settings = SetSettings::parse(params).map_err(|_| Error::InvalidInput)?;
                    let rx = shared.summary_settings.change(grant.clone(), settings)?;
                    self.pending = Some((id, grant, rx));
                    Ok(None)
                }
                _ => Err(Error::InvalidInput),
            }
        })();
        match result {
            Ok(Some((grant, snapshot))) => {
                send(
                    socket,
                    shared,
                    lease,
                    grant,
                    json!({"id":id,"result":snapshot}),
                )
                .await
            }
            Ok(None) => Ok(()),
            Err(error) => graph::reject(id, error, socket, shared, lease).await,
        }
    }

    pub(super) async fn deliver(
        &mut self,
        event: Event,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        match event {
            Event::Changed(Some(snapshot)) => {
                let grant = self.watch.as_ref().ok_or(())?.0.clone();
                send(socket, shared, lease, grant, json!({"event":"agent_summary_settings_changed","revision":snapshot.revision,"settings":snapshot.settings})).await
            }
            Event::Changed(None) => {
                self.watch = None;
                Ok(())
            }
            Event::Saved(result) => {
                let (id, grant, _) = self.pending.take().ok_or(())?;
                match result {
                    Ok(snapshot) => {
                        send(
                            socket,
                            shared,
                            lease,
                            grant,
                            json!({"id":id,"result":snapshot}),
                        )
                        .await
                    }
                    Err(error) => graph::reject(id, error, socket, shared, lease).await,
                }
            }
        }
    }
}

async fn send(
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
    grant: ConnectionGrant,
    value: serde_json::Value,
) -> Result<(), ()> {
    let encoded = encode(&value, super::FRAME_BYTES)?;
    wait_writer(socket, lease).await?;
    publication::queue_connection(
        socket,
        shared,
        grant,
        Instant::now() + Duration::from_secs(3),
        encoded,
    )
    .map_err(|_| ())?
    .map_err(|_| ())?
    .flush(socket, lease)
    .await
}

#[cfg(test)]
mod tests {
    use crate::runtime::http::AgentHttpFixture;
    use futures_util::{SinkExt, StreamExt};
    use serde_json::{Value, json};
    use std::time::Duration;
    use tokio::net::TcpStream;
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream,
        tungstenite::{Message, client::IntoClientRequest},
    };

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn open(f: &AgentHttpFixture) -> Socket {
        let mut request = format!("ws://{}/api/v1/ws", f.server.address())
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("origin", f.server.url().parse().unwrap());
        request
            .headers_mut()
            .insert("cookie", f.cookie.parse().unwrap());
        request
            .headers_mut()
            .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
        let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        assert_eq!(next(&mut socket).await["event"], "welcome");
        socket
    }
    async fn next(socket: &mut Socket) -> Value {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Some(Ok(Message::Text(text))) = socket.next().await {
                    break serde_json::from_str(&text).unwrap();
                }
            }
        })
        .await
        .unwrap()
    }
    async fn send(socket: &mut Socket, id: u32, method: &str, params: Value) {
        socket
            .send(Message::Text(
                json!({"id":id,"method":method,"params":params})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
    }
    async fn reply(socket: &mut Socket, id: u32) -> Value {
        loop {
            let message = next(socket).await;
            if message["id"] == id {
                return message;
            }
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 3)]
    async fn clear_requires_explicit_null_and_notifies_other_connection() {
        let fixture = AgentHttpFixture::new().await;
        let mut writer = open(&fixture).await;
        let mut watcher = open(&fixture).await;
        send(&mut watcher, 1, "agent_summary_settings_get", json!({})).await;
        assert_eq!(
            reply(&mut watcher, 1).await["result"],
            json!({"revision":null,"settings":null})
        );
        send(&mut writer,2,"agent_summary_settings_set",json!({"expected_revision":null,"settings":{"kind":"codex","model":"gpt-6","effort":"high","notification_summary":true}})).await;
        let saved = reply(&mut writer, 2).await["result"].clone();
        let saved_revision = saved["revision"].clone();
        assert!(saved_revision.is_string());
        let event = next(&mut watcher).await;
        assert_eq!(event["event"], "agent_summary_settings_changed");
        assert_eq!(event["revision"], saved_revision);
        send(
            &mut writer,
            3,
            "agent_summary_settings_set",
            json!({"expected_revision":saved_revision}),
        )
        .await;
        assert_eq!(
            reply(&mut writer, 3).await["error"]["code"],
            "invalid_request"
        );
        send(
            &mut writer,
            4,
            "agent_summary_settings_set",
            json!({"expected_revision":saved_revision,"settings":null}),
        )
        .await;
        let cleared = reply(&mut writer, 4).await["result"].clone();
        assert!(cleared["revision"].is_string());
        assert_ne!(cleared["revision"], saved_revision);
        assert!(cleared["settings"].is_null());
        let event = next(&mut watcher).await;
        assert_eq!(event["event"], "agent_summary_settings_changed");
        assert_eq!(event["revision"], cleared["revision"]);
        assert!(event["settings"].is_null());
        send(
            &mut writer,
            5,
            "agent_summary_settings_set",
            json!({"expected_revision":saved_revision,"settings":null}),
        )
        .await;
        assert_eq!(
            reply(&mut writer, 5).await["error"]["code"],
            "revision_conflict"
        );
        send(&mut watcher, 6, "agent_summary_settings_get", json!({})).await;
        assert_eq!(reply(&mut watcher, 6).await["result"], cleared);
    }
}
