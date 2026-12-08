//! The actual physical owner keeps every inner task until it has really joined.
use super::{
    super::{Error, Result, Shared, lifecycle::Status},
    dispatch, mux,
    peer::{Lifetime, VerifiedUnixPeer},
    realm::Realms,
    summary,
};
use sodashitsu_machines::control::{ChannelKind, Control, ErrorCode, Reason, Role};
use std::sync::Arc;
use tokio::{sync::mpsc, task::JoinSet};
use uuid::Uuid;
fn code(error: Error) -> ErrorCode {
    match error {
        Error::Busy => ErrorCode::Busy,
        Error::Unauthorized => ErrorCode::Unauthorized,
        Error::InvalidInput => ErrorCode::Invalid,
        Error::Unsupported => ErrorCode::Unsupported,
        Error::Closed => ErrorCode::Closed,
        _ => ErrorCode::Unavailable,
    }
}
fn error(handle: &mux::Handle, channel: Uuid, request_id: Uuid, error: Error) -> Result<()> {
    handle.send(
        channel,
        &Control::Error {
            request_id,
            code: code(error),
        },
    )
}
struct LinkGuard {
    lifetime: Lifetime,
    realms: Realms,
    handle: mux::Handle,
    link: Uuid,
}
impl Drop for LinkGuard {
    fn drop(&mut self) {
        self.lifetime.close();
        self.handle.stop();
        self.realms.detach(self.link);
    }
}
pub(super) async fn run(
    shared: Arc<Shared>,
    realms: Realms,
    peer: VerifiedUnixPeer,
    lifetime: Lifetime,
    handle: mux::Handle,
    mut owner: mux::Owner,
    mut incoming: mpsc::Receiver<mux::Incoming>,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> Result<()> {
    let link = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
    let guard = LinkGuard {
        lifetime,
        realms: realms.clone(),
        handle: handle.clone(),
        link,
    };
    let mut status = shared.clients.subscribe();
    let mut physical = handle.status();
    let mut jobs = JoinSet::new();
    let resources = Arc::new(tokio::sync::Semaphore::new(16));
    let mut summary_open = false;
    let result: Result<()> = async {
        loop {
            if *shutdown.borrow() || !peer.current() || handle.is_closed() || shared.clients.status() != Status::Running { return Err(Error::Closed); }
            tokio::select! { biased;
                _ = shutdown.changed() => return Err(Error::Closed),
                _ = status.changed() => return Err(Error::Closed),
                _ = physical.changed() => return Err(Error::Closed),
                done = jobs.join_next(), if !jobs.is_empty() => {
                    match done {
                        Some(Ok(is_summary)) => if is_summary { summary_open = false; },
                        Some(Err(_)) => return Err(Error::Internal),
                        None => (),
                    }
                },
                event = incoming.recv() => {
                    let event = event.ok_or(Error::Closed)?;
                    let channel = event.channel_id;
                    let handled: Result<()> = (|| {
                        match event.control {
                            Control::RealmOpen { request_id, role } => {
                                match realms.open(&peer, link, role) {
                                    Ok(r) => handle.send_link(&Control::RealmReady { request_id, role:r.role, realm_id:r.realm_id, resume_token:r.token, remaining_ms:r.remaining_ms }),
                                    Err(e) => error(&handle, channel, request_id, e),
                                }
                            },
                            Control::RealmResume { request_id, realm_id, resume_token } => {
                                match realms.resume(&peer, link, realm_id, &resume_token) {
                                    Ok(r) => handle.send_link(&Control::RealmReady { request_id, role:r.role, realm_id:r.realm_id, resume_token:r.token, remaining_ms:r.remaining_ms }),
                                    Err(e) => error(&handle, channel, request_id, e),
                                }
                            },
                            Control::RealmClose { request_id, realm_id } => {
                                match realms.close(link, realm_id) {
                                    Ok(()) => handle.send_link(&Control::RealmClosed { request_id, realm_id }),
                                    Err(e) => error(&handle, channel, request_id, e),
                                }
                            },
                            Control::Open { request_id, realm_id, kind } => {
                                let admission = (|| {
                                    let actor = realms.actor(link, realm_id)?;
                                    let allowed = match actor.role() {
                                        Role::Summary => kind == ChannelKind::Summary,
                                        Role::GraphAgent => kind == ChannelKind::GraphAgent,
                                        Role::TerminalClient => !matches!(kind, ChannelKind::Summary | ChannelKind::GraphAgent),
                                    };
                                    if !allowed { return Err(Error::Unauthorized); }
                                    if kind == ChannelKind::OperatorRequests && shared.extensions.tasks().is_none() { return Err(Error::Unsupported); }
                                    if kind == ChannelKind::Summary && summary_open { return Err(Error::Busy); }
                                    let permit = if kind == ChannelKind::Summary { None } else { Some(dispatch::reserve(&shared)?) };
                                    let resource = resources.clone().try_acquire_owned().map_err(|_| Error::Busy)?;
                                    let stream = handle.reserve(channel)?;
                                    Ok((actor, permit, resource, stream))
                                })();
                                match admission {
                                    Err(e) => { handle.reject_incoming(channel)?; error(&handle, channel, request_id, e) },
                                    Ok((actor, permit, resource, stream)) => {
                                        handle.send(channel, &Control::Opened { request_id })?;
                                        let shared = shared.clone();
                                        if kind == ChannelKind::Summary {
                                            summary_open = true;
                                            let channel_owner = handle.clone();
                                            jobs.spawn(async move { let _resource = resource;
                                                if summary::run(stream, shared, actor).await.is_err() {
                                                    let _ = channel_owner.abort_channel(channel, Reason::Unavailable);
                                                }
                                                true
                                            });
                                        } else if kind == ChannelKind::GraphAgent {
                                            let permit = permit.ok_or(Error::Internal)?;
                                            let channel_owner = handle.clone();
                                            jobs.spawn(async move { let _permit = permit; let _resource = resource;
                                                #[cfg(target_os = "linux")]
                                                if super::graph_agent::run(stream, shared, actor).await.is_err() {
                                                    let _ = channel_owner.abort_channel(channel, Reason::Unavailable);
                                                }
                                                #[cfg(not(target_os = "linux"))]
                                                let _ = (stream, shared, actor, channel_owner, channel);
                                                false
                                            });
                                        } else {
                                            let permit = permit.ok_or(Error::Internal)?;
                                            jobs.spawn(async move { dispatch::serve(stream, shared, actor, kind, permit, resource).await; false });
                                        }
                                        Ok(())
                                    },
                                }
                            },
                            _ => Err(Error::InvalidInput),
                        }
                    })();
                    event.completion.finish(handled);
                    handled?;
                },
            }
        }
    }.await;
    // Seal old physical grants before any resume. Mux IO tasks remain owned.
    guard.lifetime.close();
    handle.stop();
    let exit = owner.wait().await;
    realms.detach(link);
    let mut complete = exit.physical_joined;
    while let Some(done) = jobs.join_next().await {
        complete &= done.is_ok();
    }
    let result = match result {
        Err(Error::Closed) if exit.reason != Error::Closed => Err(exit.reason),
        result => result,
    };
    complete &= resources.acquire_many(16).await.is_ok();
    if !complete {
        return Err(Error::ShutdownIncomplete);
    }
    result
}
