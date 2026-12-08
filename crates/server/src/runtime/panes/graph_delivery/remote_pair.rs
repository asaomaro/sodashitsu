//! Authority shared by the existing remote flight and transport.
use super::mixed_authority::MixedWrite;
use crate::runtime::{
    lifecycle::{Clients, RunSendGate},
    machines::graph_proof::RemoteProof,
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
#[derive(Clone)]
pub(in crate::runtime::panes) enum RemoteScope {
    Mixed(Arc<MixedWrite>),
    Pair(Arc<RemotePairWrite>),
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
        }
    }
    pub fn destination(&self) -> &RemoteProof {
        match self {
            Self::Mixed(s) => &s.remote,
            Self::Pair(s) => &s.to,
        }
    }
    pub fn deadline(&self) -> Instant {
        match self {
            Self::Mixed(s) => s.deadline,
            Self::Pair(s) => s.deadline,
        }
    }
    pub fn with_current<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        match self {
            Self::Mixed(s) => s.with_current(f),
            Self::Pair(s) => s.with_current(f),
        }
    }
    pub fn write_if_current<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        match self {
            Self::Mixed(s) => s.write_if_current(f),
            Self::Pair(s) => s.write_if_current(f),
        }
    }
    pub fn accept_tail(&self, cause: Cause) -> bool {
        match self {
            Self::Mixed(s) => s.with_current(|| ()).is_some(),
            Self::Pair(s) => s.accept_tail(cause),
        }
    }
    pub fn commit_reservation(&self, r: DeliveryReservation) -> bool {
        match self {
            Self::Mixed(s) => s.commit_reservation(r),
            Self::Pair(s) => s.commit_reservation(r),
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
}
