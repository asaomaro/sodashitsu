//! A-owned GraphAgent streams for one delegated approval. No mutation replay.
use super::remote_pair::{RemoteApprovalWrite, RemoteScope};
use crate::runtime::{
    Error, Result,
    bridge::{
        mux::{PhysicalWrite, SendFence},
        stream::MuxStream,
    },
    machines::link,
};
use sodashitsu_machines::control::{
    ChannelKind, GRAPH_AGENT_CAPABILITY, GRAPH_APPROVAL_DELEGATE_CAPABILITY, Role,
};
use sodashitsu_protocol::{
    graph_agent::{self, Request, Response, Run},
    pane_invocation::approval_reply::{Decision, Outcome},
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

enum Phase {
    Initial(Arc<RemoteScope>, bool),
    Reply(Arc<RemoteApprovalWrite>),
    Decision(
        Arc<RemoteApprovalWrite>,
        Arc<crate::runtime::lifecycle::RunSendGate>,
    ),
    Receipt {
        proof: crate::runtime::machines::graph_proof::RemoteProof,
        clients: Arc<crate::runtime::lifecycle::Clients>,
        attempt: Arc<crate::runtime::lifecycle::RunSendGate>,
        deadline: Instant,
    },
}
impl Phase {
    fn with_current<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        match self {
            Self::Initial(scope, reserved) => {
                if *reserved {
                    scope.write_if_current(f)
                } else {
                    scope.with_current(f)
                }
            }
            Self::Reply(scope) => scope.with_current(f),
            Self::Decision(scope, attempt) => {
                attempt.while_open(|| scope.with_current(f)).flatten()
            }
            Self::Receipt {
                proof,
                clients,
                attempt,
                deadline,
            } => clients.while_running(|| {
                let _attempt = attempt.lock_open()?;
                proof
                    .with_connection(|| {
                        if Instant::now() < *deadline {
                            Some(f())
                        } else {
                            None
                        }
                    })
                    .flatten()
            }),
        }
    }
}
struct FenceSlot(Mutex<Option<Arc<Phase>>>);
impl FenceSlot {
    fn set(&self, phase: Phase) -> Result<()> {
        *self.0.lock().map_err(|_| Error::Internal)? = Some(Arc::new(phase));
        Ok(())
    }
    fn with_current<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        // Held across the physical callback. Setters must never hold source or
        // rule locks when acquiring this slot.
        let slot = self.0.lock().ok()?;
        slot.as_ref()?.with_current(f)
    }
}
pub(in crate::runtime::panes) struct DelegateStream {
    stream: Option<MuxStream>,
    link: link::Handle,
    realm: Uuid,
    slot: Arc<FenceSlot>,
    _fence: Arc<SendFence>,
    request_id: u64,
    offer_id: Uuid,
    initial: Arc<RemoteScope>,
}
impl DelegateStream {
    pub async fn open(
        link: link::Handle,
        scope: Arc<RemoteScope>,
        reserved: bool,
        request_id: u64,
        offer_id: Uuid,
    ) -> Result<Self> {
        let expected = if reserved {
            scope.destination()
        } else {
            scope.source()
        };
        if !expected.matches_link(&link) || scope.with_current(|| ()).is_none() {
            return Err(Error::Conflict);
        }
        if !link
            .info()
            .capabilities
            .iter()
            .any(|c| c == GRAPH_APPROVAL_DELEGATE_CAPABILITY)
            || !link
                .info()
                .capabilities
                .iter()
                .any(|c| c == GRAPH_AGENT_CAPABILITY)
            || offer_id.is_nil()
        {
            return Err(Error::Conflict);
        }
        let ready = tokio::time::timeout(Duration::from_secs(5), link.realm(Role::GraphAgent))
            .await
            .map_err(|_| Error::Unavailable)??;
        let realm = ready.realm;
        let stream = match link.open(realm, ChannelKind::GraphAgent).await {
            Ok(stream) => stream,
            Err(error) => {
                let _ = link.close_realm(realm).await;
                return Err(error);
            }
        };
        let slot = Arc::new(FenceSlot(Mutex::new(Some(Arc::new(Phase::Initial(
            scope.clone(),
            reserved,
        ))))));
        let check = slot.clone();
        let physical = slot.clone();
        let fence = Arc::new(SendFence {
            #[cfg(test)]
            after_data_check: None,
            check: Box::new(move || check.with_current(|| ()).is_some()),
            run_gate: None,
            physical_write: Some(PhysicalWrite {
                deadline: None,
                authorize: Box::new(move |poll| physical.with_current(poll)),
            }),
        });
        if let Err(error) = stream.install_send_fence(&fence) {
            let retired = stream.retired();
            let drained = stream.physical_drained();
            drop(stream);
            if !retired.await {
                drained.await;
            }
            let _ = link.close_realm(realm).await;
            return Err(error);
        }
        Ok(Self {
            stream: Some(stream),
            link,
            realm,
            slot,
            _fence: fence,
            request_id,
            offer_id,
            initial: scope,
        })
    }
    /// Called by the owning task on every exit before it releases its realm.
    pub async fn close(mut self) {
        if let Some(stream) = self.stream.take() {
            let retired = stream.retired();
            let drained = stream.physical_drained();
            drop(stream);
            if !retired.await {
                drained.await;
            }
        }
        let _ = self.link.close_realm(self.realm).await;
    }
    async fn exchange(&mut self, request: Request) -> Result<Response> {
        let bytes = serde_json::to_vec(&request).map_err(|_| Error::Internal)?;
        Request::parse(&bytes).map_err(|_| Error::InvalidInput)?;
        let stream = self.stream.as_mut().ok_or(Error::Closed)?;
        tokio::time::timeout(Duration::from_secs(5), async {
            stream
                .write_all(&(bytes.len() as u32).to_be_bytes())
                .await
                .map_err(|_| Error::Closed)?;
            stream.write_all(&bytes).await.map_err(|_| Error::Closed)?;
            stream.flush().await.map_err(|_| Error::Closed)?;
            let size = stream.read_u32().await.map_err(|_| Error::Closed)? as usize;
            if size == 0 || size > graph_agent::FRAME_BYTES {
                return Err(Error::InvalidInput);
            }
            let mut bytes = vec![0; size];
            stream
                .read_exact(&mut bytes)
                .await
                .map_err(|_| Error::Closed)?;
            Response::parse(&bytes).map_err(|_| Error::InvalidInput)
        })
        .await
        .map_err(|_| Error::Unavailable)?
    }
    pub async fn prepare(&mut self, run: Run, round: u64, lines: u16) -> Result<(String, bool)> {
        let _permit = tokio::time::timeout(
            Duration::from_secs(5),
            self.initial.source().tail_lock().acquire_owned(),
        )
        .await
        .map_err(|_| Error::Unavailable)?
        .map_err(|_| Error::Closed)?;
        match self
            .exchange(Request::ApprovalPrepare {
                request_id: self.request_id,
                offer_id: self.offer_id,
                run,
                round,
                lines,
            })
            .await?
        {
            Response::ApprovalPrepared {
                request_id,
                offer_id,
                run: found,
                round: actual,
                text,
                can_reply,
            } if request_id == self.request_id
                && offer_id == self.offer_id
                && actual == round
                && same_run(run, found)
                && self.initial.accept_tail(graph_agent::Cause::Blocked(round)) =>
            {
                Ok((text, can_reply))
            }
            _ => Err(Error::Conflict),
        }
    }
    pub async fn deliver(&mut self, run: Run, text: String) -> super::remote_lane::Receipt {
        use super::remote_lane::Receipt;
        use graph_agent::Failure;
        let response = self
            .exchange(Request::ApprovalDeliver {
                request_id: self.request_id,
                offer_id: self.offer_id,
                run,
                text,
            })
            .await;
        match response {
            Ok(Response::ApprovalDelivered {
                request_id,
                offer_id,
                run: found,
            }) if request_id == self.request_id
                && offer_id == self.offer_id
                && same_run(run, found) =>
            {
                Receipt::Written
            }
            Ok(Response::Error {
                request_id,
                failure:
                    Failure::Unavailable
                    | Failure::Missing
                    | Failure::Changed
                    | Failure::Busy
                    | Failure::Rejected,
            }) if request_id == self.request_id => Receipt::Unwritten,
            Ok(Response::Error {
                request_id,
                failure: Failure::Partial,
            }) if request_id == self.request_id => Receipt::Partial,
            _ => Receipt::Unknown,
        }
    }
    pub async fn arm(&mut self, scope: Arc<RemoteApprovalWrite>, remaining_ms: u64) -> Result<()> {
        self.slot.set(Phase::Reply(scope))?;
        match self
            .exchange(Request::ApprovalArm {
                request_id: self.request_id,
                offer_id: self.offer_id,
                remaining_ms,
            })
            .await?
        {
            Response::ApprovalArmed {
                request_id,
                offer_id,
            } if request_id == self.request_id && offer_id == self.offer_id => Ok(()),
            _ => Err(Error::Conflict),
        }
    }
    pub async fn commit(
        &mut self,
        scope: Arc<RemoteApprovalWrite>,
        remaining_ms: u64,
    ) -> Result<()> {
        self.slot.set(Phase::Reply(scope))?;
        match self
            .exchange(Request::ApprovalCommit {
                request_id: self.request_id,
                offer_id: self.offer_id,
                remaining_ms,
            })
            .await?
        {
            Response::ApprovalCommitted {
                request_id,
                offer_id,
            } if request_id == self.request_id && offer_id == self.offer_id => Ok(()),
            _ => Err(Error::Conflict),
        }
    }
    pub fn peer_ended(
        &self,
    ) -> Result<impl std::future::Future<Output = ()> + Send + 'static + use<>> {
        Ok(self.stream.as_ref().ok_or(Error::Closed)?.peer_ended())
    }
    pub async fn receive_decision(&mut self, deadline: Instant) -> Result<(Decision, u64)> {
        let stream = self.stream.as_mut().ok_or(Error::Closed)?;
        let response =
            tokio::time::timeout(deadline.saturating_duration_since(Instant::now()), async {
                let size = stream.read_u32().await.map_err(|_| Error::Closed)? as usize;
                if size == 0 || size > graph_agent::FRAME_BYTES {
                    return Err(Error::InvalidInput);
                }
                let mut bytes = vec![0; size];
                stream
                    .read_exact(&mut bytes)
                    .await
                    .map_err(|_| Error::Closed)?;
                Response::parse(&bytes).map_err(|_| Error::InvalidInput)
            })
            .await
            .map_err(|_| Error::Unavailable)??;
        match response {
            Response::ApprovalDecision {
                request_id,
                offer_id,
                decision,
                remaining_ms,
            } if request_id == self.request_id && offer_id == self.offer_id => {
                Ok((decision, remaining_ms))
            }
            _ => Err(Error::Conflict),
        }
    }
    pub async fn send_result(
        &mut self,
        scope: &RemoteApprovalWrite,
        attempt: Arc<crate::runtime::lifecycle::RunSendGate>,
        deadline: Instant,
        decision: Decision,
        outcome: Outcome,
    ) -> Result<()> {
        self.slot.set(Phase::Receipt {
            proof: scope.recipient_remote().ok_or(Error::Conflict)?,
            clients: scope.clients.clone(),
            attempt,
            deadline,
        })?;
        let request = Request::ApprovalResult {
            request_id: self.request_id,
            offer_id: self.offer_id,
            decision,
            outcome,
        };
        let bytes = serde_json::to_vec(&request).map_err(|_| Error::Internal)?;
        Request::parse(&bytes).map_err(|_| Error::InvalidInput)?;
        let stream = self.stream.as_mut().ok_or(Error::Closed)?;
        tokio::time::timeout(deadline.saturating_duration_since(Instant::now()), async {
            stream
                .write_all(&(bytes.len() as u32).to_be_bytes())
                .await
                .map_err(|_| Error::Closed)?;
            stream.write_all(&bytes).await.map_err(|_| Error::Closed)?;
            stream.flush().await.map_err(|_| Error::Closed)
        })
        .await
        .map_err(|_| Error::OutcomeUnknown)?
    }
    pub async fn decide(
        &mut self,
        scope: Arc<RemoteApprovalWrite>,
        decision: Decision,
        remaining_ms: u64,
        attempt: Arc<crate::runtime::lifecycle::RunSendGate>,
    ) -> Result<Outcome> {
        self.slot.set(Phase::Decision(scope, attempt))?;
        match tokio::time::timeout(
            Duration::from_millis(remaining_ms),
            self.exchange(Request::ApprovalDecide {
                request_id: self.request_id,
                offer_id: self.offer_id,
                decision,
                remaining_ms,
            }),
        )
        .await
        .map_err(|_| Error::OutcomeUnknown)??
        {
            Response::ApprovalResult {
                request_id,
                offer_id,
                decision: d,
                outcome,
            } if request_id == self.request_id && offer_id == self.offer_id && d == decision => {
                Ok(outcome)
            }
            _ => Err(Error::OutcomeUnknown),
        }
    }
}
fn same_run(a: Run, b: Run) -> bool {
    a.workspace_id == b.workspace_id
        && a.tab_id == b.tab_id
        && a.pane_id == b.pane_id
        && a.run_id == b.run_id
        && a.agent_id == b.agent_id
}
impl Drop for DelegateStream {
    fn drop(&mut self) {
        let Some(stream) = self.stream.take() else {
            return;
        };
        let retired = stream.retired();
        let drained = stream.physical_drained();
        drop(stream);
        let link = self.link.clone();
        let realm = self.realm;
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                if !retired.await {
                    drained.await;
                }
                let _ = link.close_realm(realm).await;
            });
        }
    }
}

/// The worker, rather than the graph flight, owns the stream until retirement.
/// Dropping the last handle ends the worker; accepted commands finish first.
pub(in crate::runtime::panes) struct DelegateHandle {
    send: tokio::sync::mpsc::Sender<DelegateCommand>,
    ended: tokio::sync::watch::Receiver<bool>,
}
pub(in crate::runtime::panes) enum DelegateCommand {
    Arm(
        Arc<RemoteApprovalWrite>,
        u64,
        tokio::sync::oneshot::Sender<Result<()>>,
    ),
    Commit(
        Arc<RemoteApprovalWrite>,
        u64,
        tokio::sync::oneshot::Sender<Result<()>>,
    ),
    Wait(
        Instant,
        Arc<crate::runtime::lifecycle::RunSendGate>,
        tokio::sync::oneshot::Sender<Result<(Decision, u64)>>,
    ),
    Decide(
        Arc<RemoteApprovalWrite>,
        Decision,
        u64,
        Arc<crate::runtime::lifecycle::RunSendGate>,
        tokio::sync::oneshot::Sender<Result<Outcome>>,
    ),
    Result(
        Arc<RemoteApprovalWrite>,
        Arc<crate::runtime::lifecycle::RunSendGate>,
        Instant,
        Decision,
        Outcome,
        tokio::sync::oneshot::Sender<Result<()>>,
    ),
}
impl DelegateHandle {
    pub fn channel() -> (
        Self,
        tokio::sync::mpsc::Receiver<DelegateCommand>,
        tokio::sync::watch::Sender<bool>,
    ) {
        let (send, receive) = tokio::sync::mpsc::channel(1);
        let (done, ended) = tokio::sync::watch::channel(false);
        (Self { send, ended }, receive, done)
    }
    pub async fn arm(&self, scope: Arc<RemoteApprovalWrite>, ms: u64) -> Result<()> {
        let (reply, wait) = tokio::sync::oneshot::channel();
        self.send
            .send(DelegateCommand::Arm(scope, ms, reply))
            .await
            .map_err(|_| Error::Closed)?;
        wait.await.map_err(|_| Error::Closed)?
    }
    pub async fn commit(&self, scope: Arc<RemoteApprovalWrite>, ms: u64) -> Result<()> {
        let (reply, wait) = tokio::sync::oneshot::channel();
        self.send
            .send(DelegateCommand::Commit(scope, ms, reply))
            .await
            .map_err(|_| Error::Closed)?;
        wait.await.map_err(|_| Error::Closed)?
    }
    pub async fn receive_decision(
        &self,
        deadline: Instant,
        live: Arc<crate::runtime::lifecycle::RunSendGate>,
    ) -> Result<(Decision, u64)> {
        let (reply, wait) = tokio::sync::oneshot::channel();
        self.send
            .send(DelegateCommand::Wait(deadline, live, reply))
            .await
            .map_err(|_| Error::Closed)?;
        wait.await.map_err(|_| Error::Closed)?
    }
    pub async fn decide(
        &self,
        scope: Arc<RemoteApprovalWrite>,
        decision: Decision,
        ms: u64,
        attempt: Arc<crate::runtime::lifecycle::RunSendGate>,
    ) -> Result<Outcome> {
        let (reply, wait) = tokio::sync::oneshot::channel();
        self.send
            .send(DelegateCommand::Decide(scope, decision, ms, attempt, reply))
            .await
            .map_err(|_| Error::Closed)?;
        wait.await.map_err(|_| Error::OutcomeUnknown)?
    }
    pub async fn send_result(
        &self,
        scope: Arc<RemoteApprovalWrite>,
        attempt: Arc<crate::runtime::lifecycle::RunSendGate>,
        deadline: Instant,
        decision: Decision,
        outcome: Outcome,
    ) -> Result<()> {
        let (reply, wait) = tokio::sync::oneshot::channel();
        self.send
            .send(DelegateCommand::Result(
                scope, attempt, deadline, decision, outcome, reply,
            ))
            .await
            .map_err(|_| Error::Closed)?;
        wait.await.map_err(|_| Error::Closed)?
    }
    pub async fn ended(&mut self) {
        if !*self.ended.borrow() {
            let _ = self.ended.wait_for(|v| *v).await;
        }
    }
}
/// The caller registers this future in the Hub JoinSet before exposing a handle.
pub(in crate::runtime::panes) async fn source_worker(
    link: link::Handle,
    scope: Arc<RemoteScope>,
    offer: Uuid,
    run: Run,
    round: u64,
    lines: u16,
    mut commands: tokio::sync::mpsc::Receiver<DelegateCommand>,
    done: tokio::sync::watch::Sender<bool>,
    reply: tokio::sync::oneshot::Sender<Result<(String, bool)>>,
) {
    let mut stream = match DelegateStream::open(link, scope, false, 1, offer).await {
        Ok(v) => v,
        Err(e) => {
            let _ = reply.send(Err(e));
            done.send_replace(true);
            return;
        }
    };
    let result = stream.prepare(run, round, lines).await;
    let keep = matches!(&result, Ok((_, true)));
    if reply.send(result).is_ok() && keep {
        command_loop(&mut stream, &mut commands, true).await;
    }
    done.send_replace(true);
    stream.close().await;
}
pub(in crate::runtime::panes) async fn recipient_worker(
    link: link::Handle,
    scope: Arc<RemoteScope>,
    offer: Uuid,
    run: Run,
    text: String,
    mut commands: tokio::sync::mpsc::Receiver<DelegateCommand>,
    done: tokio::sync::watch::Sender<bool>,
    reply: tokio::sync::oneshot::Sender<super::remote_lane::Receipt>,
) {
    let mut stream = match DelegateStream::open(link, scope, true, 1, offer).await {
        Ok(v) => v,
        Err(_) => {
            let _ = reply.send(super::remote_lane::Receipt::Unwritten);
            done.send_replace(true);
            return;
        }
    };
    let receipt = stream.deliver(run, text).await;
    let keep = receipt == super::remote_lane::Receipt::Written;
    if reply.send(receipt).is_ok() && keep {
        command_loop(&mut stream, &mut commands, false).await;
    }
    done.send_replace(true);
    stream.close().await;
}
async fn command_loop(
    stream: &mut DelegateStream,
    commands: &mut tokio::sync::mpsc::Receiver<DelegateCommand>,
    source: bool,
) {
    // No response or mutation can change the role of a dedicated stream.
    let mut phase = if source { 0u8 } else { 2u8 };
    loop {
        let ended = match stream.peer_ended() {
            Ok(v) => v,
            Err(_) => break,
        };
        tokio::pin!(ended);
        let command =
            tokio::select! { biased; _ = &mut ended => break, value = commands.recv() => value };
        match command {
            Some(DelegateCommand::Arm(scope, ms, reply)) if phase == 0 => {
                let result = stream.arm(scope, ms).await;
                let ok = result.is_ok();
                let _ = reply.send(result);
                if !ok {
                    break;
                }
                phase = 1;
            }
            Some(DelegateCommand::Decide(scope, decision, ms, gate, reply)) if phase == 1 => {
                let _ = reply.send(stream.decide(scope, decision, ms, gate).await);
                break;
            }
            Some(DelegateCommand::Commit(scope, ms, reply)) if phase == 2 => {
                let result = stream.commit(scope, ms).await;
                let ok = result.is_ok();
                let _ = reply.send(result);
                if !ok {
                    break;
                }
                phase = 3;
            }
            Some(DelegateCommand::Wait(deadline, live, reply)) if phase == 3 => {
                let result = tokio::select! { biased; _ = live.ended() => Err(Error::Conflict), result = stream.receive_decision(deadline) => result };
                let ok = result.is_ok();
                let _ = reply.send(result);
                if !ok {
                    break;
                }
                phase = 4;
            }
            Some(DelegateCommand::Result(scope, gate, deadline, decision, outcome, reply))
                if phase == 4 =>
            {
                let _ = reply.send(
                    stream
                        .send_result(&scope, gate, deadline, decision, outcome)
                        .await,
                );
                break;
            }
            Some(_) | None => break,
        }
    }
}
