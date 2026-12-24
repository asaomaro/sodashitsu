//! Per-management-connection interest and bounded in-flight settings save.
#[cfg(not(target_os = "linux"))]
use super::{ClientLease, Error, Method, Request, Shared, WebSocket};
#[cfg(target_os = "linux")]
use super::{
    ClientLease, Error, Method, Request, Shared, WebSocket, encode, graph, publication, wait_writer,
};
use crate::runtime::lifecycle::ConnectionGrant;
use serde_json::json;
#[cfg(target_os = "linux")]
use sodashitsu_protocol::agent_summary::ModelOptionsRequest;
use sodashitsu_protocol::agent_summary::{SetSettings, SettingsSnapshot};
#[cfg(target_os = "linux")]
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
    #[cfg(target_os = "linux")]
    models: Option<(
        u32,
        ConnectionGrant,
        oneshot::Receiver<super::super::Result<crate::runtime::agent_summary::catalog::Options>>,
    )>,
}

pub(super) enum Event {
    Changed(Option<SettingsSnapshot>),
    Saved(super::super::Result<SettingsSnapshot>),
    #[cfg(target_os = "linux")]
    Models(super::super::Result<crate::runtime::agent_summary::catalog::Options>),
}

impl Screen {
    pub(super) async fn next(&mut self) -> Event {
        #[cfg(target_os = "linux")]
        {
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
                value = async {
                    match &mut self.models {
                        Some((_, _, rx)) => rx.await.unwrap_or(Err(Error::Unavailable)),
                        None => std::future::pending().await,
                    }
                } => Event::Models(value),
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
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
                #[cfg(target_os = "linux")]
                Method::AgentSummaryModelOptions => {
                    if self.models.is_some() {
                        return Err(Error::Busy);
                    }
                    if !grant.is_normal_for(&shared.clients) {
                        return Err(Error::Unauthorized);
                    }
                    grant.check()?;
                    let input =
                        ModelOptionsRequest::parse(request.params.ok_or(Error::InvalidInput)?)
                            .map_err(|_| Error::InvalidInput)?;
                    let service = shared.agent_summaries.clone();
                    let work_grant = grant.clone();
                    let (mut tx, rx) = oneshot::channel();
                    tokio::spawn(async move {
                        let result = tokio::select! {
                            _ = tx.closed() => return,
                            result = service.catalog.read_refresh(input.engine, input.refresh) => result,
                        };
                        let result = result
                            .map_err(|error| match error {
                                crate::runtime::agents::Failure::Busy => Error::Busy,
                                crate::runtime::agents::Failure::Unauthorized => {
                                    Error::Unauthorized
                                }
                                _ => Error::Unavailable,
                            })
                            .and_then(|options| {
                                work_grant.check()?;
                                Ok(options)
                            });
                        let _ = tx.send(result);
                    });
                    self.models = Some((id, grant, rx));
                    Ok(None)
                }
                #[cfg(not(target_os = "linux"))]
                Method::AgentSummaryModelOptions => Err(Error::Unavailable),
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
            Err(error) => reject(id, error, socket, shared, lease).await,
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
                    Err(error) => reject(id, error, socket, shared, lease).await,
                }
            }
            #[cfg(target_os = "linux")]
            Event::Models(result) => {
                let (id, grant, _) = self.models.take().ok_or(())?;
                match result {
                    Ok(options) => {
                        send(
                            socket,
                            shared,
                            lease,
                            grant,
                            json!({"id":id,"result":options}),
                        )
                        .await
                    }
                    Err(error) => reject(id, error, socket, shared, lease).await,
                }
            }
        }
    }
}

async fn reject(
    id: u32,
    error: Error,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    #[cfg(target_os = "linux")]
    {
        graph::reject(id, error, socket, shared, lease).await
    }
    #[cfg(not(target_os = "linux"))]
    {
        let reply = json!({"id": id, "error": {"code": super::category(error)}});
        super::json_send(socket, shared, lease, &reply, super::FRAME_BYTES).await
    }
}

async fn send(
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
    grant: ConnectionGrant,
    value: serde_json::Value,
) -> Result<(), ()> {
    #[cfg(target_os = "linux")]
    {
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
    #[cfg(not(target_os = "linux"))]
    {
        let _ = grant;
        super::json_send(socket, shared, lease, &value, super::FRAME_BYTES).await
    }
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
    async fn model_options_are_available_without_panes_and_read_cache_each_time() {
        use crate::runtime::{Config, Server};
        use std::{fs, os::unix::fs::PermissionsExt};

        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("codex");
        fs::create_dir(&home).unwrap();
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
        let cache = home.join("models_cache.json");
        let write_cache = |slug: &str| {
            fs::write(&cache, json!({"models":[{"slug":slug,"display_name":slug,"supported_reasoning_levels":[]}]}).to_string()).unwrap();
            fs::set_permissions(&cache, fs::Permissions::from_mode(0o600)).unwrap();
        };
        write_cache("first");
        let mut server = Server::start(Config {
            state_dir: root.path().join("state"),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        })
        .await
        .unwrap();
        server
            .shared
            .agent_summaries
            .catalog
            .set_fixture(home.join("no-claude"), home);
        let token = server.take_initial_token().unwrap();
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let login = client
            .post(format!("{}/api/v1/login", server.url()))
            .json(&json!({"token":token.expose()}))
            .send()
            .await
            .unwrap();
        let cookie = login.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        let mut request = format!("ws://{}/api/v1/ws", server.address())
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("origin", server.url().parse().unwrap());
        request
            .headers_mut()
            .insert("cookie", cookie.parse().unwrap());
        request
            .headers_mut()
            .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
        let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        assert_eq!(next(&mut socket).await["event"], "welcome");
        for (id, refresh, slug) in [(1, false, "first"), (2, true, "second")] {
            if id == 2 {
                write_cache("second");
            }
            send(
                &mut socket,
                id,
                "agent_summary_model_options",
                json!({"kind":"codex","refresh":refresh}),
            )
            .await;
            let result = reply(&mut socket, id).await["result"].clone();
            assert_eq!(result["kind"], "codex");
            assert_eq!(result["source"], "local-cache");
            assert_eq!(result["models"][0]["id"], slug);
        }
        send(
            &mut socket,
            3,
            "agent_summary_model_options",
            json!({"kind":"codex"}),
        )
        .await;
        assert_eq!(
            reply(&mut socket, 3).await["error"]["code"],
            "invalid_request"
        );
        let rows: Vec<_> = (0..512)
            .map(|i| {
                json!({
                    "slug":format!("model-{i}"), "display_name":"😀".repeat(200),
                    "supported_reasoning_levels":[]
                })
            })
            .collect();
        fs::write(&cache, json!({"models":rows}).to_string()).unwrap();
        send(
            &mut socket,
            4,
            "agent_summary_model_options",
            json!({"kind":"codex","refresh":true}),
        )
        .await;
        let response = reply(&mut socket, 4).await;
        assert_eq!(response["result"]["models"].as_array().unwrap().len(), 512);
        assert!(response.to_string().len() <= super::super::FRAME_BYTES);
        drop(socket);
        server.shutdown().await.unwrap();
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
        send(&mut writer,2,"agent_summary_settings_set",json!({"expected_revision":null,"settings":{"kind":"codex","model":"gpt-6","effort":"high","notification_summary":true,"auto_update":false}})).await;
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
