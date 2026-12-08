//! Hub-owned staged recipient rows. All calls are made on the Hub's serial
//! state turn; a row never owns or replaces its GraphAgent worker's permit.
use super::graph_remote_input::DeliveredRecipientProof;
use crate::runtime::{Error, Result, lifecycle::RunSendGate};
use sodashitsu_protocol::{
    graph_agent::Run,
    pane_invocation::approval_reply::{Decision, Outcome},
};
use std::{collections::BTreeMap, sync::Arc, time::Instant};
use tokio::sync::oneshot;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(in crate::runtime) struct RecipientKey {
    pub pane: Uuid,
    pub run: Uuid,
    pub offer: Uuid,
}

/// One admitted pane.sock decision. Dropping `reply` signals caller
/// cancellation; the stream worker keeps ownership of any accepted result.
pub(in crate::runtime) struct RemoteDecision {
    pub decision: Decision,
    pub input_gate: Arc<sodashitsu_pty::InputGate>,
    pub fresh: crate::runtime::panes::PinnedActor,
    pub deadline: Instant,
    pub reply: oneshot::Sender<Result<Outcome>>,
}

pub(in crate::runtime) struct Recipient {
    pub run: Run,
    pub stream: Uuid,
    pub gate: Arc<RunSendGate>,
    pub deadline: Instant,
    pub phase: Phase,
}

pub(in crate::runtime) enum Phase {
    Staged,
    Delivered(DeliveredRecipientProof),
    Active {
        proof: DeliveredRecipientProof,
        relay: oneshot::Sender<RemoteDecision>,
    },
    Admitted,
}

#[derive(Default)]
pub(super) struct Recipients(BTreeMap<RecipientKey, Recipient>);
impl Recipients {
    /// The caller checks the same key against local pending and RuleState
    /// offers in this same Hub state turn, before inserting this row.
    pub fn stage(&mut self, key: RecipientKey, row: Recipient, local_conflict: bool) -> Result<()> {
        if local_conflict
            || key.offer.is_nil()
            || key.pane.is_nil()
            || key.run.is_nil()
            || key.pane != row.run.pane_id
            || key.run != row.run.run_id
            || row.stream.is_nil()
            || Instant::now() >= row.deadline
            || !matches!(&row.phase, Phase::Staged)
            || self.0.contains_key(&key)
        {
            return Err(Error::Conflict);
        }
        let gate = row.gate.clone();
        let _live = gate.lock_open().ok_or(Error::Conflict)?;
        self.0.insert(key, row);
        Ok(())
    }
    /// Called in the Hub's stop transition before it drains or joins workers.
    /// The worker still owns any accepted PTY input and transport permit.
    pub fn shutdown(&mut self) {
        for row in std::mem::take(&mut self.0).into_values() {
            row.gate.close();
        }
    }
    pub fn contains(&self, key: RecipientKey) -> bool {
        self.0.contains_key(&key)
    }
    pub fn exact(
        &mut self,
        key: RecipientKey,
        stream: Uuid,
        gate: &Arc<RunSendGate>,
    ) -> Option<&mut Recipient> {
        self.0
            .get_mut(&key)
            .filter(|row| row.stream == stream && Arc::ptr_eq(&row.gate, gate))
    }
    /// Attach only the evidence returned by the completed tracked input.
    pub fn delivered(
        &mut self,
        key: RecipientKey,
        stream: Uuid,
        gate: &Arc<RunSendGate>,
        proof: DeliveredRecipientProof,
    ) -> Result<()> {
        let row = self.exact(key, stream, gate).ok_or(Error::Conflict)?;
        let a = row.run;
        let b = proof.run;
        if !matches!(&row.phase, Phase::Staged)
            || Instant::now() >= row.deadline
            || a.workspace_id != b.workspace_id
            || a.tab_id != b.tab_id
            || a.pane_id != b.pane_id
            || a.run_id != b.run_id
            || a.agent_id != b.agent_id
        {
            return Err(Error::Conflict);
        }
        let gate = row.gate.clone();
        let _open = gate.lock_open().ok_or(Error::Conflict)?;
        row.phase = Phase::Delivered(proof);
        Ok(())
    }
    /// The fresh pin must come from a dedicated observation of this same
    /// selection. Its image is compared to the notice's original image.
    pub fn commit(
        &mut self,
        key: RecipientKey,
        stream: Uuid,
        gate: &Arc<RunSendGate>,
        fresh: &crate::runtime::panes::PinnedActor,
        kind: sodashitsu_agent_observation::Kind,
        active_deadline: Instant,
        relay: oneshot::Sender<RemoteDecision>,
    ) -> Result<()> {
        let now = Instant::now();
        if active_deadline <= now || active_deadline > now + std::time::Duration::from_secs(60) {
            return Err(Error::Conflict);
        }
        let row = self.exact(key, stream, gate).ok_or(Error::Conflict)?;
        if now >= row.deadline {
            return Err(Error::Conflict);
        }
        let phase = std::mem::replace(&mut row.phase, Phase::Admitted);
        let Phase::Delivered(proof) = phase else {
            row.phase = phase;
            return Err(Error::Conflict);
        };
        let valid = proof
            .binding
            .publish_run(&proof.grant, Some(&proof.actor), || {
                let _gate = gate
                    .lock_open()
                    .ok_or(crate::runtime::agents::Failure::Changed)?;
                let lane = proof
                    .lane
                    .lock()
                    .map_err(|_| crate::runtime::agents::Failure::Changed)?;
                if !*lane
                    || Instant::now() >= row.deadline
                    || Instant::now() >= fresh.expires
                    || !fresh.current()
                    || !fresh.image.same_image(&proof.image)
                    || kind != proof.kind
                {
                    return Ok(false);
                }
                let observed =
                    proof
                        .selection
                        .lock_observed(proof.run.agent_id, None, Instant::now());
                Ok(observed.is_some())
            })
            .unwrap_or(false);
        if !valid {
            row.phase = Phase::Delivered(proof);
            return Err(Error::Conflict);
        }
        row.deadline = active_deadline;
        row.phase = Phase::Active { proof, relay };
        Ok(())
    }
    /// Capture the exact row identity before any asynchronous recipient
    /// observation. Staged or already admitted rows are never CLI targets.
    pub fn prepare(
        &self,
        key: RecipientKey,
    ) -> Option<(Uuid, Arc<RunSendGate>, DeliveredRecipientProof, Instant)> {
        let row = self.0.get(&key)?;
        if Instant::now() >= row.deadline || row.gate.lock_open().is_none() {
            return None;
        }
        let Phase::Active { proof, .. } = &row.phase else {
            return None;
        };
        Some((row.stream, row.gate.clone(), proof.clone(), row.deadline))
    }
    /// The caller observes the exact selection and confirms its process image
    /// before this synchronous admission, then supplies the same stream/gate.
    pub fn admit(
        &mut self,
        key: RecipientKey,
        stream: Uuid,
        gate: &Arc<RunSendGate>,
        fresh: &crate::runtime::panes::PinnedActor,
        kind: sodashitsu_agent_observation::Kind,
        input_gate: &sodashitsu_pty::InputGate,
    ) -> Result<oneshot::Sender<RemoteDecision>> {
        let row = self.exact(key, stream, gate).ok_or(Error::Conflict)?;
        let phase = std::mem::replace(&mut row.phase, Phase::Admitted);
        let Phase::Active { proof, relay } = phase else {
            row.phase = phase;
            return Err(Error::Conflict);
        };
        let valid = input_gate.is_current()
            && proof
                .binding
                .publish_run(&proof.grant, Some(&proof.actor), || {
                    let _gate = gate
                        .lock_open()
                        .ok_or(crate::runtime::agents::Failure::Changed)?;
                    let lane = proof
                        .lane
                        .lock()
                        .map_err(|_| crate::runtime::agents::Failure::Changed)?;
                    if !*lane
                        || Instant::now() >= row.deadline
                        || Instant::now() >= fresh.expires
                        || !input_gate.is_current()
                        || !fresh.current()
                        || !fresh.image.same_image(&proof.image)
                        || kind != proof.kind
                    {
                        return Ok(false);
                    }
                    let observed =
                        proof
                            .selection
                            .lock_observed(proof.run.agent_id, None, Instant::now());
                    Ok(observed.is_some())
                })
                .unwrap_or(false);
        if !valid {
            row.phase = Phase::Active { proof, relay };
            return Err(Error::Conflict);
        }
        Ok(relay)
    }
    pub fn retire(&mut self, key: RecipientKey, stream: Uuid, gate: &Arc<RunSendGate>) -> bool {
        if self.exact(key, stream, gate).is_none() {
            return false;
        }
        if let Some(row) = self.0.remove(&key) {
            row.gate.close();
            true
        } else {
            false
        }
    }
}

impl super::super::Hub {
    #[cfg(test)]
    pub(in crate::runtime) async fn remote_approval_contains_for_test(
        &self,
        key: RecipientKey,
    ) -> Result<bool> {
        let (reply, wait) = oneshot::channel();
        self.send
            .try_send(super::Job::RemoteApprovalContainsForTest(key, reply))
            .map_err(super::super::queue_error)?;
        wait.await.map_err(|_| Error::Closed)
    }

    pub(in crate::runtime) async fn stage_remote_approval(
        &self,
        key: RecipientKey,
        row: Recipient,
    ) -> Result<()> {
        let (reply, wait) = oneshot::channel();
        self.send
            .try_send(super::Job::StageRemoteApproval { key, row, reply })
            .map_err(super::super::queue_error)?;
        wait.await.map_err(|_| Error::Closed)?
    }
    pub(in crate::runtime) async fn delivered_remote_approval(
        &self,
        key: RecipientKey,
        stream: Uuid,
        gate: Arc<RunSendGate>,
        proof: DeliveredRecipientProof,
    ) -> Result<()> {
        let (reply, wait) = oneshot::channel();
        self.send
            .try_send(super::Job::DeliveredRemoteApproval {
                key,
                stream,
                gate,
                proof,
                reply,
            })
            .map_err(super::super::queue_error)?;
        wait.await.map_err(|_| Error::Closed)?
    }
    pub(in crate::runtime) async fn commit_remote_approval(
        &self,
        key: RecipientKey,
        stream: Uuid,
        gate: Arc<RunSendGate>,
        fresh: crate::runtime::panes::PinnedActor,
        kind: sodashitsu_agent_observation::Kind,
        deadline: Instant,
        relay: oneshot::Sender<RemoteDecision>,
    ) -> Result<()> {
        let (reply, wait) = oneshot::channel();
        self.send
            .try_send(super::Job::CommitRemoteApproval {
                key,
                stream,
                gate,
                fresh,
                kind,
                deadline,
                relay,
                reply,
            })
            .map_err(super::super::queue_error)?;
        wait.await.map_err(|_| Error::Closed)?
    }
    /// Missing ACK is acceptable only once the stopped Hub closed its queue;
    /// shutdown clears/invalidates its map before closing that queue.
    pub(in crate::runtime) async fn retire_remote_approval(
        &self,
        key: RecipientKey,
        stream: Uuid,
        gate: Arc<RunSendGate>,
    ) -> Result<()> {
        let (reply, wait) = oneshot::channel();
        match self.send.try_send(super::Job::RetireRemoteApproval {
            key,
            stream,
            gate,
            reply,
        }) {
            Ok(()) => match wait.await {
                Ok(_) => Ok(()),
                Err(_)
                    if self.clients.status() != crate::runtime::lifecycle::Status::Running
                        && self.send.is_closed() =>
                {
                    Ok(())
                }
                Err(_) => Err(Error::Closed),
            },
            Err(error)
                if self.clients.status() != crate::runtime::lifecycle::Status::Running
                    && self.send.is_closed() =>
            {
                drop(error);
                Ok(())
            }
            Err(error) => Err(super::super::queue_error(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    fn run() -> Run {
        Run {
            workspace_id: Uuid::new_v4(),
            tab_id: Uuid::new_v4(),
            pane_id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            agent_id: Uuid::new_v4(),
        }
    }
    fn row(run: Run, stream: Uuid, gate: Arc<RunSendGate>) -> Recipient {
        Recipient {
            run,
            stream,
            gate,
            deadline: Instant::now() + Duration::from_secs(5),
            phase: Phase::Staged,
        }
    }
    #[test]
    fn stage_rejects_collisions_closed_gate_and_wrong_owner_cleanup() {
        let mut rows = Recipients::default();
        let target = run();
        let key = RecipientKey {
            pane: target.pane_id,
            run: target.run_id,
            offer: Uuid::new_v4(),
        };
        let first_stream = Uuid::new_v4();
        let gate = Arc::new(RunSendGate::default());
        assert!(
            rows.stage(key, row(target, first_stream, gate.clone()), true)
                .is_err()
        );
        assert!(!rows.contains(key));
        assert!(
            rows.stage(key, row(target, first_stream, gate.clone()), false)
                .is_ok()
        );
        assert!(
            rows.stage(
                key,
                row(target, Uuid::new_v4(), Arc::new(RunSendGate::default())),
                false
            )
            .is_err()
        );
        assert!(!rows.retire(key, Uuid::new_v4(), &gate));
        assert!(!rows.retire(key, first_stream, &Arc::new(RunSendGate::default())));
        assert!(rows.contains(key));
        assert!(rows.retire(key, first_stream, &gate));
        assert!(gate.lock_open().is_none());
        assert!(
            rows.stage(key, row(target, first_stream, gate), false)
                .is_err()
        );
    }
    #[test]
    fn stopping_revokes_existing_rows_and_closed_owners_cannot_restage() {
        let mut rows = Recipients::default();
        let target = run();
        let key = RecipientKey {
            pane: target.pane_id,
            run: target.run_id,
            offer: Uuid::new_v4(),
        };
        let stream = Uuid::new_v4();
        let gate = Arc::new(RunSendGate::default());
        assert!(
            rows.stage(key, row(target, stream, gate.clone()), false)
                .is_ok()
        );
        rows.shutdown();
        assert!(!rows.contains(key));
        assert!(gate.lock_open().is_none());
        assert!(rows.stage(key, row(target, stream, gate), false).is_err());
    }
}
