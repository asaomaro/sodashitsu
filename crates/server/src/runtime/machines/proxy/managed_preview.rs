//! Own one bridge-only WebSocket and its retirement acknowledgement.
use super::{Boundary, ConnectionGrant, HEADER_BYTES, Scope, websocket};
use crate::runtime::{
    Error, Result,
    bridge::{
        mux::{PhysicalWrite, SendFence},
        stream::PeerStatus,
    },
    caller::CallerGrant,
    http::preview_origin::{MANAGED_HEADER, ManagedChannel, PreviewOrigin},
    lifecycle::RunSendGate,
    preview_stream::io::HandshakeIo,
};
use sodashitsu_machines::control::ChannelKind;
use sodashitsu_management_client::{Method, Socket};
use sodashitsu_protocol::web_preview::managed::{BINDING_RETIRED, Description, Select};
use std::{future::Future, pin::Pin, sync::Arc, time::Duration};
use tokio::time::Instant;
use tokio_tungstenite::{client_async_with_config, tungstenite::protocol::WebSocketConfig};

const HANDSHAKE: Duration = Duration::from_secs(5);
type Retired = Pin<Box<dyn Future<Output = bool> + Send>>;
type Ended = Pin<Box<dyn Future<Output = ()> + Send>>;
pub(in crate::runtime) type Rpc = Socket<HandshakeIo<Boundary>>;

pub(in crate::runtime) struct Channel {
    socket: Option<Rpc>,
    peer_ended: Ended,
    peer: PeerStatus,
    retired: Retired,
    scope: Scope,
}

impl Channel {
    pub(in crate::runtime) async fn connect(
        scope: Scope,
        caller: CallerGrant,
        owner: ConnectionGrant,
        live: Arc<RunSendGate>,
        issued: Arc<RunSendGate>,
        origin: PreviewOrigin,
        purpose: ManagedChannel,
    ) -> Result<Self> {
        let deadline = Instant::now() + HANDSHAKE;
        let mut request = websocket::peer_request(Some(origin))?;
        let purpose = match purpose {
            ManagedChannel::Inspect => "inspect-v1",
            ManagedChannel::Helper => "helper-v1",
        };
        request.headers_mut().insert(
            MANAGED_HEADER,
            axum::http::HeaderValue::from_static(purpose),
        );
        let stream = match scope.begin_channel(&caller, ChannelKind::Ws).await {
            Ok(stream) => stream,
            Err(error) => {
                let _ = scope.failed_open_drained(error).await;
                return Err(error);
            }
        };
        let peer = stream.peer_status();
        let peer_ended = Box::pin(stream.peer_ended());
        let retired = Box::pin(stream.retired());
        let fence = Arc::new(SendFence {
            check: Box::new({
                let scope = scope.clone();
                let caller = caller.clone();
                let owner = owner.clone();
                let live = live.clone();
                let issued = issued.clone();
                move || {
                    scope.with_controller(&caller, &owner, || {
                        issued.while_open(|| live.while_open(|| ()).is_some()) == Some(true)
                    }) == Some(true)
                }
            }),
            physical_write: Some(PhysicalWrite {
                deadline: Some(scope.expires_at()),
                authorize: Box::new({
                    let scope = scope.clone();
                    move |poll| {
                        scope.with_controller_scope(&caller, &owner, || {
                            issued.while_open(|| live.while_open(poll)).flatten()
                        })
                    }
                }),
            }),
            run_gate: None,
            #[cfg(test)]
            after_data_check: None,
        });
        let result = async {
            stream.install_send_fence(&fence)?;
            let boundary = Boundary {
                stream,
                fence: fence.clone(),
            };
            let io = HandshakeIo::new(boundary, HEADER_BYTES);
            let limit = crate::runtime::ws::FRAME_BYTES;
            let config = WebSocketConfig::default()
                .read_buffer_size(4096)
                .write_buffer_size(0)
                .max_write_buffer_size(limit + 8192)
                .max_message_size(Some(limit))
                .max_frame_size(Some(limit));
            let (mut wire, response) = tokio::time::timeout_at(
                deadline,
                client_async_with_config(request, io, Some(config)),
            )
            .await
            .map_err(|_| Error::Unavailable)?
            .map_err(|_| Error::Unavailable)?;
            websocket::accept_upgrade(response.headers(), &fence)?;
            wire.get_mut().established();
            Socket::from_websocket(wire, deadline)
                .await
                .map_err(|_| Error::Unavailable)
        }
        .await;
        let mut channel = Self {
            socket: None,
            peer_ended,
            peer,
            retired,
            scope,
        };
        match result {
            Ok(rpc) => {
                channel.socket = Some(rpc);
                Ok(channel)
            }
            Err(error) => {
                channel.close().await;
                Err(error)
            }
        }
    }

    pub(in crate::runtime) async fn select(
        &mut self,
        selection: Select,
        origin: &PreviewOrigin,
    ) -> Result<Option<Description>> {
        let rpc = self.socket.as_mut().ok_or(Error::Closed)?;
        let reply = match rpc
            .call(
                Method::PreviewSelect,
                selection.value(),
                Instant::now() + HANDSHAKE,
            )
            .await
        {
            Ok(reply) => reply,
            Err(sodashitsu_management_client::CallError::Rejected(code)) => match code.as_str() {
                BINDING_RETIRED => return Ok(None),
                "preview_not_found" => return Err(Error::NotFound),
                "preview_changed" => return Err(Error::Conflict),
                "capacity" => return Err(Error::Busy),
                "authentication_required" => return Err(Error::Unauthorized),
                _ => return Err(Error::Unavailable),
            },
            Err(_) => return Err(Error::Unavailable),
        };
        let description = Description::parse(reply).map_err(|_| Error::Unavailable)?;
        if description.viewer_id != selection.viewer_id || description.origin != origin.as_str() {
            return Err(Error::Conflict);
        }
        Ok(Some(description))
    }

    pub(in crate::runtime) fn rpc(&mut self) -> Result<Rpc> {
        self.socket.take().ok_or(Error::Closed)
    }

    pub(in crate::runtime) fn status(&self) -> PeerStatus {
        self.peer.clone()
    }

    pub(in crate::runtime) async fn ended(&mut self) {
        self.peer_ended.as_mut().await;
    }

    pub(in crate::runtime) async fn close(mut self) {
        self.socket.take();
        if !self.retired.await {
            let _ = self.scope.physical_drained().await;
        }
    }
}
