//! Authority shared by the existing remote flight and transport.
use super::mixed_authority::MixedWrite;
use crate::runtime::{
    lifecycle::{Clients, RunSendGate},
    machines::graph_proof::RemoteProof,
    panes::Source,
};
use sodashitsu_domain::graph_links::DeliveryReservation;
use sodashitsu_protocol::graph_agent::Cause;
use std::{
    sync::{Arc, OnceLock},
    time::Instant,
};

pub(in crate::runtime::panes) struct RemotePairWrite {
    pub clients: Arc<Clients>,
    pub rule: Arc<RunSendGate>,
    pub from: RemoteProof,
    pub to: RemoteProof,
    pub deadline: Instant,
    pub cause: Cause,
    tail: OnceLock<()>,
    reservation: OnceLock<DeliveryReservation>,
}
impl RemotePairWrite {
    pub fn new(
        clients: Arc<Clients>,
        rule: Arc<RunSendGate>,
        from: RemoteProof,
        to: RemoteProof,
        deadline: Instant,
        cause: Cause,
    ) -> Arc<Self> {
        Arc::new(Self {
            clients,
            rule,
            from,
            to,
            deadline,
            cause,
            tail: OnceLock::new(),
            reservation: OnceLock::new(),
        })
    }
    fn with_current<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        if Instant::now() >= self.deadline {
            return None;
        }
        self.clients.while_running(|| {
            let _rule = self.rule.lock_open()?;
            self.from
                .with_pair(&self.to, || {
                    if Instant::now() >= self.deadline {
                        None
                    } else {
                        Some(f())
                    }
                })
                .flatten()
        })
    }
    fn accept_tail(&self, cause: Cause) -> bool {
        cause == self.cause
            && self
                .with_current(|| self.tail.set(()).is_ok())
                .unwrap_or(false)
    }
    fn commit_reservation(&self, reservation: DeliveryReservation) -> bool {
        self.tail.get().is_some() && self.reservation.set(reservation).is_ok()
    }
    fn write_if_current<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        self.tail.get()?;
        self.reservation.get()?;
        self.with_current(f)
    }
}
/// Old pins identify an origin only; every network operation gets fresh pins.
pub(in crate::runtime::panes) enum ApprovalEndpoints {
    Pair {
        from: RemoteProof,
        to: RemoteProof,
    },
    Mixed {
        original: Arc<MixedWrite>,
        remote: RemoteProof,
    },
}
pub(in crate::runtime::panes) struct RemoteApprovalOrigin {
    pub endpoints: ApprovalEndpoints,
    pub rule: Arc<RunSendGate>,
    pub live: Arc<RunSendGate>,
    pub clients: Arc<Clients>,
    pub expires: Instant,
}
#[derive(Clone)]
enum ApprovalAuthority {
    Pair { from: RemoteProof, to: RemoteProof },
    Mixed(Arc<MixedWrite>),
}
pub(in crate::runtime::panes) struct RemoteApprovalWrite {
    authority: ApprovalAuthority,
    pub rule: Arc<RunSendGate>,
    pub live: Arc<RunSendGate>,
    pub clients: Arc<Clients>,
    pub deadline: Instant,
    local_recipient: Option<(
        crate::runtime::panes::PinnedActor,
        Arc<sodashitsu_pty::InputGate>,
    )>,
}
impl RemoteApprovalOrigin {
    pub fn renew(
        &self,
        from: Option<RemoteProof>,
        to: Option<RemoteProof>,
        deadline: Instant,
    ) -> Option<Arc<RemoteApprovalWrite>> {
        if deadline > self.expires || Instant::now() >= deadline {
            return None;
        }
        let authority = match &self.endpoints {
            ApprovalEndpoints::Pair {
                from: original_from,
                to: original_to,
            } => {
                let (from, to) = (from?, to?);
                if !original_from.same_approval_origin(&from)
                    || !original_to.same_approval_origin(&to)
                {
                    return None;
                }
                ApprovalAuthority::Pair { from, to }
            }
            ApprovalEndpoints::Mixed { original, remote } => {
                let fresh = if original.local_is_source() {
                    to?
                } else {
                    from?
                };
                if !remote.same_approval_origin(&fresh) {
                    return None;
                }
                let mixed = MixedWrite::new(
                    original.source.clone(),
                    original.clients.clone(),
                    original.local.clone(),
                    original.local_actor,
                    original.local_cause,
                    fresh,
                    original.rule.clone(),
                    deadline,
                    original.local_is_source(),
                )?;
                ApprovalAuthority::Mixed(mixed)
            }
        };
        let scope = Arc::new(RemoteApprovalWrite {
            authority,
            rule: self.rule.clone(),
            live: self.live.clone(),
            clients: self.clients.clone(),
            deadline,
            local_recipient: None,
        });
        scope.with_current(|| ())?;
        Some(scope)
    }
}
impl RemoteApprovalWrite {
    pub fn limited(&self, deadline: Instant) -> Option<Arc<Self>> {
        let deadline = deadline.min(self.deadline);
        if Instant::now() >= deadline {
            return None;
        }
        Some(Arc::new(Self {
            authority: self.authority.clone(),
            rule: self.rule.clone(),
            live: self.live.clone(),
            clients: self.clients.clone(),
            deadline,
            local_recipient: self.local_recipient.clone(),
        }))
    }
    pub fn with_local_recipient(
        &self,
        pin: crate::runtime::panes::PinnedActor,
        gate: Arc<sodashitsu_pty::InputGate>,
    ) -> Option<Arc<Self>> {
        let deadline = self.deadline.min(pin.expires);
        if Instant::now() >= deadline || !pin.current() || !gate.is_current() {
            return None;
        }
        Some(Arc::new(Self {
            authority: self.authority.clone(),
            rule: self.rule.clone(),
            live: self.live.clone(),
            clients: self.clients.clone(),
            deadline,
            local_recipient: Some((pin, gate)),
        }))
    }
    pub fn mixed_scope(&self) -> Option<Arc<MixedWrite>> {
        match &self.authority {
            ApprovalAuthority::Mixed(scope) => Some(scope.clone()),
            _ => None,
        }
    }
    pub fn recipient_remote(&self) -> Option<RemoteProof> {
        match &self.authority {
            ApprovalAuthority::Pair { to, .. } => Some(to.clone()),
            ApprovalAuthority::Mixed(scope) if scope.local_is_source() => {
                Some(scope.remote.clone())
            }
            _ => None,
        }
    }
    pub fn with_current<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        if Instant::now() >= self.deadline {
            return None;
        }
        let guarded = || match &self.local_recipient {
            Some((pin, gate)) => gate
                .while_current(|| {
                    if Instant::now() < pin.expires && pin.current() {
                        Some(f())
                    } else {
                        None
                    }
                })
                .flatten(),
            None => Some(f()),
        };
        match &self.authority {
            ApprovalAuthority::Pair { from, to } => self.clients.while_running(|| {
                let _rule = self.rule.lock_open()?;
                let _live = self.live.lock_open()?;
                from.with_pair(to, || {
                    if Instant::now() < self.deadline {
                        guarded()
                    } else {
                        None
                    }
                })
                .flatten()
            }),
            ApprovalAuthority::Mixed(scope) => scope
                .with_current(|| {
                    self.live
                        .while_open(|| {
                            if Instant::now() < self.deadline {
                                guarded()
                            } else {
                                None
                            }
                        })
                        .flatten()
                })
                .flatten(),
        }
    }
}
pub(in crate::runtime::panes) struct RemoteSupervisionWrite {
    pub source: Source,
    pub members: Vec<uuid::Uuid>,
    pub clients: Arc<Clients>,
    pub rule: Arc<RunSendGate>,
    pub remote: RemoteProof,
    pub deadline: Instant,
}
impl RemoteSupervisionWrite {
    fn with_current<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        if Instant::now() >= self.deadline {
            return None;
        }
        self.clients.while_running(|| {
            self.source
                .with_workspace_epochs(&[], |document| {
                    let members = document
                        .snapshot()
                        .workspaces
                        .iter()
                        .flat_map(|workspace| &workspace.tabs)
                        .flat_map(|tab| &tab.panes)
                        .filter(|pane| {
                            pane.content.terminal().is_some()
                                && self.members.binary_search(&pane.id).is_ok()
                        })
                        .count();
                    if members != self.members.len() {
                        return None;
                    }
                    let _rule = self.rule.lock_open()?;
                    self.remote
                        .with_current(|| {
                            if Instant::now() >= self.deadline {
                                None
                            } else {
                                Some(f())
                            }
                        })
                        .flatten()
                })
                .ok()
                .flatten()
        })
    }
}
#[derive(Clone)]
pub(in crate::runtime::panes) enum RemoteScope {
    Mixed(Arc<MixedWrite>),
    Pair(Arc<RemotePairWrite>),
    Supervision(Arc<RemoteSupervisionWrite>),
}
impl RemoteScope {
    pub fn mixed(&self) -> Option<&Arc<MixedWrite>> {
        match self {
            Self::Mixed(s) => Some(s),
            _ => None,
        }
    }
    pub fn is_pair(&self) -> bool {
        matches!(self, Self::Pair(_))
    }
    pub fn source(&self) -> &RemoteProof {
        match self {
            Self::Mixed(s) => &s.remote,
            Self::Pair(s) => &s.from,
            Self::Supervision(s) => &s.remote,
        }
    }
    pub fn destination(&self) -> &RemoteProof {
        match self {
            Self::Mixed(s) => &s.remote,
            Self::Pair(s) => &s.to,
            Self::Supervision(s) => &s.remote,
        }
    }
    pub fn deadline(&self) -> Instant {
        match self {
            Self::Mixed(s) => s.deadline,
            Self::Pair(s) => s.deadline,
            Self::Supervision(s) => s.deadline,
        }
    }
    pub fn with_current<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        match self {
            Self::Mixed(s) => s.with_current(f),
            Self::Pair(s) => s.with_current(f),
            Self::Supervision(s) => s.with_current(f),
        }
    }
    pub fn write_if_current<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        match self {
            Self::Mixed(s) => s.write_if_current(f),
            Self::Pair(s) => s.write_if_current(f),
            Self::Supervision(s) => s.with_current(f),
        }
    }
    pub fn accept_tail(&self, cause: Cause) -> bool {
        match self {
            Self::Mixed(s) => s.with_current(|| ()).is_some(),
            Self::Pair(s) => s.accept_tail(cause),
            Self::Supervision(_) => false,
        }
    }
    pub fn commit_reservation(&self, r: DeliveryReservation) -> bool {
        match self {
            Self::Mixed(s) => s.commit_reservation(r),
            Self::Pair(s) => s.commit_reservation(r),
            Self::Supervision(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::machines::{link, scope::Epoch};
    use sodashitsu_protocol::{
        agent_kind::AgentKind,
        graph_agent::{Evidence, Run, Sample},
    };
    use std::{sync::Mutex, time::Duration};
    use uuid::Uuid;
    #[tokio::test]
    async fn tail_gate_rejects_wrong_cause_and_revoked_rule() {
        let (link, _owner, _peer) = link::test_pair_link();
        let epoch = Epoch::new(Uuid::new_v4()).unwrap();
        let lane = Arc::new(Mutex::new(true));
        let semaphore = Arc::new(tokio::sync::Semaphore::new(1));
        let sample = || Sample {
            run: Run {
                workspace_id: Uuid::new_v4(),
                tab_id: Uuid::new_v4(),
                pane_id: Uuid::new_v4(),
                run_id: Uuid::new_v4(),
                agent_id: Uuid::new_v4(),
            },
            evidence: Evidence::Idle,
            kind: AgentKind::Claude,
            completed: 0,
            approval_round: None,
            age_ms: 0,
            display: None,
        };
        let now = Instant::now();
        let from = RemoteProof::from_sample(
            epoch.clone(),
            link.clone(),
            lane.clone(),
            Arc::new(Mutex::new(true)),
            semaphore.clone(),
            &sample(),
            now,
            now,
        )
        .unwrap();
        let to = RemoteProof::from_sample(
            epoch,
            link,
            lane,
            Arc::new(Mutex::new(true)),
            semaphore,
            &sample(),
            now,
            now,
        )
        .unwrap();
        let rule = Arc::new(RunSendGate::default());
        let pair = RemotePairWrite::new(
            Clients::new(),
            rule.clone(),
            from,
            to,
            Instant::now() + Duration::from_secs(1),
            Cause::Completed(5),
        );
        let from_pane = Uuid::new_v4();
        let to_pane = Uuid::new_v4();
        let terminals = std::collections::HashSet::from([from_pane, to_pane]);
        let patch = serde_json::from_value(serde_json::json!({
            "base_revision": 0,
            "operations": [{ "op": "add", "from": from_pane, "to": to_pane,
                "rule": { "kind": "trigger", "on": "done", "prompt": "go",
                    "output_lines": null, "when_busy": "wait" }, "limit": 2 }]
        }))
        .unwrap();
        let (document, _) = sodashitsu_domain::graph_links::Document::default()
            .apply(patch, &terminals)
            .unwrap();
        let identity = document
            .view(&terminals)
            .triggers()
            .next()
            .unwrap()
            .identity();
        let (_, bytes, reservation) = document
            .reserve_delivery(
                identity,
                sodashitsu_domain::graph_links::trigger::DeliveryKind::Completion,
                &terminals,
            )
            .unwrap();
        sodashitsu_domain::graph_links::Document::parse(&bytes).unwrap();
        assert!(!pair.commit_reservation(reservation));
        assert!(pair.write_if_current(|| ()).is_none());
        assert!(!pair.accept_tail(Cause::Completed(6)));
        assert!(pair.tail.get().is_none());
        assert!(pair.accept_tail(Cause::Completed(5)));
        assert!(!pair.accept_tail(Cause::Completed(5)));
        assert!(pair.commit_reservation(reservation));
        assert!(pair.write_if_current(|| ()).is_some());
        rule.close();
        assert!(pair.with_current(|| ()).is_none());
        assert!(pair.write_if_current(|| ()).is_none());
    }
    #[tokio::test]
    async fn supervision_requires_current_proof_and_rule_but_no_tail_or_reservation() {
        let (link, _owner, _peer) = link::test_pair_link();
        let epoch = Epoch::new(Uuid::new_v4()).unwrap();
        let life = Arc::new(Mutex::new(true));
        let sample = Sample {
            run: Run {
                workspace_id: Uuid::new_v4(),
                tab_id: Uuid::new_v4(),
                pane_id: Uuid::new_v4(),
                run_id: Uuid::new_v4(),
                agent_id: Uuid::new_v4(),
            },
            evidence: Evidence::Idle,
            kind: AgentKind::Claude,
            completed: 0,
            approval_round: None,
            age_ms: 0,
            display: None,
        };
        let now = Instant::now();
        let proof = RemoteProof::from_sample(
            epoch,
            link,
            Arc::new(Mutex::new(true)),
            life.clone(),
            Arc::new(tokio::sync::Semaphore::new(1)),
            &sample,
            now,
            now,
        )
        .unwrap();
        let rule = Arc::new(RunSendGate::default());
        let source = Source::new(Arc::new(
            sodashitsu_domain::SessionDocument::new(sodashitsu_domain::Snapshot::empty(0)).unwrap(),
        ));
        let scope = RemoteScope::Supervision(Arc::new(RemoteSupervisionWrite {
            source,
            members: Vec::new(),
            clients: Clients::new(),
            rule: rule.clone(),
            remote: proof,
            deadline: now + Duration::from_secs(1),
        }));
        assert!(scope.write_if_current(|| ()).is_some());
        *life.lock().unwrap() = false;
        assert!(scope.write_if_current(|| ()).is_none());
        *life.lock().unwrap() = true;
        rule.close();
        assert!(scope.write_if_current(|| ()).is_none());
    }
    #[tokio::test]
    async fn supervision_physical_fence_rejects_deleted_local_member_before_gate_reconcile() {
        use sodashitsu_domain::{SessionDocument, Snapshot, Workspace};
        use sodashitsu_extension_host::controller::{Controller, Options};
        use std::sync::atomic::{AtomicBool, Ordering};
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let member = workspace.tabs[0].panes[0].id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(workspace);
        let before = Arc::new(SessionDocument::new(snapshot).unwrap());
        let source = Source::new(before.clone());
        let path = std::env::temp_dir().join(format!("soda-supervision-source-{}", Uuid::new_v4()));
        let controller = Controller::new(Options::new(path.clone(), path.clone(), path)).unwrap();
        source.bind_scope(controller.link()).unwrap();
        let clients = Clients::new();
        let (link, _owner, _peer) = link::test_pair_link();
        let epoch = Epoch::new(Uuid::new_v4()).unwrap();
        let sample = Sample {
            run: Run {
                workspace_id: Uuid::new_v4(),
                tab_id: Uuid::new_v4(),
                pane_id: Uuid::new_v4(),
                run_id: Uuid::new_v4(),
                agent_id: Uuid::new_v4(),
            },
            evidence: Evidence::Idle,
            kind: AgentKind::Claude,
            completed: 0,
            approval_round: None,
            age_ms: 0,
            display: None,
        };
        let now = Instant::now();
        let proof = RemoteProof::from_sample(
            epoch,
            link,
            Arc::new(Mutex::new(true)),
            Arc::new(Mutex::new(true)),
            Arc::new(tokio::sync::Semaphore::new(1)),
            &sample,
            now,
            now,
        )
        .unwrap();
        let gate = Arc::new(RunSendGate::default());
        let scope = RemoteScope::Supervision(Arc::new(RemoteSupervisionWrite {
            source: source.clone(),
            members: vec![member],
            clients: clients.clone(),
            rule: gate.clone(),
            remote: proof,
            deadline: now + Duration::from_secs(4),
        }));
        assert_eq!(scope.write_if_current(|| 1), Some(1));
        let mut after = before.snapshot().clone();
        after.workspaces.clear();
        after.saved_ms += 1;
        source
            .publish_fixture(
                &before,
                Arc::new(SessionDocument::new(after).unwrap()),
                &clients,
            )
            .unwrap();
        // The graph gate is intentionally still open: topology reconciliation
        // has not happened. The physical callback must nonetheless be fenced.
        assert!(gate.lock_open().is_some());
        let polled = AtomicBool::new(false);
        assert!(
            scope
                .write_if_current(|| {
                    polled.store(true, Ordering::SeqCst);
                })
                .is_none()
        );
        assert!(!polled.load(Ordering::SeqCst));
        controller.stop_now();
    }
}
