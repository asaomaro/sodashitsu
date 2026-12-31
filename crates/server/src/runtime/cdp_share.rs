//! Dedicated CDP relay; external companion is a user-run client, never a child.
pub(in crate::runtime) mod authority;
pub(in crate::runtime) mod devices;
pub(in crate::runtime) mod launcher;
pub(in crate::runtime) mod owner;
use crate::runtime::{Shared, http};
use axum::{
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode},
    response::Response,
};
use futures_util::{Sink, Stream, StreamExt, future::poll_fn};
use sodashitsu_protocol::desktop_cdp::{self, Bridge, Viewer};
use std::{
    pin::Pin,
    sync::{Arc, Mutex},
    task::Poll,
    time::Duration,
};
use tokio::sync::mpsc;

pub(super) struct Service {
    pub(in crate::runtime) owner: Arc<owner::Owner>,
}
impl Service {
    pub async fn load(
        files: Arc<super::storage::StateFiles>,
        soda_origin: String,
    ) -> super::Result<Arc<Self>> {
        let state_dir = files.directory().to_owned();
        let launcher = launcher::Launcher::new(state_dir, soda_origin);
        Ok(Arc::new(Self {
            owner: owner::Owner::new_with_launcher(
                devices::Store::load(files).await?,
                Some(launcher),
            ),
        }))
    }
    pub fn stop(&self) {
        self.owner.stop_all()
    }
    pub async fn shutdown(&self) -> super::Result<()> {
        self.stop();
        self.owner.stop_all_bridges().await;
        self.owner.store.shutdown().await?;
        let _permits = self
            .owner
            .peers
            .clone()
            .acquire_many_owned(64)
            .await
            .map_err(|_| super::Error::Closed)?;
        Ok(())
    }
}
fn fail(status: StatusCode) -> Response {
    http::failure(status)
}
/// Browser cookie and current actor are bound to a dedicated viewer socket.
pub(super) async fn viewer(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    slot: Option<axum::Extension<authority::WriteSlot>>,
    upgrade: WebSocketUpgrade,
) -> Response {
    let Some(secret) = http::session(&headers, &shared) else {
        return fail(StatusCode::UNAUTHORIZED);
    };
    let Ok(lease) = shared.clients.register(&shared.auth, secret) else {
        return fail(StatusCode::UNAUTHORIZED);
    };
    let Ok(grant) = lease.grant(&shared.auth) else {
        return fail(StatusCode::UNAUTHORIZED);
    };
    let bridged = shared.actor.is_some();
    if bridged != slot.is_some() {
        return fail(StatusCode::FORBIDDEN);
    }
    if !super::web_extras::load_vscode_permissions(shared.files.directory()).enabled {
        return fail(StatusCode::FORBIDDEN);
    }
    let Ok(permit) = shared.cdp.owner.peers.clone().try_acquire_owned() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE);
    };
    let upgrade = upgrade
        .protocols(["soda.v1"])
        .read_buffer_size(4096)
        .write_buffer_size(0)
        .max_message_size(desktop_cdp::VIEWER_BYTES)
        .max_frame_size(desktop_cdp::VIEWER_BYTES)
        .max_write_buffer_size(desktop_cdp::WS_BYTES + 8192);
    if upgrade.selected_protocol().map(|v| v.as_bytes()) != Some(b"soda.v1") {
        return fail(StatusCode::BAD_REQUEST);
    }
    upgrade.on_upgrade(move |socket| async move {
        let life =
            authority::ViewerLife::new(grant.clone(), shared.actor.as_ref().map(|a| a.downgrade()));
        let local_slot = slot.map(|s| s.0).unwrap_or_default();
        if !local_slot.arm_viewer(life.clone()) {
            return;
        }
        let (tx, rx) = mpsc::channel(8);
        let lease = Arc::new(lease);
        let owner = shared.cdp.owner.clone();
        let Ok(id) = owner.add_viewer(
            grant,
            lease,
            life.clone(),
            bridged,
            Some(local_slot.clone()),
            tx,
        ) else {
            return;
        };
        if !bridged {
            owner.probe_launch_targets(id);
        }
        run_viewer(socket, owner.clone(), id, life, local_slot, bridged, rx).await;
        owner.remove_viewer(id);
        drop(permit);
    })
}
/// One and only original external companion ingress, with no browser Origin.
pub(super) async fn bridge(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    uri: axum::http::Uri,
    upgrade: WebSocketUpgrade,
) -> Response {
    if uri.query() != Some("role=bridge")
        || shared.actor.is_some()
        || !companion_headers_allowed(&headers)
    {
        return fail(StatusCode::FORBIDDEN);
    }
    let Ok(permit) = shared.cdp.owner.peers.clone().try_acquire_owned() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE);
    };
    let Ok(pending) = shared.cdp.owner.pending.clone().try_acquire_owned() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE);
    };
    // Axum cannot change message limits after upgrade. The common allocation
    // bound is 4 MiB; the first-message *logical* limit is 2048 bytes below.
    let upgrade = upgrade
        .read_buffer_size(4096)
        .write_buffer_size(0)
        .max_message_size(desktop_cdp::WS_BYTES)
        .max_frame_size(desktop_cdp::WS_BYTES)
        .max_write_buffer_size(desktop_cdp::WS_BYTES + 8192);
    upgrade.on_upgrade(move |mut socket| async move {
        let source = Arc::new(Mutex::new(true));
        let (tx, rx) = mpsc::channel(8);
        let (priority, urgent) = mpsc::channel(1);
        let owner = shared.cdp.owner.clone();
        let Ok(id) = owner.add_bridge(source.clone(), tx, priority) else {
            return;
        };
        let initial = tokio::time::timeout(Duration::from_secs(5), socket.next()).await;
        if let Some(Ok(Message::Text(text))) = initial.ok().flatten() {
            if let Ok(message) = Bridge::parse(text.as_bytes(), true) {
                let resume = matches!(&message, Bridge::Resume { .. });
                match owner.first(id, message) {
                    Ok(()) => {
                        run_bridge(socket, owner.clone(), id, source, rx, urgent, pending).await;
                        owner.remove_bridge(id);
                        drop(permit);
                        return;
                    }
                    Err(super::Error::Unauthorized) if resume => {
                        let _ = tokio::time::timeout(
                            Duration::from_secs(1),
                            socket.send(Message::Close(Some(axum::extract::ws::CloseFrame {
                                code: 4403,
                                reason: "device revoked".into(),
                            }))),
                        )
                        .await;
                    }
                    _ => {}
                }
            }
        }
        owner.remove_bridge(id);
        drop(pending);
        drop(permit);
    })
}
async fn send(socket: &mut WebSocket, out: owner::Out, bridged: bool) -> Result<(), ()> {
    let proof = out.proof;
    let mut message = Some(Message::Text(out.text.into()));
    if bridged {
        // The dedicated mux slot owns the actual physical poll guard; avoid
        // re-entering the same grant/source mutexes through OwnedIo.
        if proof.publish(|| ()).is_none() {
            return Err(());
        }
        return tokio::time::timeout(Duration::from_secs(5), socket.send(message.take().unwrap()))
            .await
            .map_err(|_| ())?
            .map_err(|_| ());
    }
    tokio::time::timeout(Duration::from_secs(5), async {
        poll_fn(|cx| {
            proof
                .publish(|| {
                    let mut socket = Pin::new(&mut *socket);
                    match socket.as_mut().poll_ready(cx) {
                        Poll::Pending => return Poll::Pending,
                        Poll::Ready(Err(_)) => return Poll::Ready(Err(())),
                        Poll::Ready(Ok(())) => {}
                    }
                    Poll::Ready(socket.start_send(message.take().unwrap()).map_err(|_| ()))
                })
                .unwrap_or(Poll::Ready(Err(())))
        })
        .await?;
        poll_fn(|cx| {
            proof
                .publish(|| {
                    Pin::new(&mut *socket)
                        .poll_flush(cx)
                        .map(|v| v.map_err(|_| ()))
                })
                .unwrap_or(Poll::Ready(Err(())))
        })
        .await
    })
    .await
    .map_err(|_| ())?
}
async fn read_viewer(
    socket: &mut WebSocket,
    life: &authority::ViewerLife,
    slot: &authority::WriteSlot,
    bridged: bool,
) -> Option<std::result::Result<Message, axum::Error>> {
    if bridged {
        return socket.next().await;
    }
    poll_fn(|cx| {
        if slot.armed() {
            slot.authorize(|| Pin::new(&mut *socket).poll_next(cx))
        } else {
            life.publish(|| Pin::new(&mut *socket).poll_next(cx))
        }
        .unwrap_or(Poll::Ready(None))
    })
    .await
}
async fn run_viewer(
    mut socket: WebSocket,
    owner: Arc<owner::Owner>,
    id: uuid::Uuid,
    life: authority::ViewerLife,
    slot: authority::WriteSlot,
    bridged: bool,
    mut rx: mpsc::Receiver<owner::Out>,
) {
    let mut tick = tokio::time::interval(Duration::from_millis(200));
    let mut window = super::lifecycle::Window::new();
    loop {
        tokio::select! {
            _=tick.tick()=>if owner.expired(id){break},
            message=read_viewer(&mut socket,&life,&slot,bridged)=>{
                let text=match message {Some(Ok(Message::Text(text)))=>text,Some(Ok(Message::Ping(_)|Message::Pong(_)))=>continue,_=>break};
                if !window.take(240){break}let Ok(message)=Viewer::parse(text.as_bytes()) else{break};
                match owner.viewer(id,message){Ok(true)=>{},_=>break}
            },
            out=rx.recv()=>match out {Some(out)=>if send(&mut socket,out,bridged).await.is_err(){break},None=>break},
        }
    }
    life.retire();
}
// Select an already-queued neutralizing off/stop before ordinary control or
// input. The sender is bounded and repeated control-off is coalesced.
pub(in crate::runtime) async fn next_bridge_output(
    normal: &mut mpsc::Receiver<owner::Out>,
    priority: &mut mpsc::Receiver<owner::Out>,
) -> Option<owner::Out> {
    tokio::select! {biased; out=priority.recv()=>out, out=normal.recv()=>out}
}
async fn run_bridge(
    mut socket: WebSocket,
    owner: Arc<owner::Owner>,
    id: uuid::Uuid,
    source: Arc<Mutex<bool>>,
    mut rx: mpsc::Receiver<owner::Out>,
    mut urgent: mpsc::Receiver<owner::Out>,
    pending: tokio::sync::OwnedSemaphorePermit,
) {
    let mut pending = Some(pending);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut tick = tokio::time::interval(Duration::from_millis(200));
    let mut heartbeat = tokio::time::interval(Duration::from_secs(10));
    let mut alive = true;
    loop {
        tokio::select! {
            _=heartbeat.tick()=>{
                if !alive{break}alive=false;
                if !matches!(tokio::time::timeout(Duration::from_secs(1),socket.send(Message::Ping(Vec::new().into()))).await,Ok(Ok(()))){break}
            },
            _=tick.tick()=>{
                if owner.source_revoked(id) {
                    let _=tokio::time::timeout(Duration::from_secs(1),socket.send(Message::Close(Some(axum::extract::ws::CloseFrame{code:4403,reason:"device forgotten".into()})))).await;
                    break
                }
                if !owner.source_current(id){break}
                if owner.source_authenticated(id){pending.take();} else if std::time::Instant::now()>=deadline {break}
            },
            message=poll_fn(|cx|{let live=match source.lock(){Ok(v)=>v,Err(_)=>return Poll::Ready(None)};if !*live{return Poll::Ready(None)}Pin::new(&mut socket).poll_next(cx)})=>{
                let text=match message {Some(Ok(Message::Text(text)))=>text,Some(Ok(Message::Pong(_)))=>{alive=true;continue},Some(Ok(Message::Ping(_)))=>continue,_=>break};
                if !owner.source_authenticated(id) {if text.len()>desktop_cdp::FIRST_BYTES{break}break}
                let Ok(message)=Bridge::parse(text.as_bytes(),false) else{break};if owner.bridge(id,message).is_err(){break}
            },
            out=next_bridge_output(&mut rx,&mut urgent)=>match out {
                Some(out)=>{if out.proof.obsolete(){continue}if send(&mut socket,out,false).await.is_err(){break}},
                None=>break,
            },
        }
    }
    if let Ok(mut live) = source.lock() {
        *live = false
    }
}

fn companion_headers_allowed(headers: &axum::http::HeaderMap) -> bool {
    !headers.contains_key("origin") && !headers.contains_key("cookie")
}
#[cfg(test)]
mod companion_header_tests {
    #[test]
    fn cookie_presence_rejected_even_if_empty() {
        let mut headers = axum::http::HeaderMap::new();
        assert!(super::companion_headers_allowed(&headers));
        headers.insert("cookie", axum::http::HeaderValue::from_static(""));
        assert!(!super::companion_headers_allowed(&headers));
        headers.remove("cookie");
        headers.insert(
            "origin",
            axum::http::HeaderValue::from_static("https://example.test"),
        );
        assert!(!super::companion_headers_allowed(&headers));
    }
}
