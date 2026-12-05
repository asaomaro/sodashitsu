//! Bounded, connection-owned direct child-control leases and receipts.
//! Admission is called only under the current report/connection/proof fence.
use super::codex_selected::Proof;
use crate::runtime::{agent_summary::catalog::codex::DirectState, panes::BindingScope};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::watch;
use uuid::Uuid;
const LEASES: usize = 64;
const RECEIPTS: usize = 128;
const TTL: Duration = Duration::from_secs(10);
const RETAIN: Duration = Duration::from_secs(30 * 60);
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in crate::runtime) struct Key {
    pub report: Uuid,
    pub child: Uuid,
    pub birth: u64,
}
#[derive(Clone)]
pub(in crate::runtime) struct Authority {
    pub key: Key,
    pub scope: BindingScope,
    pub proof: Proof,
    pub state: DirectState,
}
struct Lease {
    owner: Uuid,
    authority: Authority,
    until: Instant,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::runtime) enum Outcome {
    Accepted(String),
    Rejected(&'static str),
    Unknown,
}
struct Receipt {
    owner: Uuid,
    fingerprint: [u8; 32],
    at: Instant,
    tx: watch::Sender<Option<Outcome>>,
    authority: Authority,
}
#[derive(Default)]
struct State {
    leases: HashMap<Uuid, Lease>,
    receipts: HashMap<Uuid, Receipt>,
    running: HashSet<Key>,
    uncertain: HashMap<Key, BindingScope>,
}
#[derive(Default)]
pub(in crate::runtime) struct Ledger {
    state: Mutex<State>,
}
pub(in crate::runtime) enum Admission {
    Replay(watch::Receiver<Option<Outcome>>, Authority),
    Accepted(Owned),
    Rejected(&'static str),
}
pub(in crate::runtime) struct Owned {
    ledger: Arc<Ledger>,
    key: Key,
    id: Uuid,
    finished: bool,
    pub authority: Authority,
    pub until: Instant,
}
pub(in crate::runtime) struct Preview {
    ledger: Arc<Ledger>,
    key: Key,
    finished: bool,
}
impl Ledger {
    fn prune(state: &mut State, now: Instant) {
        state.leases.retain(|_, lease| lease.until > now);
        state.receipts.retain(|_, receipt| {
            receipt.tx.borrow().is_none() || now.saturating_duration_since(receipt.at) <= RETAIN
        });
    }
    pub(in crate::runtime) fn begin_preview(self: &Arc<Self>, key: Key) -> Option<Preview> {
        let mut state = self.state.lock().ok()?;
        Self::prune(&mut state, Instant::now());
        if state.running.len() >= 2
            || state.running.len() + state.uncertain.len() >= RECEIPTS
            || state.running.contains(&key)
            || state.uncertain.contains_key(&key)
        {
            return None;
        }
        state.running.insert(key.clone());
        Some(Preview {
            ledger: self.clone(),
            key,
            finished: false,
        })
    }
    /// Fingerprints contain the text but only their one-way digest is stored.
    pub(in crate::runtime) fn fingerprint(
        target: &sodashitsu_protocol::child_control::Send,
    ) -> [u8; 32] {
        let mut hash = Sha256::new();
        for value in [
            target.target.workspace_id.as_bytes(),
            target.target.pane_id.as_bytes(),
            target.target.run_id.as_bytes(),
            target.target.report_revision.as_bytes(),
            target.lease_id.as_bytes(),
            target.request_id.as_bytes(),
        ] {
            hash.update(value);
        }
        hash.update((target.target.agent_id.as_str().len() as u64).to_be_bytes());
        hash.update(target.target.agent_id.as_str().as_bytes());
        hash.update((target.text.len() as u64).to_be_bytes());
        hash.update(target.text.as_bytes());
        hash.finalize().into()
    }
    /// A replay is checked before looking up the already-consumed lease.
    pub(in crate::runtime) fn replay(
        &self,
        owner: Uuid,
        id: Uuid,
        fingerprint: [u8; 32],
    ) -> Option<Admission> {
        let state = self.state.lock().ok()?;
        let receipt = state.receipts.get(&id)?;
        Some(
            if receipt.owner == owner && receipt.fingerprint == fingerprint {
                Admission::Replay(receipt.tx.subscribe(), receipt.authority.clone())
            } else {
                Admission::Rejected("request_conflict")
            },
        )
    }
    pub(in crate::runtime) fn lease(&self, owner: Uuid, id: Uuid) -> Option<(Authority, Instant)> {
        let state = self.state.lock().ok()?;
        let lease = state.leases.get(&id)?;
        (lease.owner == owner && lease.until > Instant::now())
            .then(|| (lease.authority.clone(), lease.until))
    }
    /// Caller checks normal connection and proof inside the enclosing fence.
    pub(in crate::runtime) fn admit(
        self: &Arc<Self>,
        owner: Uuid,
        id: Uuid,
        lease_id: Uuid,
        key: &Key,
        fingerprint: [u8; 32],
    ) -> Admission {
        let now = Instant::now();
        let Ok(mut state) = self.state.lock() else {
            return Admission::Rejected("scope_expired");
        };
        Self::prune(&mut state, now);
        if let Some(receipt) = state.receipts.get(&id) {
            return if receipt.owner == owner && receipt.fingerprint == fingerprint {
                Admission::Replay(receipt.tx.subscribe(), receipt.authority.clone())
            } else {
                Admission::Rejected("request_conflict")
            };
        }
        let Some(lease) = state.leases.get(&lease_id) else {
            return Admission::Rejected("scope_expired");
        };
        if lease.owner != owner || &lease.authority.key != key || lease.until <= now {
            return Admission::Rejected("scope_expired");
        }
        if state.running.len() >= 2
            || state.receipts.len() >= RECEIPTS
            || state.running.len() + state.uncertain.len() >= RECEIPTS
            || state.running.contains(key)
            || state.uncertain.contains_key(key)
        {
            return Admission::Rejected("target_busy");
        }
        let Some(lease) = state.leases.remove(&lease_id) else {
            return Admission::Rejected("scope_expired");
        };
        state.running.insert(key.clone());
        let (tx, _) = watch::channel(None);
        state.receipts.insert(
            id,
            Receipt {
                owner,
                fingerprint,
                at: now,
                tx,
                authority: lease.authority.clone(),
            },
        );
        Admission::Accepted(Owned {
            ledger: self.clone(),
            key: key.clone(),
            id,
            finished: false,
            authority: lease.authority,
            until: lease.until,
        })
    }
    #[cfg(test)]
    pub(in crate::runtime) fn uncertain_for_test(&self, report: Uuid, child: Uuid) -> bool {
        self.state
            .lock()
            .unwrap()
            .uncertain
            .keys()
            .any(|key| key.report == report && key.child == child)
    }
    #[cfg(test)]
    pub(in crate::runtime) fn receipt_for_test(&self, id: Uuid) -> Option<Outcome> {
        let state = self.state.lock().ok()?;
        let value = state.receipts.get(&id)?.tx.borrow().clone();
        value
    }
    pub(in crate::runtime) fn receiver(
        &self,
        id: Uuid,
    ) -> Option<watch::Receiver<Option<Outcome>>> {
        Some(self.state.lock().ok()?.receipts.get(&id)?.tx.subscribe())
    }
    /// Run without authority locks. A report that no longer exists cannot
    /// authorize this retired key; pending scan alone does not clear it.
    pub(in crate::runtime) fn retire_revoked(&self) {
        let entries = self
            .state
            .lock()
            .ok()
            .map(|state| {
                state
                    .uncertain
                    .iter()
                    .map(|(k, s)| (k.clone(), s.clone()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let retired: Vec<_> = entries
            .into_iter()
            .filter_map(|(key, scope)| scope.check_report().is_err().then_some(key))
            .collect();
        if let Ok(mut state) = self.state.lock() {
            for key in retired {
                state.uncertain.remove(&key);
            }
        }
    }
    pub(in crate::runtime) fn observe(
        &self,
        report: Uuid,
        observation: &super::codex_children::Observation,
    ) {
        if observation.status != "ok" || observation.count != Some(observation.agents.len()) {
            return;
        }
        if let Ok(mut state) = self.state.lock() {
            state.uncertain.retain(|key, _| {
                key.report != report
                    || observation.agents.iter().any(|agent| {
                        agent.agent_id == key.child.to_string()
                            && agent.started_at_ms == Some(key.birth)
                    })
            });
        }
    }
}
impl Owned {
    pub(in crate::runtime) fn finish(mut self, outcome: Outcome) {
        self.settle(outcome);
        self.finished = true;
    }
    fn settle(&mut self, outcome: Outcome) {
        if let Ok(mut state) = self.ledger.state.lock() {
            state.running.remove(&self.key);
            if outcome == Outcome::Unknown {
                state
                    .uncertain
                    .insert(self.key.clone(), self.authority.scope.clone());
            }
            if let Some(receipt) = state.receipts.get(&self.id) {
                receipt.tx.send_replace(Some(outcome));
            }
        }
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.finished {
            self.settle(Outcome::Unknown);
        }
    }
}

impl Preview {
    /// Complete probe and issue under the same report/connection/proof fence.
    pub(in crate::runtime) fn issue(
        mut self,
        owner: Uuid,
        authority: Authority,
        until: Instant,
    ) -> Option<(Uuid, Instant)> {
        let now = Instant::now();
        let mut state = self.ledger.state.lock().ok()?;
        state.running.remove(&self.key);
        self.finished = true;
        Ledger::prune(&mut state, now);
        if authority.key != self.key
            || until <= now
            || until > now + TTL
            || state.leases.len() >= LEASES
            || state.uncertain.contains_key(&self.key)
        {
            return None;
        }
        let id = Uuid::new_v4();
        state.leases.insert(
            id,
            Lease {
                owner,
                authority,
                until,
            },
        );
        Some((id, until))
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        if !self.finished {
            if let Ok(mut state) = self.ledger.state.lock() {
                state.running.remove(&self.key);
            }
        }
    }
}

use super::{Broker, Failure, Result, codex_selected};
use crate::runtime::{
    agent_summary::catalog::codex::{DirectChannel, DirectResult},
    lifecycle::ConnectionGrant,
};
use sodashitsu_protocol::subagent_report::Id;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::OwnedSemaphorePermit;

pub(in crate::runtime) struct Capability {
    pub lease_id: Uuid,
    pub expires: Instant,
    pub scope: BindingScope,
    pub proof: Proof,
}
pub(in crate::runtime) struct ReceiptHandle {
    pub receiver: watch::Receiver<Option<Outcome>>,
    pub scope: BindingScope,
    pub proof: Proof,
}
impl Broker {
    /// Read-only capability probe. Parent proof is first sealed/adopted by the
    /// ordinary owner, then the child and daemon are independently verified.
    pub(in crate::runtime) async fn child_control_preview(
        self: &Arc<Self>,
        scope: BindingScope,
        connection: ConnectionGrant,
        id: Id,
        deadline: Instant,
    ) -> Result<Option<Capability>> {
        self.codex_control.retire_revoked();
        let expires = Instant::now() + TTL;
        let (selected, scope) = self
            .codex_selected(
                scope,
                id.clone(),
                None,
                None,
                false,
                codex_selected::Read::Open,
                deadline,
            )
            .await?;
        let birth = match selected.selection.relation {
            codex_selected::Relation::Active {
                birth: Some(birth),
                stopped: false,
            } => birth,
            _ => return Ok(None),
        };
        let child =
            sodashitsu_protocol::pane_invocation::parse_id(id.as_str()).ok_or(Failure::Invalid)?;
        let key = Key {
            report: scope.report_revision(),
            child,
            birth,
        };
        let Some(preview) = self.codex_control.begin_preview(key.clone()) else {
            return Ok(None);
        };
        let origin = scope.reported_origin().ok_or(Failure::NotFound)?;
        let metadata = selected.proof.metadata;
        let (state, scope) = self
            .read_record(scope, deadline, move |sources, context, engine, session| {
                if engine
                    != sodashitsu_protocol::agent_report::ReportedEngine::Core(
                        sodashitsu_protocol::agent_report::Engine::Codex,
                    )
                {
                    return Ok(None);
                }
                let Some(directory) = origin.directory(deadline) else {
                    return Ok(None);
                };
                let Some(target) = sources.codex_child_control(context, session, &id)? else {
                    return Ok(None);
                };
                let Some(home) = sources.codex_home() else {
                    return Ok(None);
                };
                let Some(mut channel) = DirectChannel::open(context, home) else {
                    return Ok(None);
                };
                let Some(state) = channel.probe(session.as_str(), id.as_str(), target.file_path())
                else {
                    return Ok(None);
                };
                if !directory.matches_path()
                    || !sources.verify_codex_parent(context, session, directory.path(), metadata)?
                    || !sources.verify_codex_child_control(context, session, &id, &target)?
                {
                    return Ok(None);
                }
                Ok(Some(state))
            })
            .await?;
        let Some(state) = state else {
            return Ok(None);
        };
        let proof = selected.proof;
        let authority = Authority {
            key,
            scope: scope.clone(),
            proof: proof.clone(),
            state,
        };
        let issued = scope.publish_report(&connection, None, || {
            proof.publish(|| {
                if scope.matches_reported_foreground() {
                    preview.issue(connection.id(), authority, expires)
                } else {
                    None
                }
            })
        })?;
        Ok(issued.map(|(lease_id, expires)| Capability {
            lease_id,
            expires,
            scope,
            proof,
        }))
    }

    /// The caller reserves the existing prompt slot before admission. Once
    /// admitted, a detached owner holds it until the physical worker settles.
    pub(in crate::runtime) fn child_control_send(
        self: &Arc<Self>,
        scope: BindingScope,
        connection: ConnectionGrant,
        input: sodashitsu_protocol::child_control::Send,
        slot: OwnedSemaphorePermit,
    ) -> std::result::Result<ReceiptHandle, &'static str> {
        self.codex_control.retire_revoked();
        let location = scope.observation_request();
        if location.workspace_id() != input.target.workspace_id
            || location.pane_id() != input.target.pane_id
            || location.run_id() != input.target.run_id
            || scope.report_revision() != input.target.report_revision
        {
            return Err("scope_expired");
        }
        let fingerprint = Ledger::fingerprint(&input);
        let replay = scope
            .publish_report(&connection, None, || {
                Ok(self
                    .codex_control
                    .replay(connection.id(), input.request_id, fingerprint))
            })
            .map_err(|_| "scope_expired")?;
        if let Some(replay) = replay {
            return match replay {
                Admission::Replay(receiver, authority) => Ok(ReceiptHandle {
                    receiver,
                    scope: authority.scope,
                    proof: authority.proof,
                }),
                Admission::Rejected(reason) => Err(reason),
                Admission::Accepted(_) => Err("scope_expired"),
            };
        }
        let (authority, until) = match self.codex_control.lease(connection.id(), input.lease_id) {
            Some(lease) => lease,
            None => {
                return match self.codex_control.replay(
                    connection.id(),
                    input.request_id,
                    fingerprint,
                ) {
                    Some(Admission::Replay(receiver, authority)) => Ok(ReceiptHandle {
                        receiver,
                        scope: authority.scope,
                        proof: authority.proof,
                    }),
                    Some(Admission::Rejected(reason)) => Err(reason),
                    _ => Err("scope_expired"),
                };
            }
        };
        let target = scope.observation_request();
        if target.workspace_id() != input.target.workspace_id
            || target.pane_id() != input.target.pane_id
            || target.run_id() != input.target.run_id
            || scope.report_revision() != input.target.report_revision
            || authority.key.report != input.target.report_revision
            || authority.key.child.to_string() != input.target.agent_id.as_str()
        {
            return Err("scope_expired");
        }
        let proof = authority.proof.clone();
        // Replays never need this owner. A new mutation must acquire the
        // exact same gate as parent scans before consuming its one-use lease.
        let parent = match proof.hold_parent() {
            Ok(parent) => parent,
            Err(Failure::Busy) => {
                // Another call with this request may have admitted between
                // the first replay check and the gate attempt.
                return match self.codex_control.replay(
                    connection.id(),
                    input.request_id,
                    fingerprint,
                ) {
                    Some(Admission::Replay(receiver, authority)) => Ok(ReceiptHandle {
                        receiver,
                        scope: authority.scope,
                        proof: authority.proof,
                    }),
                    Some(Admission::Rejected(reason)) => Err(reason),
                    _ => Err("target_busy"),
                };
            }
            Err(_) => return Err("scope_expired"),
        };
        let admission = authority
            .scope
            .publish_report(&connection, None, || {
                proof.publish(|| {
                    if authority.scope.matches_reported_foreground() {
                        self.codex_control.admit(
                            connection.id(),
                            input.request_id,
                            input.lease_id,
                            &authority.key,
                            fingerprint,
                        )
                    } else {
                        Admission::Rejected("scope_expired")
                    }
                })
            })
            .map_err(|_| "scope_expired")?;
        let owner = match admission {
            Admission::Accepted(owner) => owner,
            Admission::Replay(receiver, authority) => {
                return Ok(ReceiptHandle {
                    receiver,
                    scope: authority.scope,
                    proof: authority.proof,
                });
            }
            Admission::Rejected(reason) => return Err(reason),
        };
        let receiver = self
            .codex_control
            .receiver(input.request_id)
            .ok_or("scope_expired")?;
        let result_scope = owner.authority.scope.clone();
        let result_proof = owner.authority.proof.clone();
        let broker = self.clone();
        tokio::spawn(async move {
            // Keep the gate through the physical worker's settlement and
            // receipt adoption; old observations cannot retire uncertainty.
            let _parent = parent;
            let _slot = slot;
            let attempt = Arc::new(AtomicBool::new(false));
            let marker = attempt.clone();
            let job_scope = owner.authority.scope.clone();
            let proof = owner.authority.proof.clone();
            let state = owner.authority.state.clone();
            let metadata = proof.metadata;
            let origin = job_scope.reported_origin();
            let deadline = until.min(super::deadline());
            let selected_id = input.target.agent_id;
            let (receive, worker) = match broker.start_record_read(
                job_scope.clone(),
                deadline,
                move |sources, context, engine, session| {
                    if engine
                        != sodashitsu_protocol::agent_report::ReportedEngine::Core(
                            sodashitsu_protocol::agent_report::Engine::Codex,
                        )
                    {
                        return Ok(DirectResult::Rejected);
                    }
                    let Some(origin) = origin else {
                        return Ok(DirectResult::Rejected);
                    };
                    let Some(directory) = origin.directory(deadline) else {
                        return Ok(DirectResult::Rejected);
                    };
                    let Some(target) =
                        sources.codex_child_control(context, session, &selected_id)?
                    else {
                        return Ok(DirectResult::Rejected);
                    };
                    let Some(home) = sources.codex_home() else {
                        return Ok(DirectResult::Rejected);
                    };
                    let Some(mut channel) = DirectChannel::open(context, home) else {
                        return Ok(DirectResult::Rejected);
                    };
                    let Some(current) =
                        channel.probe(session.as_str(), selected_id.as_str(), target.file_path())
                    else {
                        return Ok(DirectResult::Rejected);
                    };
                    if current != state
                        || !directory.matches_path()
                        || !sources.verify_codex_parent(
                            context,
                            session,
                            directory.path(),
                            metadata,
                        )?
                        || !sources.verify_codex_child_control(
                            context,
                            session,
                            &selected_id,
                            &target,
                        )?
                    {
                        return Ok(DirectResult::Rejected);
                    }
                    let result = channel.send_once(
                        &state,
                        selected_id.as_str(),
                        &input.text,
                        input.request_id,
                        &job_scope,
                        &connection,
                        &proof,
                        until,
                        &marker,
                    );
                    if matches!(result, DirectResult::Accepted(_))
                        && (!directory.matches_path()
                            || !sources.verify_codex_parent(
                                context,
                                session,
                                directory.path(),
                                metadata,
                            )?
                            || !sources.verify_codex_child_control(
                                context,
                                session,
                                &selected_id,
                                &target,
                            )?)
                    {
                        return Ok(DirectResult::Unknown);
                    }
                    Ok(result)
                },
            ) {
                Ok(pair) => pair,
                Err(_) => {
                    owner.finish(Outcome::Rejected("transport_unavailable"));
                    return;
                }
            };
            let result = receive.await;
            let settled = worker.await;
            let outcome = match (result, settled) {
                (Ok(Ok((DirectResult::Accepted(turn), _))), Ok(())) => Outcome::Accepted(turn),
                (Ok(Ok((DirectResult::Rejected, _))), Ok(())) => {
                    Outcome::Rejected("transport_unavailable")
                }
                _ if attempt.load(Ordering::Acquire) => Outcome::Unknown,
                _ => Outcome::Rejected("transport_unavailable"),
            };
            owner.finish(outcome);
        });
        Ok(ReceiptHandle {
            receiver,
            scope: result_scope,
            proof: result_proof,
        })
    }
}
