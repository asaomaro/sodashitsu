//! One admitted desktop source with a bounded text clipboard lane.
#[cfg(target_os = "linux")]
mod frame;
#[cfg(target_os = "linux")]
mod framer;
#[cfg(target_os = "linux")]
mod helper;
#[cfg(target_os = "linux")]
pub(in crate::runtime) mod line_writer;
#[cfg(target_os = "linux")]
mod session;
pub(in crate::runtime) mod settings;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(in crate::runtime) mod slot;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod windows;
#[cfg(target_os = "linux")]
pub(in crate::runtime) mod worker;

use crate::runtime::{Shared, http};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use axum::extract::ws::WebSocketUpgrade;
#[cfg(target_os = "linux")]
use axum::extract::ws::{Message, WebSocket};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
};
#[cfg(target_os = "linux")]
use futures_util::{Sink, Stream, StreamExt, future::poll_fn};
use serde::Serialize;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sodashitsu_protocol::desktop_view;
#[cfg(target_os = "linux")]
use sodashitsu_protocol::desktop_view::ViewerMessage;
use sodashitsu_protocol::desktop_view::{SetPolicy, SettingsSnapshot};
use std::sync::Arc;
#[cfg(target_os = "linux")]
use std::{pin::Pin, task::Poll, time::Duration};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use tokio::sync::Semaphore;

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(super) struct Owner {
    source: Arc<Semaphore>,
}
#[cfg(any(target_os = "linux", target_os = "windows"))]
impl Default for Owner {
    fn default() -> Self {
        Self {
            source: Arc::new(Semaphore::new(1)),
        }
    }
}
#[cfg(any(target_os = "linux", target_os = "windows"))]
impl Owner {
    /// A returned permit proves the blocking worker finished child/group/pipe drain.
    pub(super) async fn drained(&self) -> bool {
        self.source.acquire().await.is_ok()
    }
}
fn fail(status: StatusCode) -> Response {
    http::failure(status)
}
#[derive(Serialize)]
struct SettingsReply {
    #[serde(flatten)]
    snapshot: SettingsSnapshot,
    #[serde(rename = "canConfigure")]
    can_configure: bool,
    supported: bool,
    #[serde(rename = "nativePlatform")]
    native_platform: &'static str,
}
#[cfg(target_os = "linux")]
fn is_wsl_windows_host() -> bool {
    let is_wsl = std::env::var_os("WSL_DISTRO_NAME").is_some_and(|v| !v.is_empty())
        || std::env::var_os("WSL_INTEROP").is_some_and(|v| !v.is_empty());
    is_wsl && std::path::Path::new(windows::WSL_POWERSHELL).is_file()
}

fn settings_reply(snapshot: SettingsSnapshot, can_configure: bool) -> Response {
    #[cfg(target_os = "linux")]
    let native_platform = if is_wsl_windows_host() {
        "windows"
    } else {
        worker::native_platform()
    };
    #[cfg(target_os = "windows")]
    let native_platform = "windows";
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    let native_platform = "unsupported";
    axum::response::IntoResponse::into_response(Json(SettingsReply {
        snapshot,
        can_configure,
        supported: native_platform != "unsupported",
        native_platform,
    }))
}

/// Settings may be changed only by the directly accepted loopback peer. A
/// bridge actor can never assert this fact or supply it in the body.
pub(super) async fn get_settings(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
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
    let local = !shared.is_actor()
        && peer.is_some_and(|axum::Extension(peer)| peer.is_local_settings(&headers));
    match shared.desktop_settings.get(&grant) {
        Ok(value) => settings_reply(value, local && grant.normal_session()),
        Err(_) => fail(StatusCode::FORBIDDEN),
    }
}
/// The spawned settler owns the actual connection lease until the accepted
/// worker receipt resolves, even if the HTTP response future is dropped.
pub(in crate::runtime) fn settle_settings(
    receipt: tokio::sync::oneshot::Receiver<super::Result<SettingsSnapshot>>,
    lease: super::lifecycle::ClientLease,
) -> tokio::task::JoinHandle<(
    std::result::Result<super::Result<SettingsSnapshot>, tokio::sync::oneshot::error::RecvError>,
    super::lifecycle::ClientLease,
)> {
    tokio::spawn(async move { (receipt.await, lease) })
}
pub(super) async fn set_settings(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
    Json(change): Json<SetPolicy>,
) -> Response {
    let local = !shared.is_actor()
        && peer.is_some_and(|axum::Extension(peer)| peer.is_local_settings(&headers));
    let Some(secret) = http::session(&headers, &shared) else {
        return fail(StatusCode::UNAUTHORIZED);
    };
    let Ok(lease) = shared.clients.register(&shared.auth, secret) else {
        return fail(StatusCode::UNAUTHORIZED);
    };
    let Ok(grant) = lease.grant(&shared.auth) else {
        return fail(StatusCode::UNAUTHORIZED);
    };
    let receipt = match shared.desktop_settings.change(grant.clone(), change, local) {
        Ok(receipt) => receipt,
        Err(super::Error::Busy) => return fail(StatusCode::TOO_MANY_REQUESTS),
        Err(super::Error::InvalidState) => return fail(StatusCode::BAD_REQUEST),
        Err(super::Error::Unauthorized) => return fail(StatusCode::FORBIDDEN),
        Err(_) => return fail(StatusCode::SERVICE_UNAVAILABLE),
    };
    // Dropping this JoinHandle detaches the settler. A live observer receives
    // the lease back and holds it through the current-session metadata check.
    let settled = settle_settings(receipt, lease);
    match settled.await {
        Ok((Ok(Ok(value)), _lease)) => settings_reply(value, local && grant.normal_session()),
        Ok((Ok(Err(super::Error::Conflict)), _lease)) => fail(StatusCode::CONFLICT),
        Ok((Ok(Err(super::Error::Unauthorized)), _lease)) => fail(StatusCode::FORBIDDEN),
        // A failed write or lost receipt may have reached the rename. The
        // native Client treats this 5xx mutation outcome as unknown.
        _ => fail(StatusCode::SERVICE_UNAVAILABLE),
    }
}
#[cfg(target_os = "windows")]
pub(super) async fn websocket(
    upgrade: WebSocketUpgrade,
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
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
    let endpoint_fingerprint = headers
        .get("x-soda-desktop-fingerprint")
        .and_then(|v| v.to_str().ok());
    if !super::web_extras::desktop_endpoint_allows(shared.files.directory(), endpoint_fingerprint) {
        return fail(StatusCode::FORBIDDEN);
    }
    let Ok(permit) = shared.desktop_owner.source.clone().try_acquire_owned() else {
        return fail(StatusCode::CONFLICT);
    };
    let maximum = desktop_view::JPEG_BYTES + desktop_view::HEADER_BYTES + 2;
    let upgrade = upgrade
        .protocols(["soda.v1"])
        .read_buffer_size(4096)
        .write_buffer_size(0)
        .max_message_size(desktop_view::CLIPBOARD_BYTES)
        .max_frame_size(desktop_view::CLIPBOARD_BYTES)
        .max_write_buffer_size(maximum + 8192);
    if upgrade.selected_protocol().map(|p| p.as_bytes()) != Some(b"soda.v1") {
        return fail(StatusCode::BAD_REQUEST);
    }
    upgrade.on_upgrade(move |socket| async move {
        windows::run_windows(socket, shared, grant, permit).await;
        drop(lease);
    })
}
#[cfg(target_os = "linux")]
pub(super) async fn websocket(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    desktop_slot: Option<axum::Extension<slot::WriteSlot>>,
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
    let remote = shared.actor.is_some();
    if remote != desktop_slot.is_some() {
        return fail(StatusCode::FORBIDDEN);
    }
    let endpoint_fingerprint = headers
        .get("x-soda-desktop-fingerprint")
        .and_then(|v| v.to_str().ok());
    if !super::web_extras::desktop_endpoint_allows(shared.files.directory(), endpoint_fingerprint) {
        return fail(StatusCode::FORBIDDEN);
    }
    let maximum = desktop_view::JPEG_BYTES + desktop_view::HEADER_BYTES + 2;
    let upgrade = upgrade
        .protocols(["soda.v1"])
        .read_buffer_size(4096)
        .write_buffer_size(0)
        .max_message_size(desktop_view::CLIPBOARD_BYTES)
        .max_frame_size(desktop_view::CLIPBOARD_BYTES)
        .max_write_buffer_size(maximum + 8192);
    if upgrade.selected_protocol().map(|p| p.as_bytes()) != Some(b"soda.v1") {
        return fail(StatusCode::BAD_REQUEST);
    }
    if is_wsl_windows_host() {
        let settings = shared.desktop_settings.observe_current();
        let snapshot = settings.borrow().clone();
        let Some((gate, permit)) = worker::SourceGate::admit(
            grant.clone(),
            shared.actor.as_ref().map(|v| v.downgrade()),
            settings,
            snapshot,
            shared.desktop_settings.observe_availability(),
            shared.desktop_settings.observe_source_generation(),
            || shared.desktop_owner.source.clone().try_acquire_owned().ok(),
        ) else {
            return fail(StatusCode::CONFLICT);
        };
        if let Some(axum::Extension(slot)) = desktop_slot {
            if !slot.arm(gate) {
                return fail(StatusCode::CONFLICT);
            }
        }
        return upgrade.on_upgrade(move |socket| async move {
            windows::run_windows(socket, shared, grant, permit).await;
            drop(lease);
        });
    }
    upgrade.on_upgrade(move |socket| async move {
        run(socket, shared, grant, desktop_slot.map(|v| v.0)).await;
        drop(lease);
    })
}
#[cfg(target_os = "linux")]
async fn send(
    socket: &mut WebSocket,
    gate: &worker::SourceGate,
    bridged: bool,
    message: Message,
) -> Result<(), ()> {
    // B's installed mux slot performs the physical poll under this same gate;
    // do not re-enter it while polling the bridge socket. For local sockets,
    // hold the gate across start_send and every physical flush poll.
    if bridged {
        if gate.publish(|| ()).is_none() {
            return Err(());
        }
        return tokio::time::timeout(Duration::from_secs(5), socket.send(message))
            .await
            .map_err(|_| ())?
            .map_err(|_| ());
    }
    let mut message = Some(message);
    tokio::time::timeout(Duration::from_secs(5), async {
        poll_fn(|cx| {
            gate.publish(|| {
                let mut socket = Pin::new(&mut *socket);
                match socket.as_mut().poll_ready(cx) {
                    Poll::Ready(Ok(())) => {}
                    Poll::Ready(Err(_)) => return Poll::Ready(Err(())),
                    Poll::Pending => return Poll::Pending,
                }
                Poll::Ready(
                    socket
                        .start_send(message.take().expect("one desktop message"))
                        .map_err(|_| ()),
                )
            })
            .unwrap_or(Poll::Ready(Err(())))
        })
        .await?;
        poll_fn(|cx| {
            gate.publish(|| {
                Pin::new(&mut *socket)
                    .poll_flush(cx)
                    .map(|r| r.map_err(|_| ()))
            })
            .unwrap_or(Poll::Ready(Err(())))
        })
        .await
    })
    .await
    .map_err(|_| ())?
}
#[cfg(target_os = "linux")]
async fn read(
    socket: &mut WebSocket,
    gate: &worker::SourceGate,
    bridged: bool,
) -> Option<Result<Message, axum::Error>> {
    // Tungstenite may flush queued data while reading control frames. Guard
    // local reads too; bridge reads rely on its already-installed mux fence.
    if bridged {
        return socket.next().await;
    }
    poll_fn(|cx| {
        gate.publish(|| Pin::new(&mut *socket).poll_next(cx))
            .unwrap_or(Poll::Ready(None))
    })
    .await
}
#[cfg(target_os = "linux")]
async fn initial_failure(socket: &mut WebSocket, message: &str) {
    let _ = tokio::time::timeout(
        Duration::from_secs(2),
        socket.send(Message::Text(
            serde_json::json!({"type":"error","message":message})
                .to_string()
                .into(),
        )),
    )
    .await;
}
#[cfg(target_os = "linux")]
async fn run(
    mut socket: WebSocket,
    shared: Arc<Shared>,
    grant: super::lifecycle::ConnectionGrant,
    slot: Option<slot::WriteSlot>,
) {
    let initial = tokio::time::timeout(Duration::from_secs(5), socket.next()).await;
    let Some(Ok(Message::Text(text))) = initial.ok().flatten() else {
        return;
    };
    let Ok(ViewerMessage::Start { options, .. }) = ViewerMessage::parse(text.as_bytes()) else {
        return;
    };
    let settings = shared.desktop_settings.observe_current();
    let snapshot = settings.borrow().clone();
    let Some((gate, permit)) = worker::SourceGate::admit(
        grant,
        shared.actor.as_ref().map(|v| v.downgrade()),
        settings,
        snapshot.clone(),
        shared.desktop_settings.observe_availability(),
        shared.desktop_settings.observe_source_generation(),
        || shared.desktop_owner.source.clone().try_acquire_owned().ok(),
    ) else {
        initial_failure(
            &mut socket,
            "接続先のデスクトップ共有は利用できないか使用中です",
        )
        .await;
        return;
    };
    if let Some(slot) = &slot {
        if !slot.arm(gate.clone()) {
            return;
        }
    }
    let allow_audio_backend =
        snapshot.policy.allow_audio && worker::native_platform() == "linux-x11";
    let mut worker = worker::start(permit, gate.clone());
    if !worker.send(worker::HelperCommand::Configure {
        options: options.clone(),
        allow_input: snapshot.policy.allow_input,
        allow_clipboard: snapshot.policy.allow_clipboard,
        allow_audio: allow_audio_backend,
    }) {
        return;
    }
    let mut state = session::Session::new();
    let mut expected = 1u64;
    let bridged = slot.is_some();
    let mut tick = tokio::time::interval(Duration::from_millis(200));
    let result = loop {
        tokio::select! {
            _=tick.tick()=>{
                if gate.publish(||()).is_none(){break Err(())}
                if let Some(pending) = state.clipboard_pending() {
                    if let Some(expired) = state.clipboard_expire(pending.helper_id, pending.generation, std::time::Instant::now()) {
                        worker.clipboard_retire(expired.helper_id, expired.generation);
                        if send(&mut socket,&gate,bridged,Message::Text(serde_json::json!({"type":"clipboard_result","id":expired.browser_id,"ok":false}).to_string().into())).await.is_err(){break Err(())}
                    }
                }
            },
            _=&mut worker.drained=>break Err(()),
            next=read(&mut socket,&gate,bridged)=>{
                let Some(Ok(Message::Text(text)))=next else{break Err(())};
                let Ok(input)=ViewerMessage::parse(text.as_bytes()) else{break Err(())};
                let queued=match input {
                    ViewerMessage::Ack{seq}=>state.ack(seq).is_ok()&&worker.send(worker::HelperCommand::Ack{seq}),
                    ViewerMessage::Input{seq,input}=>state.input(seq).is_ok()&&worker.send(worker::HelperCommand::Input{seq,input}),
                    ViewerMessage::Control{enabled:true}=>match state.control(true){Ok(seq)=>worker.send(worker::HelperCommand::Control{seq,enabled:true}),Err(_)=>false},
                    ViewerMessage::Control{enabled:false}|ViewerMessage::Release=>match state.release(){Ok(Some(seq))=>worker.release(seq),Ok(None)=>true,Err(_)=>false},
                    ViewerMessage::ClipboardGrant{enabled}=>{
                        match state.clipboard_grant(enabled) {
                            Ok((generation, granted)) => {
                                let queued = worker.clipboard_grant(generation, granted);
                                if queued && send(&mut socket,&gate,bridged,Message::Text(serde_json::json!({"type":"clipboard_state","enabled":granted}).to_string().into())).await.is_ok() { true } else { false }
                            }, Err(_)=>false,
                        }
                    },
                    ViewerMessage::AudioControl{enabled}=>{
                        match state.audio_control(enabled) {
                            Ok((generation, effective)) => {
                                if !state.audio_capable() {
                                    let status = if enabled { "unavailable" } else { "stopped" };
                                    send(&mut socket,&gate,bridged,Message::Text(serde_json::json!({"type":"audio_status","state":status}).to_string().into())).await.is_ok()
                                } else {
                                    worker.send(worker::HelperCommand::AudioControl { enabled: effective, generation })
                                }
                            }
                            Err(_) => false,
                        }
                    },
                    ViewerMessage::Clipboard{id,operation,text}=>{
                        if operation == desktop_view::ClipboardOperation::Cancel {
                            if let Some(pending) = state.clipboard_pending().filter(|pending| pending.browser_id == id) {
                                state.clipboard_cancel(id); worker.clipboard_retire(pending.helper_id, pending.generation);
                            }
                            true
                        } else {
                            let now = std::time::Instant::now();
                            let deadline = now + Duration::from_secs(1);
                            let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().and_then(|d| u64::try_from(d.as_millis()).ok()).and_then(|n| n.checked_add(1000)).filter(|n| *n <= desktop_view::MAX_SAFE);
                            match wall {
                                Some(expires) => match state.clipboard_begin(id, operation, deadline) {
                                    Ok(pending) => worker.clipboard_operation(pending.helper_id, pending.generation, expires, operation, text, deadline),
                                    Err(_) => send(&mut socket,&gate,bridged,Message::Text(serde_json::json!({"type":"clipboard_result","id":id,"ok":false}).to_string().into())).await.is_ok(),
                                },
                                None => send(&mut socket,&gate,bridged,Message::Text(serde_json::json!({"type":"clipboard_result","id":id,"ok":false}).to_string().into())).await.is_ok(),
                            }
                        }
                    },
                    ViewerMessage::Stop=>break Ok(()),ViewerMessage::Start{..}=>false,
                };
                if !queued{break Err(())}
            },
            event=worker.output.recv()=>{
                let Some(event)=event else{break Err(())};
                match event {
                    worker::Event::Failed=>break Err(()),
                    worker::Event::Sent(_,result) if result!=line_writer::Outcome::Sent=>break Err(()),
                    worker::Event::Sent(_,_)=>{},
                    worker::Event::Discarded(worker::CommandKind::Input(seq))=>if state.discard_input(seq).is_err(){break Err(())},
                    worker::Event::Discarded(worker::CommandKind::Control(seq))=>if state.discard_control(seq).is_err(){break Err(())},
                    worker::Event::Discarded(worker::CommandKind::Clipboard(id))=>{
                        if let Some(expected) = state.clipboard_pending().filter(|pending| pending.helper_id == id) {
                            if let Some(pending) = state.clipboard_discard_helper(id, expected.generation) {
                                worker.clipboard_retire(id, pending.generation);
                                if send(&mut socket,&gate,bridged,Message::Text(serde_json::json!({"type":"clipboard_result","id":pending.browser_id,"ok":false}).to_string().into())).await.is_err(){break Err(())}
                            }
                        }
                    },
                    worker::Event::Discarded(worker::CommandKind::ClipboardControl(_))=>{},
                    worker::Event::Discarded(_)=>break Err(()),
                    worker::Event::Line(line)=>{
                        let Ok(message)=helper::parse(&line,options.width,expected,snapshot.policy.allow_input,snapshot.policy.allow_clipboard,allow_audio_backend) else{break Err(())};
                        let outgoing=match message {
                            helper::Message::Ready{title,width,height,backend,allow_input,allow_clipboard,allow_audio,capabilities,extended_input}=>{
                                if state.ready(snapshot.policy.allow_input,allow_input).is_err() || state.clipboard_ready(snapshot.policy.allow_clipboard,allow_clipboard).is_err() || state.audio_ready(allow_audio_backend,allow_audio).is_err(){break Err(())}
                                Some(Message::Text(serde_json::json!({"type":"ready","title":title,"width":width,"height":height,"backend":backend,"allowInput":allow_input,"allowClipboard":allow_clipboard,"allowAudio":allow_audio,"inputCapabilities":capabilities,"extendedInput":extended_input}).to_string().into()))
                            },
                            helper::Message::Frame{seq,packet}=>{
                                if state.frame(seq).is_err(){break Err(())}expected=match expected.checked_add(1){Some(v)=>v,None=>break Err(())};Some(Message::Binary(packet.into()))
                            },
                            helper::Message::Audio{generation,packet}=>{
                                if state.audio_enabled() && generation == state.audio_generation() {
                                    Some(Message::Binary(packet.into()))
                                } else {
                                    None
                                }
                            },
                            helper::Message::AudioStatus{state: audio_state}=>{
                                Some(Message::Text(serde_json::json!({"type":"audio_status","state":audio_state}).to_string().into()))
                            },
                            helper::Message::Control{seq,enabled}=>{
                                match state.control_ack(seq,enabled) {
                                    Ok(Some(enabled))=>Some(Message::Text(serde_json::json!({"type":"control","enabled":enabled}).to_string().into())),
                                    Ok(None)=>None,
                                    Err(_)=>break Err(()),
                                }
                            },
                            helper::Message::InputAck(seq)=>{
                                if state.input_ack(seq).is_err(){break Err(())}
                                Some(Message::Text(serde_json::json!({"type":"input_ack","seq":seq}).to_string().into()))
                            },
                            helper::Message::ClipboardResult(mut result)=>{
                                let received_at = std::time::Instant::now();
                                let matching = state.clipboard_pending().filter(|pending| pending.helper_id == result.id);
                                if let Some(pending) = matching {
                                    worker.clipboard_retire(result.id, pending.generation);
                                    if let Some(expired) = state.clipboard_expire(result.id, pending.generation, received_at) {
                                        if send(&mut socket,&gate,bridged,Message::Text(serde_json::json!({"type":"clipboard_result","id":expired.browser_id,"ok":false}).to_string().into())).await.is_err(){break Err(())}
                                    }
                                }
                                if let Some(pending) = state.clipboard_take(result.id, received_at) {
                                    let shape_ok = if pending.operation == desktop_view::ClipboardOperation::Read { !result.ok || result.text.is_some() } else { result.text.is_none() };
                                    if !shape_ok { break Err(()) }
                                    result.id = pending.browser_id;
                                    let text = match serde_json::to_string(&result) { Ok(text)=>text, Err(_)=>break Err(()) };
                                    let time = pending.deadline.saturating_duration_since(std::time::Instant::now()).min(Duration::from_secs(5));
                                    if !matches!(tokio::time::timeout(time, send(&mut socket,&gate,bridged,Message::Text(text.into()))).await, Ok(Ok(()))){break Err(())}
                                }
                                None
                            },
                            helper::Message::Idle=>None,helper::Message::Failure=>break Err(()),
                        };
                        if let Some(message)=outgoing {if send(&mut socket,&gate,bridged,message).await.is_err(){break Err(())}}
                    }
                }
            }
        }
    };
    // Retire before any closing await: old queued input cannot be written
    // after the run loop decides to stop. No unfenced error publication.
    state.close();
    worker.stop();
    let _ = result;
    // Do not await here: worker owns its permit and ChildGroup until real drain.
}
