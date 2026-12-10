//! Recipient stream: staged notice, commit, one pane.sock decision, result.
use super::{DeliveryLane, ReplyProof, read, send};
use crate::runtime::{
    Error, Result, Shared,
    bridge::{mux::SendFence, realm::WeakActor, stream::MuxStream},
    lifecycle::{ClientLease, ConnectionGrant, RunSendGate},
    panes::remote_approval_recipients::{Phase, Recipient, RecipientKey},
};
use sodashitsu_protocol::graph_agent::{Failure, Request, Response, Run};
use sodashitsu_pty::InputWrite;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::oneshot;
use uuid::Uuid;

pub(super) async fn run(
    mut stream: MuxStream,
    shared: Arc<Shared>,
    grant: ConnectionGrant,
    actor: WeakActor,
    lease: Arc<ClientLease>,
    slot: Arc<Mutex<Option<ReplyProof>>>,
    _fence: Arc<SendFence>,
    request_id: u64,
    offer_id: Uuid,
    run: Run,
    text: String,
) -> Result<()> {
    let lane = DeliveryLane(Arc::new(Mutex::new(true)));
    let gate = Arc::new(RunSendGate::default());
    let stream_id = match sodashitsu_domain::new_id() {
        Ok(id) => id,
        Err(_) => {
            super::approval_retire::retire(stream).await;
            return Err(Error::Internal);
        }
    };
    let key = RecipientKey {
        pane: run.pane_id,
        run: run.run_id,
        offer: offer_id,
    };
    let stage_deadline = Instant::now() + Duration::from_secs(5);
    let row = Recipient {
        run,
        stream: stream_id,
        gate: gate.clone(),
        deadline: stage_deadline,
        phase: Phase::Staged,
    };
    let mut staged = false;
    let result = async {
        // Own cleanup before enqueue; an abandoned stage reply can race its
        // insertion, so all post-enqueue paths retire this exact row.
        staged = true;
        tokio::time::timeout(stage_deadline.saturating_duration_since(Instant::now()), shared.panes.stage_remote_approval(key, row)).await.map_err(|_| Error::Unavailable)??;
        let delivery = shared.panes.graph_remote_input_with_recipient(grant, actor.clone(), lease.clone(),
            lane.0.clone(), run, text, Instant::now() + Duration::from_secs(4));
        tokio::pin!(delivery);
        let ended = stream.peer_ended(); tokio::pin!(ended);
        let (outcome, proof) = tokio::select! { biased;
            _ = &mut ended => { if let Ok(mut live) = lane.0.lock() { *live = false; } delivery.await },
            result = &mut delivery => result,
        };
        let (InputWrite::Written(n), Some(proof)) = (outcome, proof) else {
            let failure = match outcome { InputWrite::Unwritten | InputWrite::Written(0) => Failure::Rejected,
                InputWrite::Partial(_) => Failure::Partial, _ => Failure::Unknown };
            return send(&mut stream, Response::Error { request_id, failure }).await;
        };
        if n == 0 { return Err(Error::Conflict); }
        shared.panes.delivered_remote_approval(key, stream_id, gate.clone(), proof.clone()).await?;
        send(&mut stream, Response::ApprovalDelivered { request_id, offer_id, run }).await?;
        let remaining = stage_deadline.saturating_duration_since(Instant::now());
        let commit = tokio::select! { biased;
            _ = actor.ended() => return Err(Error::Closed),
            value = tokio::time::timeout(remaining, read(&mut stream)) => value.map_err(|_| Error::Unavailable)??,
        };
        let remaining_ms = match commit { Request::ApprovalCommit { request_id: r, offer_id: o, remaining_ms } if r == request_id && o == offer_id => remaining_ms, _ => return Err(Error::Conflict) };
        let deadline = Instant::now() + Duration::from_millis(remaining_ms).min(Duration::from_secs(60));
        let (fresh, kind) = shared.panes.fresh_recipient_for_reply(&proof, deadline.min(Instant::now() + Duration::from_secs(4))).await?;
        let (relay, receive) = oneshot::channel();
        shared.panes.commit_remote_approval(key, stream_id, gate.clone(), fresh.clone(), kind, deadline, relay).await?;
        *slot.lock().map_err(|_| Error::Internal)? = Some(ReplyProof::Recipient(proof.clone(), fresh, gate.clone(), None));
        send(&mut stream, Response::ApprovalCommitted { request_id, offer_id }).await?;
        // There is no read future during this wait. peer_ended uses its own
        // waker, and actor termination covers realm revocation independently.
        let mut request = wait_for_decision(stream.peer_ended(), actor.ended(), receive, deadline).await?;
        if !request.input_gate.is_current() || Instant::now() >= request.deadline { return Err(Error::Conflict); }
        let ms = request.deadline.saturating_duration_since(Instant::now()).as_millis().min(2000) as u64;
        if ms == 0 { return Err(Error::Conflict); }
        *slot.lock().map_err(|_| Error::Internal)? = Some(ReplyProof::Recipient(proof.clone(), request.fresh.clone(), gate.clone(), Some(request.input_gate.clone())));
        send(&mut stream, Response::ApprovalDecision { request_id, offer_id, decision: request.decision, remaining_ms: ms }).await?;
        let result = tokio::select! { biased;
            _ = request.reply.closed() => { request.input_gate.revoke(); return Err(Error::Closed); },
            value = tokio::time::timeout(request.deadline.saturating_duration_since(Instant::now()), read(&mut stream)) => value.map_err(|_| Error::Unavailable)??,
        };
        match result {
            Request::ApprovalResult { request_id: r, offer_id: o, decision, outcome } if r == request_id && o == offer_id && decision == request.decision => { let _ = request.reply.send(Ok(outcome)); Ok(()) },
            _ => Err(Error::Conflict),
        }
    }.await;
    gate.close();
    if staged {
        while shared
            .panes
            .retire_remote_approval(key, stream_id, gate.clone())
            .await
            .is_err()
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
    drop(lane);
    super::approval_retire::retire(stream).await;
    // Keep the grant registered through replies, exact row cleanup and mux retirement.
    drop(lease);
    result
}

// The peer and actor futures remain registered throughout the committed wait.
async fn wait_for_decision<T>(
    peer_ended: impl std::future::Future<Output = ()>,
    actor_ended: impl std::future::Future<Output = ()>,
    receive: oneshot::Receiver<T>,
    deadline: Instant,
) -> Result<T> {
    tokio::pin!(peer_ended);
    tokio::pin!(actor_ended);
    tokio::select! { biased;
        _ = &mut peer_ended => Err(Error::Closed),
        _ = &mut actor_ended => Err(Error::Closed),
        value = tokio::time::timeout(deadline.saturating_duration_since(Instant::now()), receive) =>
            value.map_err(|_| Error::Unavailable)?.map_err(|_| Error::Closed),
    }
}

#[cfg(test)]
mod committed_wait_tests {
    use super::*;

    #[tokio::test]
    async fn committed_wait_finishes_when_peer_or_actor_ends() {
        for peer in [true, false] {
            let (ended_tx, ended_rx) = oneshot::channel::<()>();
            let (_decision_tx, decision_rx) = oneshot::channel::<()>();
            let ended = async move {
                let _ = ended_rx.await;
            };
            let never = std::future::pending();
            let wait = async move {
                if peer {
                    wait_for_decision(
                        ended,
                        never,
                        decision_rx,
                        Instant::now() + Duration::from_secs(30),
                    )
                    .await
                } else {
                    wait_for_decision(
                        never,
                        ended,
                        decision_rx,
                        Instant::now() + Duration::from_secs(30),
                    )
                    .await
                }
            };
            ended_tx.send(()).unwrap();
            assert!(matches!(
                tokio::time::timeout(Duration::from_secs(1), wait).await,
                Ok(Err(Error::Closed))
            ));
        }
    }
}
