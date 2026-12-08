//! One approval-source stream. It owns its worker and mux retirement.
use super::{DeliveryLane, ReplyProof, read, send};
use crate::runtime::{
    Error, Result, Shared,
    bridge::{mux::SendFence, realm::WeakActor, stream::MuxStream},
    lifecycle::{ClientLease, ConnectionGrant},
};
use sodashitsu_protocol::graph_agent::{Cause, Request, Response, Run};
use sodashitsu_pty::{InputGate, InputWrite};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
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
    round: u64,
    lines: u16,
) -> Result<()> {
    let lane = DeliveryLane(Arc::new(Mutex::new(true)));
    let result = async {
        let (original, material) = shared
            .panes
            .graph_remote_tail(
                grant.clone(),
                actor.clone(),
                lease,
                lane.0.clone(),
                run,
                Cause::Blocked(round),
                true,
                lines,
                Instant::now() + Duration::from_secs(4),
            )
            .await?;
        let text = material.lines.join("\n");
        if text.len() > sodashitsu_protocol::graph_agent::BODY_BYTES {
            return Err(Error::ObservationLimit);
        }
        *slot.lock().map_err(|_| Error::Internal)? = Some(ReplyProof::Tail(
            original.clone(),
            material.pinned,
            material.output,
        ));
        let can_reply = material.prepared.is_some();
        send(
            &mut stream,
            Response::ApprovalPrepared {
                request_id,
                offer_id,
                run,
                round,
                text,
                can_reply,
            },
        )
        .await?;
        let Some(prepared) = material.prepared else {
            return Ok(());
        };
        let arm = tokio::select! { biased;
            _ = actor.ended() => return Err(Error::Closed),
            value = tokio::time::timeout(Duration::from_secs(5), read(&mut stream)) =>
                value.map_err(|_| Error::Unavailable)??,
        };
        let remaining_ms = match arm {
            Request::ApprovalArm {
                request_id: r,
                offer_id: o,
                remaining_ms,
            } if r == request_id && o == offer_id => remaining_ms,
            _ => return Err(Error::Conflict),
        };
        let deadline =
            Instant::now() + Duration::from_millis(remaining_ms).min(Duration::from_secs(60));
        let (armed, fresh) = shared
            .panes
            .graph_remote_approval_source_fresh(&original, &prepared, deadline)
            .await?;
        *slot.lock().map_err(|_| Error::Internal)? =
            Some(ReplyProof::Tail(armed, fresh, Some(prepared.stamp.clone())));
        send(
            &mut stream,
            Response::ApprovalArmed {
                request_id,
                offer_id,
            },
        )
        .await?;
        let wait = deadline.saturating_duration_since(Instant::now());
        let decision = tokio::select! { biased;
            _ = actor.ended() => return Err(Error::Closed),
            value = tokio::time::timeout(wait, read(&mut stream)) =>
                value.map_err(|_| Error::Unavailable)??,
        };
        let (decision, remaining_ms) = match decision {
            Request::ApprovalDecide {
                request_id: r,
                offer_id: o,
                decision,
                remaining_ms,
            } if r == request_id && o == offer_id => (decision, remaining_ms),
            _ => return Err(Error::Conflict),
        };
        let decide_deadline = deadline
            .min(Instant::now() + Duration::from_millis(remaining_ms).min(Duration::from_secs(2)));
        let (source, fresh) = match shared.panes.graph_remote_approval_source_fresh(&original, &prepared, decide_deadline).await {
            Ok(value) => value,
            Err(_) => {
                *slot.lock().map_err(|_| Error::Internal)? = None;
                return send(&mut stream, Response::ApprovalResult { request_id, offer_id, decision,
                    outcome: sodashitsu_protocol::pane_invocation::approval_reply::Outcome::Unwritten }).await;
            }
        };
        let input_gate = Arc::new(InputGate::default());
        let decision_task = shared.panes.graph_remote_approval_key(
            source,
            prepared,
            fresh,
            decision,
            input_gate.clone(),
        );
        tokio::pin!(decision_task);
        let ended = stream.peer_ended();
        tokio::pin!(ended);
        let result = tokio::select! { biased;
            _ = &mut ended => { input_gate.revoke(); decision_task.await },
            _ = actor.ended() => { input_gate.revoke(); decision_task.await },
            result = &mut decision_task => result,
        };
        *slot.lock().map_err(|_| Error::Internal)? = None;
        let outcome = match result {
            InputWrite::Written(1) => {
                sodashitsu_protocol::pane_invocation::approval_reply::Outcome::Written
            }
            InputWrite::Unwritten | InputWrite::Written(0) => {
                sodashitsu_protocol::pane_invocation::approval_reply::Outcome::Unwritten
            }
            _ => sodashitsu_protocol::pane_invocation::approval_reply::Outcome::Unknown,
        };
        send(
            &mut stream,
            Response::ApprovalResult {
                request_id,
                offer_id,
                decision,
                outcome,
            },
        )
        .await
    }
    .await;
    drop(lane);
    // A lost connection after admission never changes a tracked result into a
    // replay. The future above owns the input until settlement.
    super::approval_retire::retire(stream).await;
    result
}
