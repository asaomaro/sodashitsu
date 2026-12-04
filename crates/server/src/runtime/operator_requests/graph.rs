//! Session-scoped graph pane admissions. Accepted entries are never expired
//! while their owner is still settling a save, spawn, or child cleanup.
use super::{Failure, Result};
use crate::auth::Verifier;
use sodashitsu_protocol::{
    agent_start::Target as StartTarget,
    graph_pane::{AddRequest, Location, NameReason, NameResult, Phase, Reason, Receipt},
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
use tokio::sync::OwnedSemaphorePermit;
use uuid::Uuid;

const PENDING_TTL: Duration = Duration::from_secs(5 * 60);
const COMPLETE_TTL: Duration = Duration::from_secs(10 * 60);
const PENDING_LIMIT: usize = 64;
const COMPLETE_LIMIT: usize = 256;

#[derive(Clone)]
pub(in crate::runtime) struct Target {
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub anchor_pane_id: Uuid,
    pub target_stamp: String,
    pub cwd: String,
    pub shell: String,
    pub anchor_run: Option<Uuid>,
    pub engines: Vec<sodashitsu_protocol::agent_kind::AgentKind>,
    pub post_digest: Option<[u8; 32]>,
}

impl Target {
    /// The current run is supplied by the Hub after refreshing the anchor slot.
    pub(in crate::runtime) fn capture(
        document: &sodashitsu_domain::SessionDocument,
        workspace_id: Uuid,
        tab_id: Uuid,
        anchor_run: Option<Uuid>,
    ) -> Result<Self> {
        use sha2::{Digest, Sha256};
        let workspace = document
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == workspace_id)
            .ok_or(Failure::NotFound)?;
        let tab = workspace
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .ok_or(Failure::NotFound)?;
        let anchor_pane_id = tab.focused_pane_id;
        let pane = tab
            .panes
            .iter()
            .find(|p| p.id == anchor_pane_id)
            .ok_or(Failure::Changed)?;
        let terminal = pane.content.terminal();
        let cwd = workspace
            .project_dir
            .as_deref()
            .or_else(|| terminal.map(|v| v.0))
            .unwrap_or(&workspace.cwd)
            .to_owned();
        let shell = terminal.map(|v| v.1).unwrap_or("/bin/sh").to_owned();
        let terminal_ids = tab
            .panes
            .iter()
            .filter_map(|p| p.content.terminal().map(|_| p.id));
        let digest = sodashitsu_domain::terminal_layout_digest(
            &tab.layout,
            tab.zoomed_pane_id,
            terminal_ids,
        )
        .map_err(|_| Failure::Internal)?;
        let input = serde_json::to_vec(&(
            workspace_id,
            tab_id,
            anchor_pane_id,
            anchor_run,
            &cwd,
            &shell,
            digest,
        ))
        .map_err(|_| Failure::Internal)?;
        let hash = Sha256::digest(input);
        let target_stamp = hash.iter().map(|b| format!("{b:02x}")).collect();
        Ok(Self {
            workspace_id,
            tab_id,
            anchor_pane_id,
            target_stamp,
            cwd,
            shell,
            anchor_run,
            engines: Vec::new(),
            post_digest: None,
        })
    }
}

struct Pending {
    owner: Verifier,
    target: Target,
    until: Instant,
}
struct Accepted {
    owner: Verifier,
    request: AddRequest,
    target: Target,
    receipt: Receipt,
    completed: Option<Instant>,
}

pub(super) enum Admission {
    Known(Receipt),
    Started(Receipt, OwnedSemaphorePermit),
}

pub(super) struct Ledger {
    boot: Uuid,
    pending: BTreeMap<Uuid, Pending>,
    accepted: BTreeMap<Uuid, Accepted>,
}
impl Default for Ledger {
    fn default() -> Self {
        Self {
            boot: Uuid::new_v4(),
            pending: BTreeMap::new(),
            accepted: BTreeMap::new(),
        }
    }
}
impl Ledger {
    fn expire(&mut self, now: Instant) {
        self.pending.retain(|_, entry| now < entry.until);
        self.accepted.retain(|_, entry| {
            entry
                .completed
                .is_none_or(|at| now.saturating_duration_since(at) < COMPLETE_TTL)
        });
    }
    pub(super) fn issue(
        &mut self,
        owner: Verifier,
        target: Target,
        now: Instant,
    ) -> Result<(Uuid, Uuid)> {
        self.expire(now);
        let previous = self
            .pending
            .iter()
            .find_map(|(id, pending)| (pending.owner == owner).then_some(*id));
        if previous.is_none() && self.pending.len() >= PENDING_LIMIT {
            return Err(Failure::Busy);
        }
        let id = loop {
            let candidate = Uuid::new_v4();
            if !self.pending.contains_key(&candidate) && !self.accepted.contains_key(&candidate) {
                break candidate;
            }
        };
        if let Some(previous) = previous {
            self.pending.remove(&previous);
        }
        self.pending.insert(
            id,
            Pending {
                owner,
                target,
                until: now + PENDING_TTL,
            },
        );
        Ok((self.boot, id))
    }
    fn inspect_add(
        &mut self,
        owner: Verifier,
        request: &AddRequest,
        now: Instant,
    ) -> Result<std::result::Result<Receipt, Target>> {
        self.expire(now);
        if request.boot_id != self.boot {
            return Err(Failure::NotFound);
        }
        if let Some(entry) = self.accepted.get(&request.operation_id) {
            return if entry.owner == owner && entry.request == *request {
                Ok(Ok(entry.receipt.clone()))
            } else {
                Err(Failure::Changed)
            };
        }
        let pending = self
            .pending
            .get(&request.operation_id)
            .filter(|p| p.owner == owner)
            .ok_or(Failure::NotFound)?;
        Ok(Err(pending.target.clone()))
    }
    pub(super) fn add(
        &mut self,
        owner: Verifier,
        request: AddRequest,
        now: Instant,
        reserve: impl FnOnce() -> Result<OwnedSemaphorePermit>,
    ) -> Result<Admission> {
        self.expire(now);
        if request.boot_id != self.boot {
            return Err(Failure::NotFound);
        }
        if let Some(entry) = self.accepted.get(&request.operation_id) {
            return if entry.owner == owner && entry.request == request {
                Ok(Admission::Known(entry.receipt.clone()))
            } else {
                Err(Failure::Changed)
            };
        }
        let pending = self
            .pending
            .get(&request.operation_id)
            .ok_or(Failure::NotFound)?;
        if pending.owner != owner {
            return Err(Failure::NotFound);
        }
        if pending.target.workspace_id != request.workspace_id
            || pending.target.tab_id != request.tab_id
            || pending.target.anchor_pane_id != request.anchor_pane_id
            || pending.target.target_stamp != request.target_stamp
        {
            return Err(Failure::Changed);
        }
        if self
            .accepted
            .values()
            .any(|entry| entry.owner == owner && entry.completed.is_none())
        {
            return Err(Failure::Busy);
        }
        if request
            .kind
            .agent()
            .is_some_and(|engine| !pending.target.engines.contains(&engine))
        {
            return Err(Failure::Changed);
        }
        let permit = reserve()?;
        let target = self
            .pending
            .remove(&request.operation_id)
            .expect("pending checked above")
            .target;
        let receipt = Receipt {
            boot_id: self.boot,
            operation_id: request.operation_id,
            attempt: 1,
            phase: Phase::Creating,
            location: None,
            reason: None,
            name_result: pending_name(&request),
        };
        self.accepted.insert(
            request.operation_id,
            Accepted {
                owner,
                request,
                target,
                receipt: receipt.clone(),
                completed: None,
            },
        );
        Ok(Admission::Started(receipt, permit))
    }
    pub(super) fn receipt(
        &mut self,
        owner: Verifier,
        boot: Uuid,
        id: Uuid,
        now: Instant,
    ) -> Result<Receipt> {
        self.expire(now);
        if boot != self.boot {
            return Err(Failure::NotFound);
        }
        self.accepted
            .get(&id)
            .filter(|e| e.owner == owner)
            .map(|e| e.receipt.clone())
            .ok_or(Failure::NotFound)
    }
    pub(super) fn continue_attempt(
        &mut self,
        owner: Verifier,
        boot: Uuid,
        id: Uuid,
        expected: u16,
        now: Instant,
        reserve: impl FnOnce() -> Result<OwnedSemaphorePermit>,
    ) -> Result<Admission> {
        self.expire(now);
        if boot != self.boot {
            return Err(Failure::NotFound);
        }
        let entry = self
            .accepted
            .get(&id)
            .filter(|e| e.owner == owner)
            .ok_or(Failure::NotFound)?;
        if expected < entry.receipt.attempt {
            return Ok(Admission::Known(entry.receipt.clone()));
        }
        if expected != entry.receipt.attempt || expected == u16::MAX {
            return Err(Failure::Changed);
        }
        if !entry.receipt.settled() {
            return Err(Failure::Changed);
        }
        let phase = match entry.receipt.phase {
            Phase::StartFailed => Phase::Starting,
            Phase::SupervisionFailed => Phase::Supervising,
            _ => return Err(Failure::Changed),
        };
        if self
            .accepted
            .values()
            .any(|entry| entry.owner == owner && entry.completed.is_none())
        {
            return Err(Failure::Busy);
        }
        let permit = reserve()?;
        let entry = self.accepted.get_mut(&id).expect("entry checked above");
        entry.receipt.attempt += 1;
        entry.receipt.phase = phase;
        entry.receipt.reason = None;
        if phase == Phase::Starting {
            entry.receipt.name_result = pending_name(&entry.request);
        }
        entry.completed = None;
        Ok(Admission::Started(entry.receipt.clone(), permit))
    }

    #[cfg(test)]
    pub(super) fn update(
        &mut self,
        id: Uuid,
        attempt: u16,
        phase: Phase,
        location: Option<sodashitsu_protocol::graph_pane::Location>,
        reason: Option<Reason>,
        now: Instant,
    ) -> Result<()> {
        self.publish(id, attempt, now, |receipt| {
            receipt.phase = phase;
            receipt.location = location;
            receipt.reason = reason;
        })
        .map(|_| ())
    }

    fn publish(
        &mut self,
        id: Uuid,
        attempt: u16,
        now: Instant,
        change: impl FnOnce(&mut Receipt),
    ) -> Result<bool> {
        let entry = self.accepted.get_mut(&id).ok_or(Failure::NotFound)?;
        if entry.receipt.attempt != attempt || entry.completed.is_some() {
            return Err(Failure::Changed);
        }
        let mut next = entry.receipt.clone();
        change(&mut next);
        if !next.matches_request(&entry.request)
            || (!matches!(
                entry.receipt.phase,
                Phase::Creating | Phase::Starting | Phase::Supervising
            ) && (entry.receipt.phase != next.phase || entry.receipt.reason != next.reason))
            || (matches!(
                entry.receipt.name_result,
                Some(NameResult::Bound { .. } | NameResult::Failed { .. })
            ) && entry.receipt.name_result != next.name_result)
            || entry.receipt.location.as_ref().is_some_and(|before| {
                next.location.as_ref().is_none_or(|after| {
                    before.workspace_id != after.workspace_id
                        || before.tab_id != after.tab_id
                        || before.pane_id != after.pane_id
                        || before.run_id.is_some() && before.run_id != after.run_id
                })
            })
        {
            return Err(Failure::Changed);
        }
        let settled = next.settled();
        entry.receipt = next;
        if settled {
            entry.completed = Some(now);
        }
        while self
            .accepted
            .values()
            .filter(|entry| entry.completed.is_some())
            .count()
            > COMPLETE_LIMIT
        {
            let oldest = self
                .accepted
                .iter()
                .filter_map(|(id, e)| e.completed.map(|at| (*id, at)))
                .min_by_key(|(_, at)| *at)
                .map(|(id, _)| id);
            if let Some(id) = oldest {
                self.accepted.remove(&id);
            } else {
                break;
            }
        }
        Ok(settled)
    }
    fn set_post_digest(&mut self, id: Uuid, digest: [u8; 32]) -> Result<()> {
        self.accepted
            .get_mut(&id)
            .ok_or(Failure::NotFound)?
            .target
            .post_digest = Some(digest);
        Ok(())
    }
    pub(super) fn request(&self, id: Uuid) -> Option<(AddRequest, Target)> {
        self.accepted
            .get(&id)
            .map(|entry| (entry.request.clone(), entry.target.clone()))
    }
}

fn pending_name(request: &AddRequest) -> Option<NameResult> {
    request.kind.agent().map(|_| NameResult::Pending {
        name: request.agent_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::graph_pane::Kind;
    use std::sync::Arc;
    use tokio::sync::Semaphore;

    fn target(n: u128) -> Target {
        Target {
            workspace_id: Uuid::from_u128(n),
            tab_id: Uuid::from_u128(n + 1),
            anchor_pane_id: Uuid::from_u128(n + 2),
            target_stamp: "a".repeat(64),
            cwd: "/tmp".into(),
            shell: "/bin/sh".into(),
            anchor_run: None,
            engines: Vec::new(),
            post_digest: None,
        }
    }
    fn request(boot: Uuid, id: Uuid, t: &Target) -> AddRequest {
        AddRequest {
            boot_id: boot,
            operation_id: id,
            workspace_id: t.workspace_id,
            tab_id: t.tab_id,
            anchor_pane_id: t.anchor_pane_id,
            target_stamp: t.target_stamp.clone(),
            name: "pane".into(),
            kind: Kind::Shell,
            agent_name: None,
            supervisor: None,
        }
    }
    fn permit(pool: &Arc<Semaphore>) -> Result<OwnedSemaphorePermit> {
        pool.clone().try_acquire_owned().map_err(|_| Failure::Busy)
    }
    #[test]
    fn only_issued_agent_candidates_can_be_added() {
        use sodashitsu_protocol::agent_kind::AgentKind;
        let mut ledger = Ledger::default();
        let now = Instant::now();
        let pool = Arc::new(Semaphore::new(2));
        let mut t = target(1);
        t.engines = vec![AgentKind::Cursor];
        let (boot, id) = ledger.issue([1; 32], t.clone(), now).unwrap();
        let mut r = request(boot, id, &t);
        r.kind = Kind::Agent(AgentKind::Kiro);
        assert!(matches!(
            ledger.add([1; 32], r.clone(), now, || permit(&pool)),
            Err(Failure::Changed)
        ));
        r.kind = Kind::Agent(AgentKind::Cursor);
        assert!(ledger.add([1; 32], r, now, || permit(&pool)).is_ok());
    }
    #[test]
    fn stamp_binds_run_cwd_shell_layout_and_tab() {
        use sodashitsu_domain::{SessionDocument, Snapshot, Workspace};
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let wid = workspace.id;
        let tid = workspace.tabs[0].id;
        let make = |workspace| {
            SessionDocument::new(Snapshot {
                saved_ms: 0,
                workspaces: vec![workspace],
                groups: vec![],
                focus: None,
            })
            .unwrap()
        };
        let document = make(workspace.clone());
        let initial = Target::capture(&document, wid, tid, None).unwrap();
        assert_eq!(initial.target_stamp.len(), 64);
        assert_ne!(
            initial.target_stamp,
            Target::capture(&document, wid, tid, Some(Uuid::from_u128(999)))
                .unwrap()
                .target_stamp
        );
        let mut modified = workspace.clone();
        modified.project_dir = Some("/different".into());
        assert_ne!(
            initial.target_stamp,
            Target::capture(&make(modified), wid, tid, None)
                .unwrap()
                .target_stamp
        );
        let mut modified = workspace;
        if let sodashitsu_domain::PaneContent::Terminal { shell, .. } =
            &mut modified.tabs[0].panes[0].content
        {
            *shell = "/bin/bash".into();
        }
        assert_ne!(
            initial.target_stamp,
            Target::capture(&make(modified), wid, tid, None)
                .unwrap()
                .target_stamp
        );
    }
    #[test]
    fn issued_ids_are_bound_expire_and_cannot_be_reconstructed() {
        let mut ledger = Ledger::default();
        let now = Instant::now();
        let pool = Arc::new(Semaphore::new(2));
        let t = target(1);
        let (boot, id) = ledger.issue([1; 32], t.clone(), now).unwrap();
        let r = request(boot, id, &t);
        assert!(matches!(
            ledger.add([2; 32], r.clone(), now, || permit(&pool)),
            Err(Failure::NotFound)
        ));
        assert!(matches!(
            ledger.add([1; 32], r.clone(), now + PENDING_TTL, || permit(&pool)),
            Err(Failure::NotFound)
        ));
        assert!(matches!(
            ledger.add([1; 32], r, now + PENDING_TTL, || permit(&pool)),
            Err(Failure::NotFound)
        ));
    }
    #[test]
    fn duplicate_add_is_read_only_and_active_is_not_expired() {
        let mut ledger = Ledger::default();
        let now = Instant::now();
        let pool = Arc::new(Semaphore::new(2));
        let t = target(1);
        let (boot, id) = ledger.issue([1; 32], t.clone(), now).unwrap();
        let r = request(boot, id, &t);
        let held = match ledger
            .add([1; 32], r.clone(), now, || permit(&pool))
            .unwrap()
        {
            Admission::Started(_, p) => p,
            _ => panic!(),
        };
        assert!(matches!(
            ledger.add([1; 32], r.clone(), now + COMPLETE_TTL * 2, || panic!(
                "duplicate must not reserve"
            )),
            Ok(Admission::Known(_))
        ));
        let mut changed = r;
        changed.name.push('x');
        assert!(matches!(
            ledger.add([1; 32], changed, now, || panic!("changed request")),
            Err(Failure::Changed)
        ));
        assert_eq!(pool.available_permits(), 1);
        drop(held);
    }
    #[test]
    fn pending_capacity_and_session_owner_are_bounded() {
        let mut ledger = Ledger::default();
        let now = Instant::now();
        for owner in 0..64u8 {
            ledger
                .issue([owner; 32], target(u128::from(owner) * 3 + 1), now)
                .unwrap();
        }
        assert!(matches!(
            ledger.issue([99; 32], target(1000), now),
            Err(Failure::Busy)
        ));
        assert!(
            ledger
                .issue([99; 32], target(1000), now + PENDING_TTL)
                .is_ok()
        );
        let (boot, old_id) = ledger
            .issue([99; 32], target(2000), now + PENDING_TTL)
            .unwrap();
        let (_, new_id) = ledger
            .issue([99; 32], target(3000), now + PENDING_TTL)
            .unwrap();
        let pool = Arc::new(Semaphore::new(2));
        assert_ne!(old_id, new_id);
        assert!(matches!(
            ledger.add(
                [99; 32],
                request(boot, old_id, &target(2000)),
                now + PENDING_TTL,
                || permit(&pool)
            ),
            Err(Failure::NotFound)
        ));
    }
    #[test]
    fn replacement_at_capacity_preserves_other_owners_and_accepted_operations() {
        let mut ledger = Ledger::default();
        let now = Instant::now();
        let pool = Arc::new(Semaphore::new(2));
        let accepted_target = target(1000);
        let (boot, accepted_id) = ledger.issue([1; 32], accepted_target.clone(), now).unwrap();
        let accepted_request = request(boot, accepted_id, &accepted_target);
        let held = match ledger
            .add([1; 32], accepted_request.clone(), now, || permit(&pool))
            .unwrap()
        {
            Admission::Started(_, held) => held,
            _ => panic!(),
        };
        let original = target(1);
        let (_, old_id) = ledger.issue([1; 32], original.clone(), now).unwrap();
        for owner in 2..=64u8 {
            ledger
                .issue([owner; 32], target(u128::from(owner) * 3), now)
                .unwrap();
        }
        let other = ledger
            .pending
            .iter()
            .find_map(|(id, entry)| (entry.owner == [2; 32]).then_some(*id))
            .unwrap();
        let replacement = target(2000);
        let (_, new_id) = ledger.issue([1; 32], replacement.clone(), now).unwrap();
        assert_eq!(ledger.pending.len(), PENDING_LIMIT);
        assert_ne!(new_id, old_id);
        assert!(ledger.pending.contains_key(&other));
        assert!(matches!(
            ledger.add([1; 32], request(boot, old_id, &original), now, || permit(
                &pool
            )),
            Err(Failure::NotFound)
        ));
        assert!(matches!(
            ledger.add([1; 32], accepted_request, now, || panic!(
                "accepted replay must not reserve"
            )),
            Ok(Admission::Known(_))
        ));
        assert!(matches!(
            ledger.add(
                [1; 32],
                request(boot, new_id, &replacement),
                now,
                || permit(&pool)
            ),
            Err(Failure::Busy)
        ));
        drop(held);
    }
    #[test]
    fn completed_eviction_never_reissues_the_old_operation() {
        let mut ledger = Ledger::default();
        let now = Instant::now();
        let pool = Arc::new(Semaphore::new(2));
        let mut first = None;
        for n in 1..=257u128 {
            let target = target(n * 3);
            let (boot, id) = ledger.issue([1; 32], target.clone(), now).unwrap();
            let request = request(boot, id, &target);
            if first.is_none() {
                first = Some(request.clone());
            }
            let permit = match ledger.add([1; 32], request, now, || permit(&pool)).unwrap() {
                Admission::Started(_, p) => p,
                _ => panic!(),
            };
            ledger
                .update(
                    id,
                    1,
                    Phase::Rejected,
                    None,
                    Some(Reason::Changed),
                    now + Duration::from_millis(n as u64),
                )
                .unwrap();
            drop(permit);
        }
        assert!(matches!(
            ledger.add(
                [1; 32],
                first.unwrap(),
                now + Duration::from_secs(1),
                || permit(&pool)
            ),
            Err(Failure::NotFound)
        ));
        assert_eq!(ledger.accepted.len(), COMPLETE_LIMIT);
    }
    #[test]
    fn unknown_and_in_progress_cannot_continue_or_release_admission() {
        let mut ledger = Ledger::default();
        let now = Instant::now();
        let pool = Arc::new(Semaphore::new(2));
        let t = target(1);
        let (boot, id) = ledger.issue([1; 32], t.clone(), now).unwrap();
        let held = match ledger
            .add([1; 32], request(boot, id, &t), now, || permit(&pool))
            .unwrap()
        {
            Admission::Started(_, p) => p,
            _ => panic!(),
        };
        let (b2, id2) = ledger.issue([1; 32], t.clone(), now).unwrap();
        assert!(matches!(
            ledger.add([1; 32], request(b2, id2, &t), now, || permit(&pool)),
            Err(Failure::Busy)
        ));
        let location = sodashitsu_protocol::graph_pane::Location {
            workspace_id: t.workspace_id,
            tab_id: t.tab_id,
            pane_id: Uuid::from_u128(50),
            run_id: Some(Uuid::from_u128(51)),
        };
        ledger
            .update(id, 1, Phase::Supervising, Some(location.clone()), None, now)
            .unwrap();
        assert!(matches!(
            ledger.continue_attempt([1; 32], boot, id, 1, now, || permit(&pool)),
            Err(Failure::Changed)
        ));
        assert_eq!(pool.available_permits(), 1);
        ledger
            .update(
                id,
                1,
                Phase::Unknown,
                Some(location),
                Some(Reason::OutcomeUnknown),
                now,
            )
            .unwrap();
        assert!(matches!(
            ledger.continue_attempt([1; 32], boot, id, 1, now, || permit(&pool)),
            Err(Failure::Changed)
        ));
        drop(held);
    }
    #[test]
    fn only_failed_latest_attempt_can_continue() {
        let mut ledger = Ledger::default();
        let now = Instant::now();
        let pool = Arc::new(Semaphore::new(2));
        let t = target(1);
        let (boot, id) = ledger.issue([1; 32], t.clone(), now).unwrap();
        let held = match ledger
            .add([1; 32], request(boot, id, &t), now, || permit(&pool))
            .unwrap()
        {
            Admission::Started(_, p) => p,
            _ => panic!(),
        };
        assert!(matches!(
            ledger.continue_attempt([1; 32], boot, id, 1, now, || permit(&pool)),
            Err(Failure::Changed)
        ));
        let location = sodashitsu_protocol::graph_pane::Location {
            workspace_id: t.workspace_id,
            tab_id: t.tab_id,
            pane_id: Uuid::from_u128(50),
            run_id: None,
        };
        ledger
            .update(
                id,
                1,
                Phase::StartFailed,
                Some(location),
                Some(Reason::Deadline),
                now,
            )
            .unwrap();
        drop(held);
        let held = match ledger
            .continue_attempt([1; 32], boot, id, 1, now, || permit(&pool))
            .unwrap()
        {
            Admission::Started(r, p) => {
                assert_eq!(r.attempt, 2);
                assert_eq!(r.phase, Phase::Starting);
                p
            }
            _ => panic!(),
        };
        assert!(matches!(
            ledger.continue_attempt([1; 32], boot, id, 1, now, || panic!("old attempt")),
            Ok(Admission::Known(_))
        ));
        assert!(matches!(
            ledger.continue_attempt([1; 32], boot, id, 3, now, || permit(&pool)),
            Err(Failure::Changed)
        ));
        drop(held);
    }

    #[test]
    fn graph_name_pending_holds_admission_until_name_and_supervision_settle() {
        use sodashitsu_protocol::{agent_kind::AgentKind, agent_names::AgentName};

        let mut ledger = Ledger::default();
        let now = Instant::now();
        let pool = Arc::new(Semaphore::new(2));
        let mut t = target(1);
        t.engines = vec![AgentKind::Qwen];
        let owner = [1; 32];
        let (boot, id) = ledger.issue(owner, t.clone(), now).unwrap();
        let mut add = request(boot, id, &t);
        add.kind = Kind::Agent(AgentKind::Qwen);
        let Admission::Started(_, held) = ledger.add(owner, add, now, || permit(&pool)).unwrap()
        else {
            panic!("expected an accepted graph addition");
        };
        let location = Location {
            workspace_id: t.workspace_id,
            tab_id: t.tab_id,
            pane_id: Uuid::from_u128(50),
            run_id: Some(Uuid::from_u128(51)),
        };
        ledger
            .update(id, 1, Phase::Supervising, Some(location.clone()), None, now)
            .unwrap();
        ledger
            .update(
                id,
                1,
                Phase::SupervisionFailed,
                Some(location.clone()),
                Some(Reason::SaveFailed),
                now,
            )
            .unwrap();
        assert!(!ledger.receipt(owner, boot, id, now).unwrap().settled());
        let (next_boot, next_id) = ledger.issue(owner, t.clone(), now).unwrap();
        assert!(matches!(
            ledger.add(owner, request(next_boot, next_id, &t), now, || permit(
                &pool
            )),
            Err(Failure::Busy)
        ));
        assert!(matches!(
            ledger.continue_attempt(owner, boot, id, 1, now, || permit(&pool)),
            Err(Failure::Changed)
        ));
        let bound = NameResult::Bound {
            name: AgentName::parse("qwen-1").unwrap(),
            agent_id: Uuid::from_u128(52),
        };
        assert!(
            ledger
                .publish(id, 1, now, |receipt| {
                    receipt.name_result = Some(bound.clone());
                })
                .unwrap()
        );
        drop(held);
        let Admission::Started(resumed, _held) = ledger
            .continue_attempt(owner, boot, id, 1, now, || permit(&pool))
            .unwrap()
        else {
            panic!("expected an accepted supervision continuation");
        };
        assert_eq!(resumed.attempt, 2);
        assert_eq!(resumed.phase, Phase::Supervising);
        assert_eq!(resumed.location, Some(location));
        assert_eq!(resumed.name_result, Some(bound));
    }

    async fn ready_name_job(
        fixture: &crate::runtime::http::AgentHttpFixture,
    ) -> (
        GraphJob,
        sodashitsu_tasks::operator::Location,
        crate::runtime::panes::NameBindingRun,
    ) {
        use sodashitsu_protocol::{agent_kind::AgentKind, agent_names::AgentName};
        use sodashitsu_tasks::operator::Location as OperatorLocation;

        let broker = fixture.server.shared.operator_requests.clone();
        let caller = super::super::tests::caller(fixture);
        let tab = broker.panes.current().unwrap().snapshot().workspaces[0].tabs[0].id;
        let mut target = broker
            .panes
            .graph_operator_target(caller.clone(), fixture.workspace, tab)
            .await
            .unwrap();
        target.engines.push(AgentKind::Claude);
        let now = Instant::now();
        let (request, slot) = {
            let mut ledger = broker.graph_records.lock().unwrap();
            let (boot, operation) = ledger.issue(caller.owner(), target.clone(), now).unwrap();
            let mut request = request(boot, operation, &target);
            request.kind = Kind::Agent(AgentKind::Claude);
            request.agent_name = AgentName::parse("owner-test");
            let Admission::Started(_, slot) = ledger
                .add(caller.owner(), request.clone(), now, || {
                    permit(&broker.launch_slots)
                })
                .unwrap()
            else {
                panic!("expected an accepted graph job");
            };
            (request, slot)
        };
        let location = OperatorLocation {
            workspace: super::super::tests::id(fixture.workspace),
            tab: super::super::tests::id(tab),
            pane: super::super::tests::id(fixture.pane),
            run: super::super::tests::id(fixture.run),
        };
        let run = broker.panes.operator_binding_run(location).await.unwrap();
        let job = GraphJob {
            broker,
            caller,
            request,
            target,
            attempt: 1,
            deadline: now + Duration::from_secs(10),
            finished: std::sync::atomic::AtomicBool::new(false),
            start_deadline: std::sync::Mutex::new(None),
            name_id: Uuid::new_v4(),
            slot: Arc::new(slot),
        };
        job.reserve_name(location).unwrap();
        job.finish(
            Phase::Ready,
            Some(Location {
                workspace_id: fixture.workspace,
                tab_id: tab,
                pane_id: fixture.pane,
                run_id: Some(fixture.run),
            }),
            None,
        );
        assert!(job.active());
        (job, location, run)
    }

    #[tokio::test]
    async fn graph_job_drop_publishes_already_bound_name_before_releasing_reservation() {
        let fixture = crate::runtime::http::AgentHttpFixture::new().await;
        let (job, location, run) = ready_name_job(&fixture).await;
        let broker = job.broker.clone();
        let agents = broker.panes.agent_context();
        let target = GraphJob::name_target(location).unwrap();
        let deadline = Instant::now() + Duration::from_secs(4);
        agents
            .names
            .arm_graph_start(job.name_id, target, &run, deadline)
            .unwrap();
        broker
            .panes
            .observe_graph_name(job.caller.clone(), target, job.name_id, deadline)
            .await;
        let bound = agents.names.graph_start_result(job.name_id, None).unwrap();
        let NameResult::Bound { name, agent_id } = bound else {
            panic!("the ordinary PTY observer did not bind the reservation");
        };
        let receipt = job.current_receipt().unwrap();
        assert!(matches!(
            receipt.name_result,
            Some(NameResult::Pending { .. })
        ));
        let (owner, name_id) = (job.caller.owner(), job.name_id);

        drop(job);

        let result = broker
            .graph_records
            .lock()
            .unwrap()
            .receipt(owner, receipt.boot_id, receipt.operation_id, Instant::now())
            .unwrap();
        assert!(result.settled());
        assert_eq!(result.phase, Phase::Ready);
        assert_eq!(result.location, receipt.location);
        assert_eq!(
            result.name_result,
            Some(NameResult::Bound { name, agent_id })
        );
        assert_eq!(
            agents.names.candidate(name).unwrap().target.agent_id,
            agent_id
        );
        assert!(agents.names.graph_start_result(name_id, None).is_none());
        fixture.finish().await;
    }

    #[tokio::test]
    async fn graph_name_deadline_rejects_late_proof_and_releases_reservation() {
        use sodashitsu_agent_observation::Request as Observation;
        use sodashitsu_protocol::agent_kind::AgentKind;

        let fixture = crate::runtime::http::AgentHttpFixture::new().await;
        let (job, location, run) = ready_name_job(&fixture).await;
        let panes = &job.broker.panes;
        let agents = panes.agent_context();
        let target = GraphJob::name_target(location).unwrap();
        let request = Observation::new(target.workspace_id, target.pane_id, target.run_id).unwrap();
        let observation = agents
            .bind_notice_observation(job.caller.clone(), request)
            .unwrap();
        let scope = panes.binding_scope(observation.clone()).await.unwrap();
        let reply = panes
            .observe_agent(agents.admit(observation).unwrap())
            .await
            .unwrap();
        let agent = reply
            .agent()
            .expect("the fixture Claude process should be observable");
        let (proof, _gate) = scope.notice_actor(agent.id(), agent.kind()).await.unwrap();
        let deadline = Instant::now() + Duration::from_millis(100);
        agents
            .names
            .arm_graph_start(job.name_id, target, &run, deadline)
            .unwrap();
        let captured = Instant::now();
        assert!(captured < deadline && deadline < proof.expires);
        tokio::time::sleep_until(deadline.into()).await;
        agents.names.prune_expired_starts();
        let late = agents.names.bind_start(
            job.name_id,
            captured,
            request,
            agent,
            proof.foreground(),
            proof.image,
            proof.expires,
            reply.expires_at(),
        );
        assert!(late.0.is_none() && late.1.is_none());
        assert!(matches!(
            agents.names.graph_start_result(job.name_id, None),
            Some(NameResult::Pending { .. }),
        ));

        job.observe_name(location, run).await;

        let name = job.request.agent_name.unwrap();
        let receipt = job.current_receipt().unwrap();
        assert!(receipt.settled());
        assert_eq!(receipt.phase, Phase::Ready);
        assert_eq!(
            receipt.name_result,
            Some(NameResult::Failed {
                name: Some(name),
                reason: NameReason::Deadline,
            })
        );
        assert!(agents.names.candidate(name).is_none());
        assert!(agents.names.graph_start_result(job.name_id, None).is_none());
        let next = Uuid::new_v4();
        assert_eq!(
            agents.names.reserve_graph_start(
                next,
                target,
                AgentKind::Claude,
                Some(name),
                job.caller.clone(),
                job.deadline(),
            ),
            Ok(name)
        );
        agents.names.close_start(next);
        drop(job);
        fixture.finish().await;
    }
    #[tokio::test]
    async fn graph_name_terminal_failure_rejects_fresh_proof_before_release() {
        use sodashitsu_agent_observation::Request as Observation;
        use sodashitsu_protocol::agent_kind::AgentKind;

        let fixture = crate::runtime::http::AgentHttpFixture::new().await;
        let (job, location, run) = ready_name_job(&fixture).await;
        let broker = job.broker.clone();
        let agents = broker.panes.agent_context();
        let target = GraphJob::name_target(location).unwrap();
        let request = Observation::new(target.workspace_id, target.pane_id, target.run_id).unwrap();
        let deadline = job.deadline();
        let name_id = job.name_id;
        agents
            .names
            .arm_graph_start(name_id, target, &run, deadline)
            .unwrap();
        let name = job.request.agent_name.unwrap();
        let failed = NameResult::Failed {
            name: Some(name),
            reason: NameReason::Unobserved,
        };
        assert_eq!(
            agents
                .names
                .graph_start_result(name_id, Some(NameReason::Unobserved)),
            Some(failed.clone()),
        );

        let captured = Instant::now();
        let observation = agents
            .bind_notice_observation(job.caller.clone(), request)
            .unwrap();
        let scope = broker
            .panes
            .binding_scope(observation.clone())
            .await
            .unwrap();
        let reply = broker
            .panes
            .observe_agent(agents.admit(observation).unwrap())
            .await
            .unwrap();
        let agent = reply
            .agent()
            .expect("the fixture Claude process should be observable");
        let (proof, _gate) = scope.notice_actor(agent.id(), agent.kind()).await.unwrap();
        assert!(Instant::now() < deadline && Instant::now() < proof.expires && proof.current());
        let late = agents.names.bind_start(
            name_id,
            captured,
            request,
            agent,
            proof.foreground(),
            proof.image,
            proof.expires,
            reply.expires_at(),
        );
        assert!(late.0.is_none() && late.1.is_none());
        assert_eq!(
            agents.names.graph_start_result(name_id, None),
            Some(failed.clone()),
        );
        assert!(agents.names.candidate(name).is_none());

        let caller = job.caller.clone();
        let pending = job.current_receipt().unwrap();
        drop(job);

        let result = broker
            .graph_records
            .lock()
            .unwrap()
            .receipt(
                caller.owner(),
                pending.boot_id,
                pending.operation_id,
                Instant::now(),
            )
            .unwrap();
        assert!(result.settled());
        assert_eq!(result.name_result, Some(failed));
        assert!(agents.names.graph_start_result(name_id, None).is_none());
        let next = Uuid::new_v4();
        assert_eq!(
            agents.names.reserve_graph_start(
                next,
                target,
                AgentKind::Claude,
                Some(name),
                caller,
                deadline,
            ),
            Ok(name),
        );
        agents.names.close_start(next);
        fixture.finish().await;
    }
}

impl super::Broker {
    /// Probe programs without launching a child. The permit remains held by the
    /// blocking worker even if its caller stops waiting.
    pub(in crate::runtime) async fn graph_options(
        self: &std::sync::Arc<Self>,
        caller: crate::runtime::caller::CallerGrant,
        connection: &crate::runtime::lifecycle::ConnectionGrant,
        request: sodashitsu_protocol::graph_pane::OptionsRequest,
    ) -> Result<sodashitsu_protocol::graph_pane::Options> {
        use sodashitsu_protocol::agent_kind::AgentKind;
        caller
            .check_connection(connection)
            .map_err(super::runtime_failure)?;
        if !connection.is_normal_for(&self.clients) {
            return Err(Failure::Unauthorized);
        }
        let target = self
            .panes
            .graph_operator_target(caller.clone(), request.workspace_id, request.tab_id)
            .await
            .map_err(super::runtime_failure)?;
        let permit = self
            .launch_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let path = std::path::PathBuf::from(&target.cwd);
        let search = self.launch_path();
        let worker = self
            .launch_pool
            .start(Duration::from_secs(5), move |_context| {
                let _permit = permit;
                let result = (|| {
                    let cancel = sodashitsu_tasks::Cancellation::new(Duration::from_secs(5))
                        .map_err(|_| Failure::Internal)?;
                    Ok::<_, Failure>(
                        AgentKind::ALL
                            .into_iter()
                            .filter_map(|engine| {
                                sodashitsu_tasks::InitialLaunch::interactive(
                                    &path, engine, &search, &cancel,
                                )
                                .ok()
                                .map(|_| engine)
                            })
                            .collect::<Vec<_>>(),
                    )
                })();
                Ok(result)
            })
            .map_err(|_| Failure::Busy)?;
        let control = worker.cancellation();
        let outcome = worker.wait().await;
        control.settled().await;
        let engines = match outcome {
            sodashitsu_persist::operation::Outcome::Finished(Ok(result)) => result?,
            _ => return Err(Failure::Unavailable),
        };
        caller
            .check_connection(connection)
            .map_err(super::runtime_failure)?;
        let current = self
            .panes
            .graph_operator_target(caller.clone(), request.workspace_id, request.tab_id)
            .await
            .map_err(super::runtime_failure)?;
        if current.target_stamp != target.target_stamp {
            return Err(Failure::Changed);
        }
        let mut target = target;
        target.engines = engines.clone();
        let (boot_id, operation_id) = caller
            .with_held_login(|| {
                Some(
                    self.graph_records
                        .lock()
                        .map_err(|_| Failure::Internal)
                        .and_then(|mut records| {
                            records.issue(caller.owner(), target.clone(), Instant::now())
                        }),
                )
            })
            .ok_or(Failure::Unauthorized)??;
        Ok(sodashitsu_protocol::graph_pane::Options {
            boot_id,
            operation_id,
            anchor_pane_id: target.anchor_pane_id,
            target_stamp: target.target_stamp,
            engines,
        })
    }
    pub(in crate::runtime) async fn graph_add(
        self: &std::sync::Arc<Self>,
        caller: crate::runtime::caller::CallerGrant,
        connection: &crate::runtime::lifecycle::ConnectionGrant,
        request: AddRequest,
    ) -> Result<Receipt> {
        caller
            .check_connection(connection)
            .map_err(super::runtime_failure)?;
        if !connection.is_normal_for(&self.clients) {
            return Err(Failure::Unauthorized);
        }
        let inspection = self
            .graph_records
            .lock()
            .map_err(|_| Failure::Internal)?
            .inspect_add(caller.owner(), &request, Instant::now())?;
        let target = match inspection {
            Ok(receipt) => return Ok(receipt),
            Err(target) => target,
        };
        let current = self
            .panes
            .graph_operator_target(caller.clone(), target.workspace_id, target.tab_id)
            .await
            .map_err(super::runtime_failure)?;
        if current.target_stamp != target.target_stamp {
            return Err(Failure::Changed);
        }
        caller
            .check_connection(connection)
            .map_err(super::runtime_failure)?;
        let admission = caller
            .with_held_login(|| {
                Some(
                    self.graph_records
                        .lock()
                        .map_err(|_| Failure::Internal)
                        .and_then(|mut records| {
                            records.add(caller.owner(), request.clone(), Instant::now(), || {
                                self.launch_slots
                                    .clone()
                                    .try_acquire_owned()
                                    .map_err(|_| Failure::Busy)
                            })
                        }),
                )
            })
            .ok_or(Failure::Unauthorized)??;
        match admission {
            Admission::Known(receipt) => Ok(receipt),
            Admission::Started(receipt, permit) => {
                let job = GraphJob {
                    broker: self.clone(),
                    caller,
                    request,
                    target,
                    attempt: receipt.attempt,
                    deadline: Instant::now() + Duration::from_secs(20),
                    finished: std::sync::atomic::AtomicBool::new(false),
                    start_deadline: std::sync::Mutex::new(None),
                    name_id: Uuid::new_v4(),
                    slot: std::sync::Arc::new(permit),
                };
                self.panes
                    .launch_operator_job(std::sync::Arc::new(super::OperatorLaunch::Graph(job)));
                Ok(receipt)
            }
        }
    }
    pub(in crate::runtime) async fn graph_continue(
        self: &std::sync::Arc<Self>,
        caller: crate::runtime::caller::CallerGrant,
        connection: &crate::runtime::lifecycle::ConnectionGrant,
        request: sodashitsu_protocol::graph_pane::ContinueRequest,
    ) -> Result<Receipt> {
        caller
            .check_connection(connection)
            .map_err(super::runtime_failure)?;
        if !connection.is_normal_for(&self.clients) {
            return Err(Failure::Unauthorized);
        }
        let (original, target, receipt) = {
            let mut ledger = self.graph_records.lock().map_err(|_| Failure::Internal)?;
            let receipt = ledger.receipt(
                caller.owner(),
                request.boot_id,
                request.operation_id,
                Instant::now(),
            )?;
            let (original, target) = ledger
                .request(request.operation_id)
                .ok_or(Failure::NotFound)?;
            (original, target, receipt)
        };
        if request.expected_attempt < receipt.attempt {
            return Ok(receipt);
        }
        if request.expected_attempt != receipt.attempt
            || !receipt.settled()
            || !matches!(receipt.phase, Phase::StartFailed | Phase::SupervisionFailed)
        {
            return Err(Failure::Changed);
        }
        self.panes
            .graph_inspect_continue(caller.clone(), target, original, receipt)
            .await
            .map_err(super::runtime_failure)?;
        caller
            .check_connection(connection)
            .map_err(super::runtime_failure)?;
        let (original, target, admission) = caller
            .with_held_login(|| {
                Some((|| {
                    let mut ledger = self.graph_records.lock().map_err(|_| Failure::Internal)?;
                    let (original, target) = ledger
                        .request(request.operation_id)
                        .ok_or(Failure::NotFound)?;
                    let admission = ledger.continue_attempt(
                        caller.owner(),
                        request.boot_id,
                        request.operation_id,
                        request.expected_attempt,
                        Instant::now(),
                        || {
                            self.launch_slots
                                .clone()
                                .try_acquire_owned()
                                .map_err(|_| Failure::Busy)
                        },
                    )?;
                    Ok::<_, Failure>((original, target, admission))
                })())
            })
            .ok_or(Failure::Unauthorized)??;
        match admission {
            Admission::Known(receipt) => Ok(receipt),
            Admission::Started(receipt, permit) => {
                let job = GraphJob {
                    broker: self.clone(),
                    caller,
                    request: original,
                    target,
                    attempt: receipt.attempt,
                    deadline: Instant::now() + Duration::from_secs(20),
                    finished: std::sync::atomic::AtomicBool::new(false),
                    start_deadline: std::sync::Mutex::new(None),
                    name_id: Uuid::new_v4(),
                    slot: std::sync::Arc::new(permit),
                };
                self.panes
                    .launch_operator_job(std::sync::Arc::new(super::OperatorLaunch::Graph(job)));
                Ok(receipt)
            }
        }
    }
    pub(in crate::runtime) fn graph_receipt(
        &self,
        caller: &crate::runtime::caller::CallerGrant,
        connection: &crate::runtime::lifecycle::ConnectionGrant,
        request: sodashitsu_protocol::graph_pane::ReceiptRequest,
    ) -> Result<Receipt> {
        caller
            .check_connection(connection)
            .map_err(super::runtime_failure)?;
        if !connection.is_normal_for(&self.clients) {
            return Err(Failure::Unauthorized);
        }
        self.graph_records
            .lock()
            .map_err(|_| Failure::Internal)?
            .receipt(
                caller.owner(),
                request.boot_id,
                request.operation_id,
                Instant::now(),
            )
    }
}

/// One accepted attempt. Its lifetime is independent of the management WS.
pub(in crate::runtime) struct GraphJob {
    broker: std::sync::Arc<super::Broker>,
    caller: crate::runtime::caller::CallerGrant,
    pub(in crate::runtime) request: AddRequest,
    pub(in crate::runtime) target: Target,
    pub(in crate::runtime) attempt: u16,
    deadline: Instant,
    finished: std::sync::atomic::AtomicBool,
    start_deadline: std::sync::Mutex<Option<Instant>>,
    name_id: Uuid,
    slot: std::sync::Arc<OwnedSemaphorePermit>,
}
impl GraphJob {
    pub(in crate::runtime) fn deadline(&self) -> Instant {
        self.deadline
    }
    pub(in crate::runtime) fn check(
        &self,
    ) -> std::result::Result<(), sodashitsu_tasks::operator::LaunchFailure> {
        use sodashitsu_tasks::operator::LaunchFailure;
        if Instant::now() >= self.deadline {
            return Err(LaunchFailure::Cancelled);
        }
        self.caller.check().map_err(|_| LaunchFailure::Cancelled)
    }
    pub(in crate::runtime) fn begin_start(&self) -> Instant {
        let mut deadline = self
            .start_deadline
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *deadline.get_or_insert_with(|| self.deadline.min(Instant::now() + Duration::from_secs(5)))
    }
    pub(in crate::runtime) fn commit(
        &self,
    ) -> std::result::Result<(), sodashitsu_tasks::operator::LaunchFailure> {
        let deadline = self.begin_start();
        self.caller
            .with_held_login(|| (Instant::now() < deadline).then_some(()))
            .ok_or(sodashitsu_tasks::operator::LaunchFailure::Cancelled)
    }
    pub(in crate::runtime) fn active(&self) -> bool {
        !self.finished.load(std::sync::atomic::Ordering::Acquire)
    }
    pub(in crate::runtime) fn set_post_digest(&self, digest: [u8; 32]) -> Result<()> {
        self.broker
            .graph_records
            .lock()
            .map_err(|_| Failure::Internal)?
            .set_post_digest(self.request.operation_id, digest)
    }
    pub(in crate::runtime) fn failure_reason(&self) -> Reason {
        if self.caller.check().is_err() {
            Reason::Unauthorized
        } else if Instant::now() >= self.deadline
            || (self
                .current_receipt()
                .is_some_and(|r| r.phase == Phase::Starting)
                && self
                    .start_deadline
                    .lock()
                    .ok()
                    .and_then(|d| *d)
                    .is_some_and(|deadline| Instant::now() >= deadline))
        {
            Reason::Deadline
        } else {
            Reason::StartFailed
        }
    }
    pub(in crate::runtime) fn current_target(&self) -> Option<Target> {
        self.broker
            .graph_records
            .lock()
            .ok()?
            .request(self.request.operation_id)
            .map(|(_, target)| target)
    }
    pub(in crate::runtime) fn current_receipt(&self) -> Option<Receipt> {
        self.broker
            .graph_records
            .lock()
            .ok()?
            .receipt(
                self.caller.owner(),
                self.request.boot_id,
                self.request.operation_id,
                Instant::now(),
            )
            .ok()
    }
    pub(in crate::runtime) fn caller(&self) -> &crate::runtime::caller::CallerGrant {
        &self.caller
    }
    pub(in crate::runtime) fn report(
        &self,
        phase: Phase,
        location: Option<sodashitsu_protocol::graph_pane::Location>,
        reason: Option<Reason>,
    ) -> Result<()> {
        self.publish(|receipt| {
            receipt.phase = phase;
            receipt.location = location;
            receipt.reason = reason;
        })
    }

    fn publish(&self, change: impl FnOnce(&mut Receipt)) -> Result<()> {
        let mut records = self
            .broker
            .graph_records
            .lock()
            .map_err(|_| Failure::Internal)?;
        if records.publish(
            self.request.operation_id,
            self.attempt,
            Instant::now(),
            change,
        )? {
            self.finished
                .store(true, std::sync::atomic::Ordering::Release);
        }
        Ok(())
    }

    fn name_target(location: sodashitsu_tasks::operator::Location) -> Option<StartTarget> {
        StartTarget::new(
            location.workspace.as_uuid(),
            location.pane.as_uuid(),
            location.run.as_uuid(),
        )
    }

    pub(in crate::runtime) fn reserve_name(
        &self,
        location: sodashitsu_tasks::operator::Location,
    ) -> std::result::Result<(), Reason> {
        let Some(kind) = self.request.kind.agent() else {
            return Ok(());
        };
        let target = Self::name_target(location).ok_or(Reason::Internal)?;
        let agents = self.broker.panes.agent_context();
        agents.names.prune_expired_starts();
        agents.names.prune_closed();
        let name = self
            .caller
            .with_held_login(|| {
                Some(agents.names.reserve_graph_start(
                    self.name_id,
                    target,
                    kind,
                    self.request.agent_name,
                    self.caller.clone(),
                    self.deadline,
                ))
            })
            .ok_or(Reason::Unauthorized)?
            .map_err(|reason| match reason {
                NameReason::NameConflict => Reason::NameConflict,
                NameReason::Capacity => Reason::Capacity,
                NameReason::Deadline => Reason::Deadline,
                _ => Reason::Internal,
            })?;
        self.publish(|receipt| {
            receipt.name_result = Some(NameResult::Pending { name: Some(name) });
        })
        .map_err(|_| Reason::Internal)
    }

    fn snapshot_name(&self, reason: NameReason) -> NameResult {
        self.broker
            .panes
            .agent_context()
            .names
            .graph_start_result(self.name_id, Some(reason))
            .unwrap_or(NameResult::Failed {
                name: self.request.agent_name,
                reason,
            })
    }

    fn release_name(&self) {
        if self.request.kind.agent().is_some() {
            self.broker
                .panes
                .agent_context()
                .names
                .close_start(self.name_id);
        }
    }

    pub(in crate::runtime) async fn observe_name(
        &self,
        location: sodashitsu_tasks::operator::Location,
        run: crate::runtime::panes::NameBindingRun,
    ) {
        if self.request.kind.agent().is_none() {
            return;
        }
        let deadline = self.deadline.min(Instant::now() + Duration::from_secs(5));
        let agents = self.broker.panes.agent_context();
        let result = match Self::name_target(location) {
            Some(target) => match self.caller.with_held_login(|| {
                Some(run.while_current(|| {
                    agents
                        .names
                        .arm_graph_start(self.name_id, target, &run, deadline)
                }))
            }) {
                Some(Some(Ok(()))) => {
                    tokio::select! {
                        reason = self.broker.panes.observe_graph_name(
                            self.caller.clone(), target, self.name_id, deadline,
                        ) => reason,
                        _ = run.ended() => NameReason::RunChanged,
                    }
                }
                Some(Some(Err(reason))) => reason,
                Some(None) => NameReason::RunChanged,
                None => NameReason::Unauthorized,
            },
            None => NameReason::Internal,
        };
        let name = self.snapshot_name(result);
        if self
            .publish(|receipt| receipt.name_result = Some(name))
            .is_err()
        {
            self.broker.clients.fault();
        }
        self.release_name();
    }

    pub(in crate::runtime) fn finish(
        &self,
        phase: Phase,
        location: Option<sodashitsu_protocol::graph_pane::Location>,
        reason: Option<Reason>,
    ) {
        if !self.active() {
            return;
        }
        let location =
            location.or_else(|| self.current_receipt().and_then(|receipt| receipt.location));
        let finish_name = self.request.kind.agent().is_some()
            && (matches!(phase, Phase::Rejected | Phase::StartFailed)
                || phase == Phase::Unknown && location.as_ref().is_none_or(|v| v.run_id.is_none()));
        let name = finish_name.then(|| {
            self.snapshot_name(match reason {
                Some(Reason::NameConflict) => NameReason::NameConflict,
                Some(Reason::Capacity) => NameReason::Capacity,
                Some(Reason::Deadline) => NameReason::Deadline,
                Some(Reason::Unauthorized) => NameReason::Unauthorized,
                Some(Reason::Changed) => NameReason::RunChanged,
                Some(Reason::OutcomeUnknown) => NameReason::StartUnconfirmed,
                Some(Reason::Internal) => NameReason::Internal,
                _ => NameReason::StartFailed,
            })
        });
        if self
            .publish(|receipt| {
                receipt.phase = phase;
                receipt.location = location;
                receipt.reason = reason;
                if let Some(name) = name {
                    receipt.name_result = Some(name);
                }
            })
            .is_err()
        {
            self.broker.clients.fault();
        }
        if finish_name {
            self.release_name();
        }
    }
    pub(in crate::runtime) async fn prepare(
        &self,
        previous: Option<sodashitsu_tasks::InitialLaunch>,
    ) -> std::result::Result<
        Option<sodashitsu_tasks::InitialLaunch>,
        sodashitsu_tasks::operator::LaunchFailure,
    > {
        use sodashitsu_tasks::operator::LaunchFailure;
        self.check()?;
        let Some(engine) = self.request.kind.agent() else {
            return Ok(None);
        };
        let path = std::path::PathBuf::from(&self.target.cwd);
        let search = self.broker.launch_path();
        let deadline = self
            .start_deadline
            .lock()
            .map_err(|_| LaunchFailure::Internal)?
            .unwrap_or(self.deadline);
        let remaining = deadline.saturating_duration_since(Instant::now());
        let slot = self.slot.clone();
        let work = self
            .broker
            .launch_pool
            .start(remaining, move |_context| {
                let _slot = slot;
                let result = (|| {
                    let cancel = sodashitsu_tasks::Cancellation::new(remaining)
                        .map_err(|_| LaunchFailure::Cancelled)?;
                    match previous {
                        Some(initial) => {
                            initial
                                .revalidate(&search, &cancel)
                                .map_err(super::launch::preparation_failure)?;
                            Ok(initial)
                        }
                        None => sodashitsu_tasks::InitialLaunch::interactive(
                            &path, engine, &search, &cancel,
                        )
                        .map_err(super::launch::preparation_failure),
                    }
                })();
                Ok(result)
            })
            .map_err(|_| LaunchFailure::Capacity)?;
        let control = work.cancellation();
        let result = work.wait().await;
        control.settled().await;
        let initial = match result {
            sodashitsu_persist::operation::Outcome::Finished(Ok(result)) => result?,
            sodashitsu_persist::operation::Outcome::Cancelled(_)
            | sodashitsu_persist::operation::Outcome::TimedOut(_) => {
                return Err(LaunchFailure::Cancelled);
            }
            _ => return Err(LaunchFailure::Internal),
        };
        self.check()?;
        Ok(Some(initial))
    }
}
impl Drop for GraphJob {
    fn drop(&mut self) {
        if self.active()
            && let Some(receipt) = self.current_receipt()
        {
            let has_run = receipt
                .location
                .as_ref()
                .is_some_and(|v| v.run_id.is_some());
            let name = matches!(receipt.name_result, Some(NameResult::Pending { .. })).then(|| {
                self.snapshot_name(if has_run {
                    NameReason::Unobserved
                } else {
                    NameReason::StartUnconfirmed
                })
            });
            if self
                .publish(|receipt| {
                    if matches!(
                        receipt.phase,
                        Phase::Creating | Phase::Starting | Phase::Supervising
                    ) {
                        receipt.phase = Phase::Unknown;
                        receipt.reason = Some(Reason::OutcomeUnknown);
                    }
                    if let Some(name) = name {
                        receipt.name_result = Some(name);
                    }
                })
                .is_err()
            {
                self.broker.clients.fault();
            }
        }
        self.release_name();
    }
}
