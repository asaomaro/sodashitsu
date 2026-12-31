//! Reverse machine connections (Target PC -> Controller PC over HTTP/HTTPS + WebSocket).
//!
//! Enables firewalled target PCs (e.g. over Tailscale) to initiate pairing with
//! a controller PC (8-digit code confirmation) and maintain a persistent outbound
//! WebSocket carrying the exact same `sodashitsu_machines::wire` multiplexed bridge
//! protocol as SSH connections.

use super::{
    super::{
        Error, Result,
        bridge::{io, mux},
    },
    link,
};
use axum::extract::ws::{Message as AxumMsg, WebSocket as AxumWs};
use futures_util::{SinkExt, StreamExt};
use hyper::{
    Method, Request, StatusCode,
    body::Incoming,
    client::conn::http1,
    header::{CONTENT_TYPE, HOST},
};
use hyper_util::rt::TokioIo;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sodashitsu_machines::{
    Profile,
    control::Control,
    wire::{Decoder, Encoder},
};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use subtle::ConstantTimeEq;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::{mpsc, watch},
};
use tokio_rustls::TlsConnector;
use tokio_tungstenite::tungstenite::{
    Message as TungMsg,
    client::IntoClientRequest,
    http::{HeaderName, HeaderValue},
};
use url::Url;
use uuid::Uuid;

const PEERS_FILE: &str = "reverse-peers.json";
const DELEGATIONS_FILE: &str = "machine-reverse-connections.json";
const DUPLEX_BUF: usize = 64 * 1024;
const MAX_FRAME_READ: usize = 32 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::runtime) struct ReversePeer {
    pub machine_id: Uuid,
    pub secret: String,
    pub label: String,
    pub fingerprint: String,
    pub created_at_ms: u64,
}

#[derive(Default)]
struct HubState {
    peers: BTreeMap<Uuid, ReversePeer>,
    waiters: BTreeMap<Uuid, mpsc::Sender<io::BoxIo>>,
}

/// Controller-side (Server A) registry for paired reverse peers and waiting workers.
pub(in crate::runtime) struct ReverseHub {
    state_dir: PathBuf,
    state: Mutex<HubState>,
}

fn atomic_write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("json.{}.tmp", Uuid::new_v4().simple()));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    #[cfg(windows)]
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

impl ReverseHub {
    pub fn load(state_dir: PathBuf) -> Arc<Self> {
        let peers_vec: Vec<ReversePeer> = fs::read(state_dir.join(PEERS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut peers = BTreeMap::new();
        for p in peers_vec {
            peers.insert(p.machine_id, p);
        }
        Arc::new(Self {
            state_dir,
            state: Mutex::new(HubState {
                peers,
                waiters: BTreeMap::new(),
            }),
        })
    }

    fn persist_locked(&self, state: &HubState) -> Result<()> {
        let list: Vec<&ReversePeer> = state.peers.values().collect();
        let bytes = serde_json::to_vec(&list).map_err(|_| Error::Internal)?;
        atomic_write_private(&self.state_dir.join(PEERS_FILE), &bytes)
            .map_err(|_| Error::Persistence)
    }

    pub fn register_peer(
        &self,
        machine_id: Uuid,
        secret: String,
        label: String,
        fingerprint: String,
        created_at_ms: u64,
    ) -> Result<()> {
        let mut state = self.state.lock().map_err(|_| Error::Internal)?;
        state.peers.insert(
            machine_id,
            ReversePeer {
                machine_id,
                secret,
                label,
                fingerprint,
                created_at_ms,
            },
        );
        self.persist_locked(&state)
    }

    pub fn verify_peer(&self, machine_id: Uuid, secret: &str) -> bool {
        let Ok(state) = self.state.lock() else {
            return false;
        };
        let Some(peer) = state.peers.get(&machine_id) else {
            return false;
        };
        peer.secret.len() == secret.len()
            && bool::from(peer.secret.as_bytes().ct_eq(secret.as_bytes()))
    }

    pub fn remove_peer(&self, machine_id: Uuid) {
        if let Ok(mut state) = self.state.lock() {
            state.waiters.remove(&machine_id);
            if state.peers.remove(&machine_id).is_some() {
                let _ = self.persist_locked(&state);
            }
        }
    }

    /// Registers a receiver for the next authenticated incoming reverse tunnel for `machine_id`.
    pub fn wait_incoming(&self, machine_id: Uuid) -> mpsc::Receiver<io::BoxIo> {
        let (tx, rx) = mpsc::channel(1);
        if let Ok(mut state) = self.state.lock() {
            state.waiters.insert(machine_id, tx);
        }
        rx
    }

    /// Delivers an authenticated incoming WebSocket stream to the waiting worker.
    pub fn deliver(&self, machine_id: Uuid, stream: io::BoxIo) -> bool {
        let tx = self
            .state
            .lock()
            .ok()
            .and_then(|s| s.waiters.get(&machine_id).cloned());
        let Some(tx) = tx else {
            return false;
        };
        tx.try_send(stream).is_ok()
    }
}

/// Bridges an Axum server-side WebSocket to an `io::BoxIo` duplex stream.
pub(in crate::runtime) fn axum_ws_to_io(ws: AxumWs) -> io::BoxIo {
    let (client_half, mut pump_half) = tokio::io::duplex(DUPLEX_BUF);
    tokio::spawn(async move {
        let (mut ws_tx, mut ws_rx) = ws.split();
        let mut buf = vec![0u8; MAX_FRAME_READ];
        loop {
            tokio::select! {
                incoming = ws_rx.next() => {
                    match incoming {
                        Some(Ok(AxumMsg::Binary(data))) => {
                            if pump_half.write_all(&data).await.is_err() {
                                break;
                            }
                        }
                        Some(Ok(AxumMsg::Ping(payload))) => {
                            if ws_tx.send(AxumMsg::Pong(payload)).await.is_err() {
                                break;
                            }
                        }
                        Some(Ok(AxumMsg::Pong(_))) => {}
                        _ => break,
                    }
                }
                read = pump_half.read(&mut buf) => {
                    match read {
                        Ok(0) | Err(_) => {
                            let _ = ws_tx.send(AxumMsg::Close(None)).await;
                            break;
                        }
                        Ok(n) => {
                            if ws_tx.send(AxumMsg::Binary(buf[..n].to_vec().into())).await.is_err() {
                                break;
                            }
                        }
                    }
                }
            }
        }
        let _ = pump_half.shutdown().await;
    });
    Box::new(client_half)
}

/// Runs the standard `Connect -> Hello` handshake on an incoming reverse stream
/// and starts the multiplexed `link::Handle` + `link::Owner`.
pub(super) async fn handshake_and_start_link(
    profile: &Profile,
    mut stream: io::BoxIo,
    mut cancelled: watch::Receiver<bool>,
) -> Result<(link::Handle, link::Owner)> {
    let nonce = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
    let mut decoder = Decoder::new();
    let mut encoder = Encoder::new();
    let bootstrap = async {
        let connect = Control::Connect {
            state_dir: profile.remote_state_dir().clone(),
        };
        io::write(
            &mut stream,
            &mut encoder,
            connect.kind(),
            nonce,
            &connect.encode().map_err(|_| Error::Internal)?,
        )
        .await?;
        let hello = io::read(&mut stream, &mut decoder)
            .await?
            .ok_or(Error::Unavailable)?;
        if hello.channel_id() != nonce {
            return Err(Error::Unauthorized);
        }
        match hello.control().map_err(|_| Error::InvalidInput)? {
            Control::Hello {
                server_instance_id,
                capabilities,
            } => Ok((server_instance_id, capabilities)),
            _ => Err(Error::InvalidInput),
        }
    };
    if *cancelled.borrow() {
        return Err(Error::Closed);
    }
    let (peer, capabilities) = tokio::select! { biased;
        _ = cancelled.changed() => return Err(Error::Closed),
        res = tokio::time::timeout(Duration::from_secs(15), bootstrap) => {
            res.map_err(|_| Error::Unavailable)??
        }
    };
    let (mux_handle, mux_owner, incoming) = mux::start(stream, nonce, decoder, encoder)?;
    let (handle, wire) = link::start_wire(peer, capabilities, nonce, mux_handle, mux_owner, incoming)?;
    Ok((handle, link::Owner::from_wire(wire)))
}

// ---------------------------------------------------------------------------
// Target-side (Server B) outbound HTTP/HTTPS + WebSocket reverse delegation
// ---------------------------------------------------------------------------

enum MaybeTlsStream {
    Plain(TcpStream),
    Tls(tokio_rustls::client::TlsStream<TcpStream>),
}

impl tokio::io::AsyncRead for MaybeTlsStream {
    fn poll_read(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => std::pin::Pin::new(s).poll_read(cx, buf),
            Self::Tls(s) => std::pin::Pin::new(s).poll_read(cx, buf),
        }
    }
}

impl tokio::io::AsyncWrite for MaybeTlsStream {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Self::Plain(s) => std::pin::Pin::new(s).poll_write(cx, buf),
            Self::Tls(s) => std::pin::Pin::new(s).poll_write(cx, buf),
        }
    }
    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => std::pin::Pin::new(s).poll_flush(cx),
            Self::Tls(s) => std::pin::Pin::new(s).poll_flush(cx),
        }
    }
    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => std::pin::Pin::new(s).poll_shutdown(cx),
            Self::Tls(s) => std::pin::Pin::new(s).poll_shutdown(cx),
        }
    }
}

fn tls_client_config() -> std::result::Result<Arc<rustls::ClientConfig>, String> {
    let mut roots = rustls::RootCertStore::empty();
    let native = rustls_native_certs::load_native_certs();
    for cert in native.certs {
        let _ = roots.add(cert);
    }
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| e.to_string())?
    .with_root_certificates(roots)
    .with_no_client_auth();
    Ok(Arc::new(config))
}

async fn connect_tcp_or_tls(url: &Url) -> std::result::Result<MaybeTlsStream, String> {
    let scheme = url.scheme();
    let use_tls = matches!(scheme, "https" | "wss");
    let host = url
        .host_str()
        .ok_or_else(|| "URLにホストが含まれていません".to_owned())?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| "URLのポートが不明です".to_owned())?;
    let addr = format!("{host}:{port}");
    let tcp = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(&addr))
        .await
        .map_err(|_| format!("{addr} への接続がタイムアウトしました"))?
        .map_err(|e| format!("{addr} への接続に失敗しました: {e}"))?;
    let _ = tcp.set_nodelay(true);
    if !use_tls {
        return Ok(MaybeTlsStream::Plain(tcp));
    }
    let cfg = tls_client_config()?;
    let connector = TlsConnector::from(cfg);
    let server_name = rustls::pki_types::ServerName::try_from(host.to_owned())
        .map_err(|_| format!("TLSホスト名が不正です: {host}"))?;
    let tls = tokio::time::timeout(Duration::from_secs(10), connector.connect(server_name, tcp))
        .await
        .map_err(|_| "TLSハンドシェイクがタイムアウトしました".to_owned())?
        .map_err(|e| format!("TLSハンドシェイクに失敗しました: {e}"))?;
    Ok(MaybeTlsStream::Tls(tls))
}

fn host_header(url: &Url) -> String {
    let host = url.host_str().unwrap_or("");
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    }
}

/// Sends an outbound HTTP/HTTPS JSON POST request to the controller PC.
pub(in crate::runtime) async fn http_post_json(
    base_url: &str,
    path: &str,
    body: &Value,
) -> std::result::Result<(StatusCode, Value), String> {
    let mut url = Url::parse(base_url.trim())
        .map_err(|_| "操作する側のURLが不正です".to_owned())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("URLは http:// または https:// で指定してください".to_owned());
    }
    url.set_path(path);
    url.set_query(None);
    url.set_fragment(None);

    let stream = connect_tcp_or_tls(&url).await?;
    let (mut sender, conn) = http1::handshake(TokioIo::new(stream))
        .await
        .map_err(|e| format!("HTTPハンドシェイクに失敗しました: {e}"))?;
    tokio::spawn(async move {
        let _ = conn.await;
    });

    let payload = serde_json::to_vec(body).map_err(|e| e.to_string())?;
    let req = Request::builder()
        .method(Method::POST)
        .uri(url.path())
        .header(HOST, host_header(&url))
        .header(CONTENT_TYPE, "application/json")
        .body(axum::body::Body::from(payload))
        .map_err(|e| e.to_string())?;

    let resp: hyper::Response<Incoming> = tokio::time::timeout(
        Duration::from_secs(10),
        sender.send_request(req),
    )
    .await
    .map_err(|_| "相手サーバーからの応答がタイムアウトしました".to_owned())?
    .map_err(|e| format!("相手サーバーへの送信に失敗しました: {e}"))?;

    let status = resp.status();
    let collected = tokio::time::timeout(
        Duration::from_secs(10),
        axum::body::to_bytes(axum::body::Body::new(resp.into_body()), 65536),
    )
    .await
    .map_err(|_| "応答の読み取りがタイムアウトしました".to_owned())?
    .map_err(|e| format!("応答の読み取りに失敗しました: {e}"))?;

    let parsed = serde_json::from_slice::<Value>(&collected).unwrap_or_else(|_| json!({}));
    Ok((status, parsed))
}

#[derive(Clone)]
pub(in crate::runtime) struct OutboundDelegations {
    state_dir: PathBuf,
    bridge_tx: mpsc::Sender<io::BoxIo>,
    workers: Arc<Mutex<BTreeMap<String, watch::Sender<bool>>>>,
}

impl OutboundDelegations {
    pub fn new(state_dir: PathBuf, bridge_tx: mpsc::Sender<io::BoxIo>) -> Arc<Self> {
        Arc::new(Self {
            state_dir,
            bridge_tx,
            workers: Arc::new(Mutex::new(BTreeMap::new())),
        })
    }

    /// Loads any persisted `active` delegations on boot and starts their outbound tunnels.
    pub fn start_from_disk(self: &Arc<Self>) {
        let Ok(bytes) = fs::read(self.state_dir.join(DELEGATIONS_FILE)) else {
            return;
        };
        let Ok(root) = serde_json::from_slice::<Value>(&bytes) else {
            return;
        };
        let Some(arr) = root.get("delegations").and_then(Value::as_array) else {
            return;
        };
        for item in arr {
            if item.get("status").and_then(Value::as_str) != Some("active") {
                continue;
            }
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            let Some(url) = item.get("url").and_then(Value::as_str) else {
                continue;
            };
            let Some(machine_id) = item
                .get("machineId")
                .and_then(Value::as_str)
                .and_then(|s| Uuid::parse_str(s).ok())
            else {
                continue;
            };
            let Some(secret) = item.get("secret").and_then(Value::as_str) else {
                continue;
            };
            self.spawn_worker(id.to_owned(), url.to_owned(), machine_id, secret.to_owned());
        }
    }

    pub fn spawn_worker(
        self: &Arc<Self>,
        delegation_id: String,
        base_url: String,
        machine_id: Uuid,
        secret: String,
    ) {
        let (stop_tx, mut stop_rx) = watch::channel(false);
        if let Ok(mut guard) = self.workers.lock() {
            if let Some(prev) = guard.insert(delegation_id.clone(), stop_tx) {
                prev.send_replace(true);
            }
        }
        let bridge_tx = self.bridge_tx.clone();
        let state_dir = self.state_dir.clone();
        let id_clone = delegation_id.clone();
        tokio::spawn(async move {
            let mut backoff_secs = 1u64;
            loop {
                if *stop_rx.borrow() {
                    break;
                }
                match run_outbound_once(&base_url, machine_id, &secret, &bridge_tx, &mut stop_rx)
                    .await
                {
                    OutboundOutcome::Stopped => break,
                    OutboundOutcome::Revoked => {
                        mark_delegation_status(&state_dir, &id_clone, "revoked");
                        break;
                    }
                    OutboundOutcome::Disconnected { was_connected } => {
                        if was_connected {
                            backoff_secs = 1;
                        }
                        tokio::select! {
                            _ = stop_rx.changed() => break,
                            _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
                        }
                        backoff_secs = (backoff_secs * 2).min(15);
                    }
                }
            }
        });
    }

    pub fn stop_worker(&self, delegation_id: &str) {
        if let Ok(mut guard) = self.workers.lock() {
            if let Some(stop) = guard.remove(delegation_id) {
                stop.send_replace(true);
            }
        }
    }

    pub fn stop_all(&self) {
        if let Ok(mut guard) = self.workers.lock() {
            for (_, stop) in std::mem::take(&mut *guard) {
                stop.send_replace(true);
            }
        }
    }
}

enum OutboundOutcome {
    Stopped,
    Revoked,
    Disconnected { was_connected: bool },
}

fn mark_delegation_status(state_dir: &Path, delegation_id: &str, status: &str) {
    let path = state_dir.join(DELEGATIONS_FILE);
    let Ok(bytes) = fs::read(&path) else {
        return;
    };
    let Ok(mut root) = serde_json::from_slice::<Value>(&bytes) else {
        return;
    };
    let Some(arr) = root.get_mut("delegations").and_then(Value::as_array_mut) else {
        return;
    };
    for item in arr.iter_mut() {
        if item.get("id").and_then(Value::as_str) == Some(delegation_id) {
            if let Some(obj) = item.as_object_mut() {
                obj.insert("status".into(), Value::String(status.into()));
            }
        }
    }
    if let Ok(out) = serde_json::to_vec(&root) {
        let _ = atomic_write_private(&path, &out);
    }
}

async fn run_outbound_once(
    base_url: &str,
    machine_id: Uuid,
    secret: &str,
    bridge_tx: &mpsc::Sender<io::BoxIo>,
    stop_rx: &mut watch::Receiver<bool>,
) -> OutboundOutcome {
    let Ok(mut url) = Url::parse(base_url.trim()) else {
        return OutboundOutcome::Disconnected {
            was_connected: false,
        };
    };
    let ws_scheme = match url.scheme() {
        "https" | "wss" => "wss",
        "http" | "ws" => "ws",
        _ => {
            return OutboundOutcome::Disconnected {
                was_connected: false,
            };
        }
    };
    let _ = url.set_scheme(ws_scheme);
    url.set_path("/api/v1/machines/reverse/tunnel");
    url.set_query(None);
    url.set_fragment(None);

    let stream = match connect_tcp_or_tls(&url).await {
        Ok(s) => s,
        Err(_) => {
            return OutboundOutcome::Disconnected {
                was_connected: false,
            };
        }
    };

    let Ok(mut req) = url.as_str().into_client_request() else {
        return OutboundOutcome::Disconnected {
            was_connected: false,
        };
    };
    if let (Ok(id_val), Ok(sec_val)) = (
        HeaderValue::from_str(&machine_id.to_string()),
        HeaderValue::from_str(secret),
    ) {
        req.headers_mut()
            .insert(HeaderName::from_static("x-soda-machine-id"), id_val);
        req.headers_mut()
            .insert(HeaderName::from_static("x-soda-reverse-secret"), sec_val);
    }

    let ws = match tokio::time::timeout(
        Duration::from_secs(10),
        tokio_tungstenite::client_async(req, stream),
    )
    .await
    {
        Ok(Ok((ws, _))) => ws,
        Ok(Err(tokio_tungstenite::tungstenite::Error::Http(resp)))
            if matches!(resp.status().as_u16(), 401 | 403 | 404) =>
        {
            return OutboundOutcome::Revoked;
        }
        _ => {
            return OutboundOutcome::Disconnected {
                was_connected: false,
            };
        }
    };

    let (bridge_half, mut pump_half) = tokio::io::duplex(DUPLEX_BUF);
    if bridge_tx.send(Box::new(bridge_half)).await.is_err() {
        return OutboundOutcome::Stopped;
    }

    let (mut ws_tx, mut ws_rx) = ws.split();
    let mut buf = vec![0u8; MAX_FRAME_READ];
    let mut ping = tokio::time::interval(Duration::from_secs(15));
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = stop_rx.changed() => {
                let _ = ws_tx.send(TungMsg::Close(None)).await;
                let _ = pump_half.shutdown().await;
                return OutboundOutcome::Stopped;
            }
            _ = ping.tick() => {
                if ws_tx.send(TungMsg::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
            incoming = ws_rx.next() => {
                match incoming {
                    Some(Ok(TungMsg::Binary(data))) => {
                        if pump_half.write_all(&data).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(TungMsg::Ping(payload))) => {
                        if ws_tx.send(TungMsg::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(TungMsg::Pong(_))) => {}
                    _ => break,
                }
            }
            read = pump_half.read(&mut buf) => {
                match read {
                    Ok(0) | Err(_) => {
                        let _ = ws_tx.send(TungMsg::Close(None)).await;
                        break;
                    }
                    Ok(n) => {
                        if ws_tx.send(TungMsg::Binary(buf[..n].to_vec().into())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }
    }
    let _ = pump_half.shutdown().await;
    OutboundOutcome::Disconnected {
        was_connected: true,
    }
}
