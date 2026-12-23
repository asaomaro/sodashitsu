//! Bounded asynchronous resource reads on ordinary management sockets.
#[cfg(not(target_os = "linux"))]
use super::{ClientLease, Error, Method, Request, Shared, WebSocket};
#[cfg(target_os = "linux")]
use super::{
    ClientLease, Error, Method, Request, Shared, WebSocket, graph, publication, wait_writer,
};
use crate::runtime::{lifecycle::ConnectionGrant, panes::Operation, resource_monitor::Snapshot};
#[cfg(not(target_os = "linux"))]
use std::time::Duration;
#[cfg(target_os = "linux")]
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

#[derive(Default)]
pub(super) struct Screen {
    pending: Option<(
        u32,
        ConnectionGrant,
        oneshot::Receiver<Result<Snapshot, Error>>,
    )>,
}
impl Screen {
    pub(super) async fn next(&mut self) -> Result<Snapshot, Error> {
        match &mut self.pending {
            Some((_, _, receive)) => receive.await.unwrap_or(Err(Error::Unavailable)),
            None => std::future::pending().await,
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
            if self.pending.is_some() {
                return Err(Error::Busy);
            }
            if shared.is_actor() {
                return Err(Error::Unauthorized);
            }
            if id == 0 {
                return Err(Error::InvalidInput);
            }
            if !matches!(request.params, Some(ref value) if value.as_object().is_some_and(|fields| fields.is_empty()))
            {
                return Err(Error::InvalidInput);
            }
            let grant = lease.grant(&shared.auth)?;
            if !grant.is_normal_for(&shared.clients) {
                return Err(Error::Unauthorized);
            }
            let full = match request.method {
                Method::SystemResources => false,
                Method::ResourceMonitor => true,
                _ => return Err(Error::InvalidInput),
            };
            let secret = lease.secret();
            let owner = shared.clone();
            let captured_grant = grant.clone();
            let (mut send, receive) = oneshot::channel();
            tokio::spawn(async move {
                let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
                let roots = if full {
                    let (tx, rx) = oneshot::channel();
                    let result = tokio::select! {
                        _ = send.closed() => return,
                        result = tokio::time::timeout_at(deadline, owner.panes.call(secret, Operation::ResourceRoots(captured_grant.clone(), tx))) => result,
                    };
                    match result {
                        Ok(Ok(_)) => {}
                        Ok(Err(error)) => {
                            let _ = send.send(Err(error));
                            return;
                        }
                        Err(_) => {
                            let _ = send.send(Err(Error::Unavailable));
                            return;
                        }
                    }
                    match rx.await {
                        Ok(roots) => roots,
                        Err(_) => {
                            let _ = send.send(Err(Error::Unavailable));
                            return;
                        }
                    }
                } else {
                    Vec::new()
                };
                if send.is_closed() || captured_grant.check().is_err() {
                    return;
                }
                let result = match owner.resource_monitor.start(full, roots) {
                    Ok(receive) => {
                        tokio::select! { _ = send.closed() => return, result = tokio::time::timeout_at(deadline, receive) => result.ok().and_then(Result::ok).unwrap_or(Err(Error::Unavailable)) }
                    }
                    Err(error) => Err(error),
                };
                let _ = send.send(result);
            });
            self.pending = Some((id, grant, receive));
            Ok(())
        })();
        match result {
            Ok(()) => Ok(()),
            Err(error) => reject(id, error, socket, shared, lease).await,
        }
    }
    pub(super) async fn deliver(
        &mut self,
        result: Result<Snapshot, Error>,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let (id, grant, _) = self.pending.take().ok_or(())?;
        let snapshot = match result {
            Ok(value) => value,
            Err(error) => return reject(id, error, socket, shared, lease).await,
        };
        match snapshot {
            Snapshot::Host(system) => {
                #[cfg(target_os = "linux")]
                {
                    let encoded = system.encode_reply(id).map_err(|_| ())?;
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
                    let value = serde_json::json!({"id": id, "result": system});
                    super::json_send(socket, shared, lease, &value, super::FRAME_BYTES).await
                }
            }
            Snapshot::Monitor(mut monitor, roots) => {
                #[cfg(not(target_os = "linux"))]
                {
                    let _ = (grant, roots);
                    let value = serde_json::json!({"id": id, "result": monitor});
                    return super::json_send(socket, shared, lease, &value, super::FRAME_BYTES)
                        .await;
                }
                #[cfg(target_os = "linux")]
                {
                    let source = shared.panes.source();
                    let document = source.current().map_err(|_| ())?;
                    let mut active = roots
                        .into_iter()
                        .filter(|root| {
                            root.binding.is_current()
                                && document.snapshot().workspaces.iter().any(|workspace| {
                                    workspace.id == root.workspace
                                        && workspace.tabs.iter().any(|tab| {
                                            tab.panes.iter().any(|pane| pane.id == root.pane)
                                        })
                                })
                        })
                        .collect::<Vec<_>>();
                    let before = monitor.processes.len();
                    monitor.processes.retain(|row| {
                        row.pane_id
                            .is_none_or(|pane| active.iter().any(|root| root.pane == pane))
                    });
                    for row in &mut monitor.processes {
                        if let Some(pane) = row.pane_id
                            && let Some(root) = active.iter().find(|root| root.pane == pane)
                        {
                            row.group = if root.is_agent() { "agent" } else { "terminal" };
                            if let Some(label) = document
                                .snapshot()
                                .workspaces
                                .iter()
                                .find(|workspace| workspace.id == root.workspace)
                                .and_then(|workspace| {
                                    workspace
                                        .tabs
                                        .iter()
                                        .flat_map(|tab| &tab.panes)
                                        .find(|current| current.id == pane)
                                })
                            {
                                let current: String = label
                                    .label
                                    .as_deref()
                                    .unwrap_or("端末")
                                    .chars()
                                    .filter(|c| !c.is_control())
                                    .take(80)
                                    .collect();
                                row.label = if current.is_empty() {
                                    "端末".into()
                                } else {
                                    current
                                };
                            }
                        }
                    }
                    if monitor.processes.len() != before {
                        monitor.partial = true;
                        if monitor.warnings.is_empty() {
                            monitor
                                .warnings
                                .push("Some processes or measurements were unavailable".into());
                        }
                    }
                    active.sort_by_key(|root| root.run);
                    let authority = publication::DisplayAuthority {
                        connection: grant,
                        source,
                        document: Arc::clone(&document),
                        runs: active.into_iter().map(|root| root.binding).collect(),
                        deadline: Instant::now() + Duration::from_secs(3),
                    };
                    let encoded = monitor.encode_reply(id).map_err(|_| ())?;
                    wait_writer(socket, lease).await?;
                    publication::queue_display(socket, shared, authority, encoded)
                        .map_err(|_| ())?
                        .map_err(|_| ())?
                        .flush(socket, lease)
                        .await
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
        let reply = serde_json::json!({"id": id, "error": {"code": super::category(error)}});
        super::json_send(socket, shared, lease, &reply, super::FRAME_BYTES).await
    }
}
