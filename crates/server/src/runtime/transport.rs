#[cfg(target_os = "linux")]
pub(in crate::runtime) mod terminal_file;
use super::{DRAIN_TIMEOUT, Error, Result, Shared, StopReport, lifecycle::Status};
use crate::auth::{Command, Health};
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use std::{
    io,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::{TcpListener, TcpStream},
    sync::{OwnedSemaphorePermit, Semaphore},
    task::JoinSet,
};

pub(super) const CONNECTIONS: usize = 64;
const HANDSHAKES: usize = 8;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
#[derive(Clone, Copy)]
pub(super) struct AcceptedIp(pub std::net::IpAddr);
const HTTP_LIFETIME: Duration = Duration::from_secs(20);
#[cfg(target_os = "linux")]
#[derive(Clone)]
pub(super) struct HttpDeadline(tokio::sync::watch::Sender<tokio::time::Instant>);

#[cfg(target_os = "linux")]
impl HttpDeadline {
    pub(super) fn allow_admitted_upload(&self, duration: Duration) {
        self.0.send_replace(tokio::time::Instant::now() + duration);
    }
}

#[cfg(target_os = "linux")]
async fn http_lifetime(mut deadline: tokio::sync::watch::Receiver<tokio::time::Instant>) {
    loop {
        let limit = *deadline.borrow_and_update();
        tokio::select! {
            biased;
            changed = deadline.changed() => {
                if changed.is_err() {
                    tokio::time::sleep_until(limit).await;
                    return;
                }
            }
            () = tokio::time::sleep_until(limit) => return,
        }
    }
}

struct SocketIo<T = TcpStream, P = OwnedSemaphorePermit> {
    stream: T,
    _permit: P,
    #[cfg(all(test, target_os = "linux"))]
    preview_writes: Option<Arc<super::ws::PreviewController>>,
}
impl<T: AsyncRead + Unpin, P: Unpin> AsyncRead for SocketIo<T, P> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buffer)
    }
}
impl<T: AsyncWrite + Unpin, P: Unpin> AsyncWrite for SocketIo<T, P> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &[u8],
    ) -> Poll<io::Result<usize>> {
        #[cfg(all(test, target_os = "linux"))]
        if self
            .preview_writes
            .as_ref()
            .is_some_and(|preview| preview.write_pending(cx, buffer))
        {
            return Poll::Pending;
        }
        Pin::new(&mut self.stream).poll_write(cx, buffer)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}
#[cfg(target_os = "linux")]
pub(super) fn with_permits<T, P>(
    stream: T,
    permits: P,
) -> impl AsyncRead + AsyncWrite + Unpin + Send + 'static
where
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    P: Unpin + Send + 'static,
{
    SocketIo {
        stream,
        _permit: permits,
        #[cfg(test)]
        preview_writes: None,
    }
}

async fn accept(listener: &TcpListener, slots: Arc<Semaphore>) -> io::Result<SocketIo> {
    let permit = slots
        .acquire_owned()
        .await
        .map_err(|_| io::Error::other("listener closed"))?;
    let (stream, _) = listener.accept().await?;
    stream.set_nodelay(true)?;
    Ok(SocketIo {
        stream,
        _permit: permit,
        #[cfg(all(test, target_os = "linux"))]
        preview_writes: None,
    })
}
async fn accepted(
    socket: SocketIo,
    shared: Arc<Shared>,
    tls: Option<tokio_rustls::TlsAcceptor>,
    handshakes: Arc<Semaphore>,
) {
    #[cfg(all(test, target_os = "linux"))]
    let socket = SocketIo {
        preview_writes: Some(shared.preview_controller.clone()),
        ..socket
    };
    let accepted_ip = socket
        .stream
        .peer_addr()
        .ok()
        .map(|addr| AcceptedIp(addr.ip().to_canonical()));
    #[cfg(target_os = "linux")]
    let preview_peer = super::http::preview_origin::AcceptedPeer::of(&socket.stream, tls.is_some());
    if let Some(tls) = tls {
        let Ok(permit) = handshakes.try_acquire_owned() else {
            return;
        };
        let mut status = shared.clients.subscribe();
        if shared.clients.status() != Status::Running {
            return;
        }
        let result = tokio::select! { biased;
            _ = status.changed() => return,
            result = tokio::time::timeout(HANDSHAKE_TIMEOUT, tls.accept(socket)) => result,
        };
        drop(permit);
        if let Ok(Ok(socket)) = result {
            connection(
                Box::new(socket),
                shared,
                accepted_ip,
                #[cfg(target_os = "linux")]
                preview_peer,
            )
            .await;
        }
    } else {
        connection(
            socket,
            shared,
            accepted_ip,
            #[cfg(target_os = "linux")]
            preview_peer,
        )
        .await;
    }
}
async fn connection<T: AsyncRead + AsyncWrite + Unpin + Send + 'static>(
    socket: T,
    shared: Arc<Shared>,
    accepted_ip: Option<AcceptedIp>,
    #[cfg(target_os = "linux")] preview_peer: Option<super::http::preview_origin::AcceptedPeer>,
) {
    let router = super::http::router(shared.clone());
    let router = match accepted_ip {
        Some(ip) => router.layer(axum::Extension(ip)),
        None => router,
    };
    #[cfg(target_os = "linux")]
    let router = match preview_peer {
        Some(peer) => router.layer(axum::Extension(peer)),
        None => router,
    };
    serve(socket, shared, router, true).await;
}
pub(super) async fn serve<T: AsyncRead + AsyncWrite + Unpin + Send + 'static>(
    socket: T,
    shared: Arc<Shared>,
    router: axum::Router,
    keep_alive: bool,
) {
    #[cfg(target_os = "linux")]
    let slot = terminal_file::WriteSlot::default();
    #[cfg(target_os = "linux")]
    serve_with_slot(socket, shared, router, keep_alive, slot).await;
    #[cfg(not(target_os = "linux"))]
    serve_inner(socket, shared, router, keep_alive).await;
}

#[cfg(target_os = "linux")]
pub(super) async fn serve_with_slot<T: AsyncRead + AsyncWrite + Unpin + Send + 'static>(
    socket: T,
    shared: Arc<Shared>,
    router: axum::Router,
    keep_alive: bool,
    slot: terminal_file::WriteSlot,
) {
    let router = router.layer(axum::Extension(slot.clone()));
    serve_inner(
        terminal_file::GuardedIo::new(socket, slot),
        shared,
        router,
        keep_alive,
    )
    .await;
}

async fn serve_inner<T: AsyncRead + AsyncWrite + Unpin + Send + 'static>(
    socket: T,
    shared: Arc<Shared>,
    router: axum::Router,
    keep_alive: bool,
) {
    let mut status = shared.clients.subscribe();
    #[cfg(target_os = "linux")]
    let (router, lifetime) = {
        let (send, receive) =
            tokio::sync::watch::channel(tokio::time::Instant::now() + HTTP_LIFETIME);
        (
            router.layer(axum::Extension(HttpDeadline(send))),
            http_lifetime(receive),
        )
    };
    #[cfg(not(target_os = "linux"))]
    let lifetime = tokio::time::sleep(HTTP_LIFETIME);
    let service = TowerToHyperService::new(router);
    let mut builder = hyper::server::conn::http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        .header_read_timeout(Duration::from_secs(5))
        .max_header_size(16384)
        .max_headers(64)
        .max_buf_size(32768)
        .half_close(!keep_alive)
        .keep_alive(keep_alive);
    let connection = builder
        .serve_connection(TokioIo::new(socket), service)
        .with_upgrades();
    tokio::pin!(connection);
    let serve = async {
        if shared.clients.status() == Status::Running {
            tokio::select! { biased;
                _=status.changed()=>(),
                _=&mut connection=>return,
            }
        }
        connection.as_mut().graceful_shutdown();
        let _ = connection.await;
    };
    // Includes body/handler and an unresponsive reader of the response.
    // The file route can extend this only after admission; HTTP responses close the socket.
    tokio::select! { () = lifetime => (), () = serve => () }
}
// Upgraded WS tasks can release their client lease before the underlying
// SocketIo drops its TCP permit. Keep Shared/state ownership until both budgets
// have actually been returned, rather than treating a sampled count as final.
async fn wait_transport_resources(slots: &Semaphore, handshakes: &Semaphore) -> Result<()> {
    let _connections = slots
        .acquire_many(CONNECTIONS as u32)
        .await
        .map_err(|_| Error::ShutdownIncomplete)?;
    let _handshakes = handshakes
        .acquire_many(HANDSHAKES as u32)
        .await
        .map_err(|_| Error::ShutdownIncomplete)?;
    Ok(())
}
pub(super) async fn run(
    listener: TcpListener,
    shared: Arc<Shared>,
    tls: Option<tokio_rustls::TlsAcceptor>,
    #[cfg(target_os = "linux")] mut bridge: super::bridge::service::Owner,
    #[cfg(target_os = "linux")] local_tui: Option<super::bridge::local_tui::Endpoint>,
    #[cfg(target_os = "linux")] machines: super::machines::Owner,
    #[cfg(target_os = "linux")] invocations: tokio::task::JoinHandle<Result<()>>,
    #[cfg(target_os = "linux")] schedules: tokio::task::JoinHandle<Result<()>>,
    #[cfg(target_os = "linux")] reminders: tokio::task::JoinHandle<Result<()>>,
) -> Result<StopReport> {
    let slots = shared.transport_slots.clone();
    let handshakes = Arc::new(Semaphore::new(HANDSHAKES));
    let mut status = shared.clients.subscribe();
    let mut connections = JoinSet::new();
    let mut health = tokio::time::interval(Duration::from_secs(1));
    let mut touch = tokio::time::interval_at(
        tokio::time::Instant::now() + Duration::from_secs(300),
        Duration::from_secs(300),
    );
    loop {
        if shared.clients.status() != Status::Running {
            break;
        }
        tokio::select! { biased;
            _=status.changed()=>(),
            result=connections.join_next(), if !connections.is_empty()=>{
                if matches!(result, Some(Err(_))) { shared.clients.fault(); }
            },
            _=health.tick()=>{
                #[cfg(target_os = "linux")]
                shared.terminal_files.prune();
                if shared.auth.health() != Health::Ready { shared.clients.fault(); }
            },
            _=touch.tick()=>{ let _=shared.auth.submit(Command::PersistTouched); },
            socket=accept(&listener, slots.clone())=>{
                match socket {
                    Ok(socket)=>{ connections.spawn(accepted(socket, shared.clone(), tls.clone(), handshakes.clone())); },
                    Err(_)=>shared.clients.fault(),
                }
            },
            incoming = async {
                #[cfg(target_os = "linux")]
                { super::bridge::local_tui::accept(local_tui.as_ref(), &slots).await }
                #[cfg(not(target_os = "linux"))]
                { std::future::pending::<()>().await }
            } => {
                #[cfg(target_os = "linux")]
                match incoming {
                    Ok(Some(connection)) => {
                        let shared = shared.clone();
                        connections.spawn(async move {
                            if matches!(connection.serve(shared.clone()).await, Err(Error::ShutdownIncomplete)) {
                                shared.clients.fault();
                            }
                        });
                    }
                    Ok(None) => {}
                    Err(_) => shared.clients.fault(),
                }
                #[cfg(not(target_os = "linux"))]
                let _ = incoming;
            },
        }
    }
    drop(listener);
    #[cfg(target_os = "linux")]
    drop(local_tui);
    shared.agents.stop();
    #[cfg(target_os = "linux")]
    shared.cdp.stop();
    #[cfg(target_os = "linux")]
    shared.terminal_files.stop();
    // Cleanup owns Shared even when the public shutdown deadline expires.
    let mut drain = tokio::spawn(async move {
        while let Some(result) = connections.join_next().await {
            if result.is_err() {
                shared.clients.fault();
            }
        }
        #[cfg(target_os = "linux")]
        {
            let invocations = invocations.await.unwrap_or(Err(Error::ShutdownIncomplete));
            let schedules = schedules.await.unwrap_or(Err(Error::ShutdownIncomplete));
            let reminders = reminders.await.unwrap_or(Err(Error::ShutdownIncomplete));
            let result = finish_services(shared, Some(&mut bridge), Some(machines)).await;
            wait_transport_resources(&slots, &handshakes).await?;
            invocations?;
            schedules?;
            reminders?;
            result
        }
        #[cfg(not(target_os = "linux"))]
        {
            let result = finish_services(shared).await;
            wait_transport_resources(&slots, &handshakes).await?;
            result
        }
    });
    match tokio::time::timeout(DRAIN_TIMEOUT, &mut drain).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) | Err(_) => Err(Error::ShutdownIncomplete),
    }
}

pub(super) async fn finish_services(
    shared: Arc<Shared>,
    #[cfg(target_os = "linux")] mut bridge: Option<&mut super::bridge::service::Owner>,
    #[cfg(target_os = "linux")] machines: Option<super::machines::Owner>,
) -> Result<StopReport> {
    shared.agents.stop();
    #[cfg(target_os = "linux")]
    let summaries = shared.agent_summaries.drain().await;
    #[cfg(target_os = "linux")]
    let previews = shared.preview_controller.drain().await;
    #[cfg(target_os = "linux")]
    let machines_drained = match machines.as_ref() {
        Some(machines) => machines.drained().await,
        None => true,
    };
    #[cfg(target_os = "linux")]
    let bridge_drained = match bridge.as_mut() {
        Some(bridge) => bridge.drained().await,
        None => Ok(()),
    };
    shared.clients.drained().await;
    #[cfg(target_os = "linux")]
    shared
        .cdp
        .shutdown()
        .await
        .map_err(|_| Error::ShutdownIncomplete)?;
    #[cfg(target_os = "linux")]
    if !shared.desktop_owner.drained().await {
        return Err(Error::ShutdownIncomplete);
    }
    #[cfg(target_os = "linux")]
    shared
        .desktop_settings
        .shutdown()
        .await
        .map_err(|_| Error::ShutdownIncomplete)?;
    #[cfg(target_os = "linux")]
    shared.agent_integrations.drain().await;
    #[cfg(target_os = "linux")]
    shared
        .web_preferences
        .shutdown()
        .await
        .map_err(|_| Error::ShutdownIncomplete)?;
    #[cfg(target_os = "linux")]
    let notifications = shared.notifications.drain().await;
    #[cfg(target_os = "linux")]
    let git_history = shared.git_history.drain().await;
    #[cfg(target_os = "linux")]
    let agent_usage = shared.agent_usage.drain().await;
    #[cfg(target_os = "linux")]
    let resource_monitor = shared.resource_monitor.drain().await;
    #[cfg(target_os = "linux")]
    let session_tools = shared.session_tools.drain().await;
    #[cfg(target_os = "linux")]
    let work_transfer = shared.work_transfer.drain().await;
    #[cfg(target_os = "linux")]
    let work_bindings = shared.work_binding.drain().await;
    #[cfg(target_os = "linux")]
    let operator_requests = shared.operator_requests.drain().await;
    #[cfg(target_os = "linux")]
    let clipboard_images = shared.clipboard_images.drain().await;
    #[cfg(target_os = "linux")]
    let dropped_files = shared.dropped_files.drain().await;
    let work = shared
        .work
        .shutdown()
        .await
        .map_err(|_| Error::ShutdownIncomplete);
    let workspace_files = shared
        .workspace_files
        .shutdown()
        .await
        .map_err(|_| Error::ShutdownIncomplete);
    #[cfg(target_os = "linux")]
    let terminal_files = shared.terminal_files.shutdown().await;
    let panes = shared.panes.wait_stopped().await;
    let agents = shared
        .agents
        .shutdown()
        .await
        .map_err(|_| Error::ShutdownIncomplete);
    let extensions = shared.extensions.wait_stopped().await;
    let displays = shared.displays.wait_stopped().await;
    let auth = super::finish_auth(&shared.auth, &shared.files).await;
    #[cfg(target_os = "linux")]
    let bridge_finished = match bridge {
        Some(bridge) => bridge.wait().await,
        None => Ok(()),
    };
    #[cfg(target_os = "linux")]
    {
        if !machines_drained {
            return Err(Error::ShutdownIncomplete);
        }
        bridge_drained?;
        bridge_finished?;
    }
    work?;
    #[cfg(target_os = "linux")]
    summaries?;
    #[cfg(target_os = "linux")]
    session_tools?;
    #[cfg(target_os = "linux")]
    previews.map_err(|_| Error::ShutdownIncomplete)?;
    #[cfg(target_os = "linux")]
    notifications?;
    #[cfg(target_os = "linux")]
    git_history?;
    #[cfg(target_os = "linux")]
    agent_usage?;
    #[cfg(target_os = "linux")]
    resource_monitor?;
    #[cfg(target_os = "linux")]
    work_transfer?;
    #[cfg(target_os = "linux")]
    work_bindings?;
    #[cfg(target_os = "linux")]
    operator_requests?;
    #[cfg(target_os = "linux")]
    clipboard_images?;
    #[cfg(target_os = "linux")]
    dropped_files?;
    workspace_files?;
    #[cfg(target_os = "linux")]
    terminal_files?;
    panes?;
    agents?;
    extensions?;
    displays?;
    auth?;
    if shared.clients.status() == Status::Fault {
        return Err(Error::Persistence);
    }
    Ok(StopReport { complete: true })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    #[tokio::test]
    async fn shutdown_waits_for_actual_tcp_and_handshake_permits_after_clients_are_drained() {
        let slots = Arc::new(Semaphore::new(CONNECTIONS));
        let handshakes = Arc::new(Semaphore::new(HANDSHAKES));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let socket = accept(&listener, slots.clone()).await.unwrap();
        let clients = crate::runtime::lifecycle::Clients::new();
        clients.drained().await;
        assert_eq!(slots.available_permits(), CONNECTIONS - 1);
        let handshake = handshakes.clone().acquire_owned().await.unwrap();
        let (entered, ready) = tokio::sync::oneshot::channel();
        let mut draining = tokio::spawn({
            let slots = slots.clone();
            let handshakes = handshakes.clone();
            async move {
                entered.send(()).unwrap();
                wait_transport_resources(&slots, &handshakes).await
            }
        });
        ready.await.unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(20), &mut draining)
                .await
                .is_err(),
            "shutdown returned before the actual TCP resource dropped"
        );
        drop(socket);
        drop(client);
        assert!(
            tokio::time::timeout(Duration::from_millis(20), &mut draining)
                .await
                .is_err(),
            "shutdown returned before the handshake resource dropped"
        );
        drop(handshake);
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), draining)
                .await
                .unwrap()
                .unwrap(),
            Ok(())
        );
        assert_eq!(slots.available_permits(), CONNECTIONS);
        assert_eq!(handshakes.available_permits(), HANDSHAKES);
    }
}
