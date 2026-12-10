//! Hold the current pane authority through WebSocket transport publication.
use super::{ClientLease, Message, Pin, Shared, Sink, WebSocket, poll_fn};
use crate::runtime::{
    agents::{self, Failure},
    bridge::{
        mux::{PhysicalWrite, SendFence},
        realm::{Actor, WeakActor},
        stream::MuxStream,
    },
    lifecycle::{ConnectionGrant, RunSendGate},
    panes::{
        BindingScope, ManagedPreviewViewer, ObservedLiveNotices, PreviewHelperProof,
        PreviewPreparationProof,
    },
};
use std::{
    sync::{Arc, Mutex, Weak},
    task::Poll,
    time::Instant,
};

pub(super) enum Subject {
    Run,
    DroppedFile(crate::runtime::dropped_files::RemoteOwner),
    AgentReport,
    AgentUsage,
    ChildUsage(sodashitsu_protocol::agent_report::ChildUsageProof),
    CodexChild(crate::runtime::agent_usage::codex_selected::Proof),
    ProviderChild(crate::runtime::agent_usage::provider_children::Proof),
    CursorChild(crate::runtime::agent_usage::cursor_children::Proof),
    AgentSummary(Arc<crate::runtime::agent_summary::Authority>),
    NoticeSummary(
        Arc<crate::runtime::panes::NoticeSummaryAuthority>,
        crate::runtime::panes::ObservedNotice,
        Instant,
    ),
    Notice {
        generation: Weak<RunSendGate>,
        completion: Option<Arc<crate::runtime::panes::CompletionScope>>,
        verified_at: Option<Instant>,
        opening: Option<(
            Arc<crate::runtime::notifications::Broker>,
            sodashitsu_protocol::notifications::live::LiveNotice,
        )>,
    },
    PreviewViewer(ManagedPreviewViewer),
    PreviewHelper(PreviewHelperProof),
    PreviewPreparation(PreviewPreparationProof),
    PreviewActive(PreviewPreparationProof),
    PreviewOffer(PreviewPreparationProof),
    PreviewStream(crate::runtime::preview_stream::Publication),
}

pub(super) struct Authority {
    pub(super) subject: Subject,
    pub(super) scope: Arc<BindingScope>,
    pub(super) connection: ConnectionGrant,
    pub(super) actor: Option<WeakActor>,
    pub(super) deadline: Instant,
}

impl Authority {
    pub(super) fn publish<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        let effect = || {
            if Instant::now() >= self.deadline {
                return Err(Failure::Cancelled);
            }
            Ok(effect())
        };
        match &self.subject {
            Subject::DroppedFile(owner) => owner.publish(effect).map_err(|error| match error {
                crate::runtime::dropped_files::Failure::Unauthorized => Failure::Unauthorized,
                crate::runtime::dropped_files::Failure::Timeout => Failure::Cancelled,
                _ => Failure::Changed,
            })?,
            Subject::Run => self
                .scope
                .publish_run(&self.connection, self.actor.as_ref(), effect),
            Subject::AgentReport => {
                self.scope
                    .publish_report(&self.connection, self.actor.as_ref(), effect)
            }
            Subject::AgentUsage => {
                self.scope
                    .publish_report(&self.connection, self.actor.as_ref(), || {
                        self.scope.publish_usage(effect)
                    })
            }
            Subject::ChildUsage(proof) => {
                self.scope
                    .publish_report(&self.connection, self.actor.as_ref(), || {
                        proof.publish(effect).ok_or(Failure::Changed)?
                    })
            }
            Subject::CodexChild(proof) => {
                self.scope
                    .publish_report(&self.connection, self.actor.as_ref(), || {
                        proof.publish(effect)?
                    })
            }
            Subject::ProviderChild(proof) => {
                self.scope
                    .publish_report(&self.connection, self.actor.as_ref(), || {
                        proof.publish(effect)?
                    })
            }
            Subject::CursorChild(proof) => {
                self.scope
                    .publish_report(&self.connection, self.actor.as_ref(), || {
                        proof.publish(effect)?
                    })
            }
            Subject::AgentSummary(authority) => {
                authority.publish(effect).map_err(agents::runtime)?
            }
            Subject::NoticeSummary(authority, observed, verified) => {
                authority.publish_request(observed, *verified, effect)?
            }
            Subject::PreviewViewer(viewer) => viewer.publish_remote(
                &self.connection,
                self.actor.as_ref().ok_or(Failure::Unauthorized)?,
                effect,
            ),
            Subject::PreviewHelper(proof) => proof.publish(effect),
            Subject::PreviewPreparation(proof)
            | Subject::PreviewOffer(proof)
            | Subject::PreviewActive(proof) => proof.publish(effect),
            Subject::PreviewStream(proof) => proof.publish(effect)?,
            Subject::Notice {
                generation,
                completion,
                verified_at,
                opening,
            } => {
                let generation = generation.upgrade().ok_or(Failure::Changed)?;
                self.scope
                    .publish_run(&self.connection, self.actor.as_ref(), || {
                        generation
                            .while_open(|| {
                                let send = || match opening {
                                    Some((broker, live)) => broker.publish_open(*live, effect)?,
                                    None => effect(),
                                };
                                match completion {
                                    Some(proof) => proof.publish_verified(
                                        verified_at.ok_or(Failure::Cancelled)?,
                                        send,
                                    )?,
                                    None => send(),
                                }
                            })
                            .ok_or(Failure::Changed)?
                    })
            }
        }
    }
}

enum State {
    Idle,
    Protected(Arc<Protection>),
    Aborted,
}

enum Protection {
    Pane(Authority),
    Notices(ObservedLiveNotices, Option<WeakActor>),
    Connection(ConnectionGrant, Option<WeakActor>, Instant),
    Display(DisplayAuthority),
}

pub(super) struct DisplayAuthority {
    pub connection: ConnectionGrant,
    pub source: crate::runtime::panes::Source,
    pub document: Arc<sodashitsu_domain::SessionDocument>,
    pub runs: Vec<crate::runtime::panes::BindingRun>,
    pub deadline: Instant,
}

impl Protection {
    fn publish<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        match self {
            Self::Display(authority) => authority
                .source
                .with_current(&authority.document, || {
                    authority
                        .connection
                        .publish(|| {
                            if Instant::now() >= authority.deadline {
                                return Err(Failure::Cancelled);
                            }
                            let mut guards = Vec::with_capacity(authority.runs.len());
                            for run in &authority.runs {
                                guards.push(run.lock_current().ok_or(Failure::Changed)?);
                            }
                            Ok(effect())
                        })
                        .map_err(agents::runtime)?
                })
                .map_err(agents::runtime)?,
            Self::Pane(authority) => authority.publish(effect),
            Self::Notices(notices, actor) => notices.publish(actor.as_ref(), effect),
            Self::Connection(connection, actor, deadline) => {
                if Instant::now() >= *deadline {
                    return Err(Failure::Cancelled);
                }
                connection
                    .publish_with_attachment(actor.as_ref(), effect)
                    .map_err(agents::runtime)
            }
        }
    }

    fn deadline(&self) -> Instant {
        match self {
            Self::Pane(authority) => authority.deadline,
            Self::Notices(notices, _) => notices.deadline(),
            Self::Connection(_, _, deadline) => *deadline,
            Self::Display(authority) => authority.deadline,
        }
    }

    #[cfg(test)]
    fn connection(&self) -> uuid::Uuid {
        match self {
            Self::Pane(authority) => authority.connection.id(),
            Self::Notices(notices, _) => notices.connection_id(),
            Self::Connection(connection, _, _) => connection.id(),
            Self::Display(authority) => authority.connection.id(),
        }
    }
}

pub(in crate::runtime) struct Output {
    state: Arc<Mutex<State>>,
    _fence: Arc<SendFence>,
}

impl Output {
    pub(in crate::runtime) fn attach(
        stream: &MuxStream,
        actor: &Actor,
        #[cfg(test)] test: Arc<TestOutput>,
    ) -> crate::runtime::Result<Self> {
        let state = Arc::new(Mutex::new(State::Idle));
        let actor = actor.clone();
        let fence = Arc::new(SendFence {
            check: Box::new(move || actor.current()),
            run_gate: None,
            physical_write: Some(PhysicalWrite {
                deadline: None,
                authorize: Box::new({
                    let state = state.clone();
                    move |poll| match &*state.lock().ok()? {
                        State::Idle => Some(poll()),
                        State::Protected(authority) => authority.publish(poll).ok(),
                        State::Aborted => None,
                    }
                }),
            }),
            #[cfg(test)]
            after_data_check: Some(Box::new({
                let state = state.clone();
                move || {
                    let connection = state.lock().ok().and_then(|slot| match &*slot {
                        State::Protected(authority) => Some(authority.connection()),
                        _ => None,
                    });
                    if let Some(connection) = connection {
                        test.before_write(connection);
                    }
                }
            })),
        });
        stream.install_send_fence(&fence)?;
        Ok(Self {
            state,
            _fence: fence,
        })
    }

    fn begin(&self, authority: Arc<Protection>) -> Option<Protected> {
        let mut state = self.state.lock().ok()?;
        if !matches!(*state, State::Idle) {
            return None;
        }
        *state = State::Protected(authority);
        Some(Protected {
            state: self.state.clone(),
            finished: false,
        })
    }
}

struct Protected {
    state: Arc<Mutex<State>>,
    finished: bool,
}

impl Protected {
    fn finish(mut self) {
        self.finished = true;
    }
}

impl Drop for Protected {
    fn drop(&mut self) {
        if let Ok(mut state) = self.state.lock() {
            *state = if self.finished {
                State::Idle
            } else {
                State::Aborted
            };
        }
    }
}

pub(super) struct Queued {
    authority: Arc<Protection>,
    protected: Option<Protected>,
}

pub(super) fn queue(
    socket: &mut WebSocket,
    shared: &Shared,
    authority: Authority,
    encoded: String,
) -> agents::Result<Result<Queued, ()>> {
    enqueue(socket, shared, Protection::Pane(authority), encoded, None)
}

pub(super) fn queue_live_notices(
    socket: &mut WebSocket,
    shared: &Shared,
    observed: ObservedLiveNotices,
    encoded: String,
) -> agents::Result<Result<Queued, ()>> {
    let actor = shared.actor.as_ref().map(Actor::downgrade);
    enqueue(
        socket,
        shared,
        Protection::Notices(observed, actor),
        encoded,
        None,
    )
}

pub(super) fn queue_connection(
    socket: &mut WebSocket,
    shared: &Shared,
    connection: ConnectionGrant,
    deadline: Instant,
    encoded: String,
) -> agents::Result<Result<Queued, ()>> {
    let actor = shared.actor.as_ref().map(Actor::downgrade);
    enqueue(
        socket,
        shared,
        Protection::Connection(connection, actor, deadline),
        encoded,
        None,
    )
}

pub(super) fn queue_display(
    socket: &mut WebSocket,
    shared: &Shared,
    authority: DisplayAuthority,
    encoded: String,
) -> agents::Result<Result<Queued, ()>> {
    if shared.actor.is_some() || shared.ws_output.is_some() {
        return Err(Failure::Unauthorized);
    }
    enqueue(
        socket,
        shared,
        Protection::Display(authority),
        encoded,
        None,
    )
}

pub(super) fn queue_graph_result(
    socket: &mut WebSocket,
    shared: &Shared,
    connection: ConnectionGrant,
    deadline: Instant,
    encoded: String,
    link: &RunSendGate,
) -> agents::Result<Result<Queued, ()>> {
    if shared.actor.is_some() || shared.ws_output.is_some() {
        return Err(Failure::Unauthorized);
    }
    enqueue(
        socket,
        shared,
        Protection::Connection(connection, None, deadline),
        encoded,
        Some(link),
    )
}

fn enqueue(
    socket: &mut WebSocket,
    shared: &Shared,
    authority: Protection,
    encoded: String,
    current_link: Option<&RunSendGate>,
) -> agents::Result<Result<Queued, ()>> {
    let authority = Arc::new(authority);
    let protected = if let Some(output) = &shared.ws_output {
        let Some(guard) = output.begin(authority.clone()) else {
            return Ok(Err(()));
        };
        Some(guard)
    } else {
        None
    };
    let write = || Pin::new(socket).start_send(Message::Text(encoded.into()));
    let send = || match current_link {
        Some(link) => link.while_open(write).ok_or(Failure::Changed),
        None => Ok(write()),
    };
    let sent = if protected.is_some() {
        // The protected mux channel orders the actual write. Its OwnedIo
        // checks authentication during polling, outside the authority locks.
        authority.publish(|| ()).and_then(|()| send())
    } else {
        authority.publish(send).and_then(std::convert::identity)
    };
    match sent {
        Ok(Ok(())) => Ok(Ok(Queued {
            authority,
            protected,
        })),
        Ok(Err(_)) => Ok(Err(())),
        Err(error) => {
            // No part has been queued when the initial authority check fails.
            if let Some(guard) = protected {
                guard.finish();
            }
            Err(error)
        }
    }
}

impl Queued {
    pub(super) async fn flush(
        self,
        socket: &mut WebSocket,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let flush = poll_fn(|cx| {
            let mut poll = || Pin::new(&mut *socket).poll_flush(cx).map_err(|_| ());
            if self.protected.is_some() {
                // MuxStream queues data. Its writer holds the authority when
                // polling the physical bridge, without passing through OwnedIo.
                poll()
            } else {
                self.authority.publish(poll).unwrap_or(Poll::Ready(Err(())))
            }
        });
        tokio::select! { biased;
            _ = lease.cancelled() => return Err(()),
            result = tokio::time::timeout_at(self.authority.deadline().into(), flush) => result.map_err(|_| ())??,
        }
        if let Some(guard) = self.protected {
            // MuxStream only flushes when the queue and in-flight frame are gone.
            guard.finish();
        }
        Ok(())
    }
}

#[cfg(test)]
type WritePause = (
    Option<uuid::Uuid>,
    tokio::sync::oneshot::Sender<()>,
    std::sync::mpsc::Receiver<()>,
);

#[cfg(test)]
#[derive(Default)]
pub(in crate::runtime) struct TestOutput(Mutex<Option<WritePause>>);

#[cfg(test)]
impl TestOutput {
    pub(in crate::runtime) fn pause(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        self.arm(None)
    }

    pub(in crate::runtime) fn pause_for(
        &self,
        connection: uuid::Uuid,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        self.arm(Some(connection))
    }

    fn arm(
        &self,
        connection: Option<uuid::Uuid>,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        assert!(
            self.0
                .lock()
                .unwrap()
                .replace((connection, entered, wait))
                .is_none()
        );
        (ready, release)
    }

    pub(super) fn before_write(&self, connection: uuid::Uuid) {
        if let Some(pause) = self.take_pause(connection) {
            Self::wait_for_release(pause);
        }
    }

    pub(super) async fn before_graph_write(&self, connection: uuid::Uuid) {
        if let Some(pause) = self.take_pause(connection) {
            // The test keeps a connection's writer paused while other sockets advance.
            tokio::task::spawn_blocking(move || Self::wait_for_release(pause))
                .await
                .expect("graph writer pause task");
        }
    }

    fn take_pause(&self, connection: uuid::Uuid) -> Option<WritePause> {
        let mut slot = self.0.lock().unwrap();
        if slot
            .as_ref()
            .is_some_and(|(expected, _, _)| expected.is_none_or(|id| id == connection))
        {
            slot.take()
        } else {
            None
        }
    }

    fn wait_for_release((_, entered, release): WritePause) {
        let _ = entered.send(());
        let _ = release.recv_timeout(std::time::Duration::from_secs(4));
    }
}
