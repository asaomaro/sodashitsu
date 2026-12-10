use crate::runtime::{
    agents::Target,
    lifecycle::{Clients, RunSendGate},
    panes::{GraphSelection, Source},
};
use sodashitsu_agent_observation::Request;
use sodashitsu_domain::graph_links::{
    DeliveryReservation,
    trigger::{Actor, Candidate, Cause, DeliveryKind},
};
use std::{
    sync::{Arc, OnceLock},
    time::Instant,
};
use uuid::Uuid;

/// A committed supervision group authorizes a prompt to one current owner.
pub(in crate::runtime) struct SupervisionWrite {
    source: Source,
    clients: Arc<Clients>,
    target: Target,
    actor: Uuid,
    members: Vec<Uuid>,
    gate: Arc<RunSendGate>,
    deadline: Instant,
}

impl SupervisionWrite {
    pub(in crate::runtime::panes) fn new(
        source: Source,
        clients: Arc<Clients>,
        target: Target,
        intent: &super::SupervisionIntent,
        deadline: Instant,
    ) -> Self {
        Self {
            source,
            clients,
            target,
            actor: intent.actor.agent_id,
            members: intent
                .group
                .members()
                .keys()
                .filter_map(|endpoint| endpoint.local())
                .collect(),
            gate: intent.gate.clone(),
            deadline,
        }
    }

    pub(in crate::runtime) fn selection(&self) -> Option<&GraphSelection> {
        self.target.graph_selection()
    }

    pub(in crate::runtime) fn request(&self) -> Request {
        self.target.request()
    }

    pub(in crate::runtime) fn is_for(
        &self,
        context: &Arc<crate::runtime::agents::Context>,
    ) -> bool {
        self.target.is_for(context)
    }

    pub(in crate::runtime::panes) fn deadline(&self) -> Instant {
        self.deadline
    }

    pub(in crate::runtime::panes) fn actor(&self) -> Uuid {
        self.actor
    }

    pub(in crate::runtime) fn with_current<T>(&self, write: impl FnOnce() -> T) -> Option<T> {
        if Instant::now() >= self.deadline {
            return None;
        }
        let workspace = self.target.request().workspace_id();
        self.clients.while_running(|| {
            self.source
                .with_workspace_epochs(&[(workspace, self.target.workspace_epoch())], |document| {
                    self.target.check_snapshot(document).ok()?;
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
                    let _group = self.gate.lock_open()?;
                    let selection = self.selection()?;
                    let _run = selection.run().lock_current()?;
                    let _actor = selection.lock_observed(self.actor, None, Instant::now())?;
                    (Instant::now() < self.deadline).then(write)
                })
                .ok()
                .flatten()
        })
    }
}

/// The graph-owned lease for an input on the destination.
pub(in crate::runtime) struct GraphWrite {
    source: Source,
    clients: Arc<Clients>,
    from: Target,
    to: Target,
    candidate: Candidate,
    rule: Arc<RunSendGate>,
    deadline: Instant,
    reserved: OnceLock<DeliveryReservation>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(in crate::runtime) enum GraphEndpoint {
    Source,
    Destination,
}

type CheckedActor<'a> = (&'a GraphSelection, Actor, Option<Cause>);

impl GraphWrite {
    pub(in crate::runtime::panes) fn new(
        source: Source,
        clients: Arc<Clients>,
        from: Target,
        to: Target,
        candidate: Candidate,
        rule: Arc<RunSendGate>,
        deadline: Instant,
    ) -> Option<Arc<Self>> {
        let (source_request, target_request) = (from.request(), to.request());
        if from.graph_selection().is_none()
            || to.graph_selection().is_none()
            || Some(source_request.pane_id()) != candidate.link.from.local()
            || Some(target_request.pane_id()) != candidate.link.to.local()
            || source_request.run_id() != candidate.source.run_id
            || target_request.run_id() != candidate.target.run_id
            || source_request.run_id() == target_request.run_id()
            || DeliveryKind::for_candidate(candidate).is_none()
        {
            return None;
        }
        Some(Arc::new(Self {
            source,
            clients,
            from,
            to,
            candidate,
            rule,
            deadline,
            reserved: OnceLock::new(),
        }))
    }

    pub(in crate::runtime) fn request(&self, endpoint: GraphEndpoint) -> Request {
        self.target(endpoint).request()
    }

    fn target(&self, endpoint: GraphEndpoint) -> &Target {
        match endpoint {
            GraphEndpoint::Source => &self.from,
            GraphEndpoint::Destination => &self.to,
        }
    }

    pub(in crate::runtime) fn selection(&self, endpoint: GraphEndpoint) -> Option<&GraphSelection> {
        self.target(endpoint).graph_selection()
    }

    pub(in crate::runtime) fn is_for(
        &self,
        context: &Arc<crate::runtime::agents::Context>,
    ) -> bool {
        self.from.is_for(context) && self.to.is_for(context)
    }

    pub(in crate::runtime) fn actor(&self, endpoint: GraphEndpoint) -> Actor {
        match endpoint {
            GraphEndpoint::Source => self.candidate.source,
            GraphEndpoint::Destination => self.candidate.target,
        }
    }

    pub(in crate::runtime::panes) fn requires_approval(&self) -> bool {
        matches!(self.candidate.cause, Cause::Approval(_))
    }

    pub(in crate::runtime::panes) fn allows_approval_reply(&self) -> bool {
        DeliveryKind::for_candidate(self.candidate) == Some(DeliveryKind::ApprovalDelegation)
    }

    pub(in crate::runtime::panes) fn candidate(&self) -> Candidate {
        self.candidate
    }

    pub(in crate::runtime::panes) fn for_approval_reply(
        &self,
        deadline: Instant,
    ) -> Option<Arc<Self>> {
        if !self.allows_approval_reply() || self.reserved.get().is_none() {
            return None;
        }
        Some(Arc::new(Self {
            source: self.source.clone(),
            clients: self.clients.clone(),
            from: self.from.clone(),
            to: self.to.clone(),
            candidate: self.candidate,
            rule: self.rule.clone(),
            deadline,
            reserved: OnceLock::new(),
        }))
    }

    pub(in crate::runtime::panes) fn deadline(&self) -> Instant {
        self.deadline
    }

    pub(in crate::runtime::panes) fn commit_reservation(&self, slot: DeliveryReservation) -> bool {
        self.reserved.set(slot).is_ok()
    }

    pub(in crate::runtime::panes) fn write_if_current<T>(
        &self,
        write: impl FnOnce() -> T,
    ) -> Option<T> {
        self.reserved.get()?;
        self.with_current(write)
    }

    pub(in crate::runtime) fn with_current<T>(&self, write: impl FnOnce() -> T) -> Option<T> {
        if Instant::now() >= self.deadline {
            return None;
        }
        let epochs = [
            (
                self.from.request().workspace_id(),
                self.from.workspace_epoch(),
            ),
            (self.to.request().workspace_id(), self.to.workspace_epoch()),
        ];
        self.clients.while_running(|| {
            self.source
                .with_workspace_epochs(&epochs, |document| {
                    self.from.check_snapshot(document).ok()?;
                    self.to.check_snapshot(document).ok()?;
                    let _rule = self.rule.lock_open()?;
                    let (first, second) = self.ordered_selection()?;
                    let _first_run = first.0.run().lock_current()?;
                    let _second_run = second.0.run().lock_current()?;
                    let now = Instant::now();
                    let _first_actor = first.0.lock_observed(first.1.agent_id, first.2, now)?;
                    let _second_actor = second.0.lock_observed(second.1.agent_id, second.2, now)?;
                    (Instant::now() < self.deadline).then(write)
                })
                .ok()
                .flatten()
        })
    }

    fn ordered_selection(&self) -> Option<(CheckedActor<'_>, CheckedActor<'_>)> {
        let from = (
            self.from.graph_selection()?,
            self.candidate.source,
            Some(self.candidate.cause),
        );
        let to = (self.to.graph_selection()?, self.candidate.target, None);
        if self.candidate.source.run_id < self.candidate.target.run_id {
            Some((from, to))
        } else {
            Some((to, from))
        }
    }
}
