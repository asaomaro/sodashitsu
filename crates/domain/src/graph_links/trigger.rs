//! Decides when one saved relationship is ready to prepare a delivery.
use super::{ApprovalMode, Busy, Error, Link, Rule, Transition};
use std::time::{Duration, Instant};
use uuid::Uuid;

pub const APPROVAL_HOLD: Duration = Duration::from_secs(1);
pub const WAIT_LIMIT: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LinkIdentity {
    pub id: Uuid,
    pub from: Uuid,
    pub to: Uuid,
}

/// An executable rule from the current view, with both endpoints still present.
pub struct TriggerLink<'a> {
    pub(super) link: &'a Link,
    graph_paused: bool,
}

impl<'a> TriggerLink<'a> {
    pub(super) fn new(link: &'a Link, graph_paused: bool) -> Option<Self> {
        (!matches!(link.rule, Rule::Supervise {})).then_some(Self { link, graph_paused })
    }

    pub fn identity(&self) -> LinkIdentity {
        LinkIdentity {
            id: self.link.id,
            from: self.link.from,
            to: self.link.to,
        }
    }

    pub fn used_slots(&self) -> u64 {
        u64::from(self.link.usage.used)
    }

    pub fn delivery_kind(&self) -> Option<DeliveryKind> {
        match self.link.rule {
            Rule::Trigger {
                on: Transition::Done,
                ..
            } => Some(DeliveryKind::Completion),
            Rule::Trigger {
                on: Transition::Blocked,
                ..
            } => Some(DeliveryKind::ApprovalTrigger),
            Rule::Approval {
                mode: ApprovalMode::Notify,
                ..
            } => Some(DeliveryKind::ApprovalNotice),
            Rule::Approval {
                mode: ApprovalMode::Delegate,
                ..
            }
            | Rule::Supervise {} => None,
        }
    }

    pub fn delivery_configured(&self) -> bool {
        self.delivery_kind().is_some() && !self.graph_paused && !self.link.paused
    }

    pub fn enables_delivery(&self) -> bool {
        self.delivery_configured() && !self.link.limit_reached()
    }

    pub fn delivery_output_lines(&self) -> Option<usize> {
        self.delivery_kind()?;
        match self.link.rule {
            Rule::Trigger { output_lines, .. } => Some(usize::from(output_lines.unwrap_or(0))),
            Rule::Approval { output_lines, .. } => Some(usize::from(output_lines)),
            Rule::Supervise {} => None,
        }
    }

    pub fn is_completion_trigger(&self) -> bool {
        matches!(
            self.link.rule,
            Rule::Trigger {
                on: Transition::Done,
                ..
            }
        )
    }

    pub fn enables_completion_delivery(&self) -> bool {
        self.completion_configured() && !self.link.limit_reached()
    }

    pub fn completion_configured(&self) -> bool {
        self.is_completion_trigger() && !self.graph_paused && !self.link.paused
    }

    pub fn waits_for_busy_destination(&self) -> bool {
        matches!(
            self.link.rule,
            Rule::Trigger {
                when_busy: Busy::Wait,
                ..
            } | Rule::Approval {
                mode: ApprovalMode::Notify,
                ..
            }
        )
    }

    pub fn completion_output_lines(&self) -> Option<usize> {
        match &self.link.rule {
            Rule::Trigger {
                on: Transition::Done,
                output_lines,
                ..
            } => Some(usize::from(output_lines.unwrap_or(0))),
            _ => None,
        }
    }

    pub fn same_configuration(&self, previous: &Self) -> bool {
        self.identity() == previous.identity()
            && self.graph_paused == previous.graph_paused
            && self.link.paused == previous.link.paused
            && self.link.limit == previous.link.limit
            && self.link.rule == previous.link.rule
            && self.link.usage.epoch == previous.link.usage.epoch
    }

    pub fn settings(&self, executed: u64) -> Settings {
        let (transition, busy, action) = match &self.link.rule {
            Rule::Trigger { on, when_busy, .. } => (*on, *when_busy, Action::Trigger),
            Rule::Approval { mode, .. } => (
                Transition::Blocked,
                Busy::Wait,
                match mode {
                    ApprovalMode::Notify => Action::ApprovalNotice,
                    ApprovalMode::Delegate => Action::ApprovalDelegation,
                },
            ),
            Rule::Supervise {} => unreachable!("only trigger and approval rules use this state"),
        };
        let suppressed = if self.graph_paused {
            Some(Reason::GraphPaused)
        } else if self.link.paused {
            Some(Reason::LinkPaused)
        } else if executed >= u64::from(self.link.limit) {
            Some(Reason::LimitReached)
        } else {
            None
        };
        Settings {
            link: self.identity(),
            transition,
            busy,
            action,
            suppressed,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Settings {
    link: LinkIdentity,
    transition: Transition,
    busy: Busy,
    action: Action,
    suppressed: Option<Reason>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Actor {
    pub run_id: Uuid,
    pub agent_id: Uuid,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Source {
    pub actor: Actor,
    pub completed: u64,
    pub approval: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Target {
    pub actor: Actor,
    pub state: TargetState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TargetState {
    Unknown,
    Working,
    Idle,
    Blocked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    Source(Option<Source>),
    Target(Option<Target>),
    Tick,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cause {
    Completed(u64),
    Approval(u64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Trigger,
    ApprovalNotice,
    ApprovalDelegation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Candidate {
    pub link: LinkIdentity,
    pub source: Actor,
    pub target: Actor,
    pub cause: Cause,
    pub action: Action,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeliveryKind {
    Completion,
    ApprovalTrigger,
    ApprovalNotice,
}

impl DeliveryKind {
    pub fn for_candidate(candidate: Candidate) -> Option<Self> {
        match (candidate.action, candidate.cause) {
            (Action::Trigger, Cause::Completed(_)) => Some(Self::Completion),
            (Action::Trigger, Cause::Approval(_)) => Some(Self::ApprovalTrigger),
            (Action::ApprovalNotice, Cause::Approval(_)) => Some(Self::ApprovalNotice),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    GraphPaused,
    LinkPaused,
    LimitReached,
    SourceChanged,
    TargetChanged,
    TargetAbsent,
    TargetBlocked,
    TargetBusy,
    BusyTimeout,
    ApprovalResolved,
    PolicyChanged,
    Cancelled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    Prepare(Candidate),
    Waiting(Candidate),
    Skipped(Reason),
}

struct Approval {
    round: u64,
    since: Instant,
    handled: bool,
}

struct SeenSource {
    actor: Actor,
    present: bool,
    completed: u64,
    last_approval: Option<u64>,
    approval: Option<Approval>,
}

impl SeenSource {
    fn baseline(source: Source, at: Instant) -> Self {
        Self {
            actor: source.actor,
            present: true,
            completed: source.completed,
            last_approval: source.approval,
            approval: source.approval.map(|round| Approval {
                round,
                since: at,
                handled: true,
            }),
        }
    }

    fn reappear(&mut self, source: Source, at: Instant) {
        let completed = self.completed.max(source.completed);
        let last_approval = self.last_approval.max(source.approval);
        *self = Self::baseline(source, at);
        self.completed = completed;
        self.last_approval = last_approval;
    }

    /// Keep the largest round number even after its approval has resolved.
    fn observe_approval(&mut self, round: Option<u64>, at: Instant) -> bool {
        match round {
            None => self.approval.take().is_some(),
            Some(round) if self.last_approval.is_none_or(|last| round > last) => {
                self.last_approval = Some(round);
                self.approval
                    .replace(Approval {
                        round,
                        since: at,
                        handled: false,
                    })
                    .is_some()
            }
            Some(_) => false,
        }
    }
}

struct Pending {
    candidate: Candidate,
    since: Instant,
}

pub struct Trigger {
    settings: Settings,
    observed_at: Instant,
    source: Option<SeenSource>,
    target: Option<Target>,
    pending: Option<Pending>,
}

impl Trigger {
    pub fn new(
        settings: Settings,
        at: Instant,
        source: Option<Source>,
        target: Option<Target>,
    ) -> Self {
        Self {
            settings,
            observed_at: at,
            source: source.map(|source| SeenSource::baseline(source, at)),
            target,
            pending: None,
        }
    }

    pub fn approval_deadline(&self) -> Option<Instant> {
        if self.settings.transition != Transition::Blocked {
            return None;
        }
        let approval = self.source.as_ref()?.approval.as_ref()?;
        (!approval.handled)
            .then(|| approval.since.checked_add(APPROVAL_HOLD))
            .flatten()
    }

    pub fn waiting_deadline(&self) -> Option<Instant> {
        self.pending.as_ref()?.since.checked_add(WAIT_LIMIT)
    }

    pub fn observe(&mut self, event: Event, at: Instant) -> Option<Decision> {
        if !self.advance(at) {
            return None;
        }
        match event {
            Event::Source(source) => self.observe_source(source, at),
            Event::Target(target) => {
                self.target = target;
                self.check_approval(at).or_else(|| self.resolve_waiting(at))
            }
            Event::Tick => self.check_approval(at).or_else(|| self.expire(at)),
        }
    }

    pub fn configure(
        &mut self,
        settings: Settings,
        at: Instant,
    ) -> Result<Option<Decision>, Error> {
        if settings.link != self.settings.link {
            return Err(Error::Invalid);
        }
        if !self.advance(at) {
            return Ok(None);
        }
        let action_changed = self.settings.transition != settings.transition
            || self.settings.action != settings.action;
        if action_changed
            && let Some(approval) = self.source.as_mut().and_then(|s| s.approval.as_mut())
        {
            approval.handled = true;
        }
        self.settings = settings;
        let reason = settings.suppressed.or_else(|| {
            (action_changed || settings.busy == Busy::Skip).then_some(Reason::PolicyChanged)
        });
        Ok(reason
            .and_then(|reason| self.cancel_wait(reason))
            .or_else(|| self.expire(at)))
    }

    /// Retires this rule's observations and timers. No later event can reuse it.
    pub fn cancel(mut self) -> Option<Decision> {
        self.cancel_wait(Reason::Cancelled)
    }

    fn advance(&mut self, at: Instant) -> bool {
        if at < self.observed_at {
            return false;
        }
        self.observed_at = at;
        true
    }

    fn observe_source(&mut self, source: Option<Source>, at: Instant) -> Option<Decision> {
        let Some(source) = source else {
            if let Some(seen) = &mut self.source {
                seen.present = false;
                seen.approval = None;
            }
            return self.cancel_wait(Reason::SourceChanged);
        };
        let Some(seen) = self
            .source
            .as_mut()
            .filter(|seen| seen.actor == source.actor)
        else {
            self.source = Some(SeenSource::baseline(source, at));
            return self.cancel_wait(Reason::SourceChanged);
        };
        if !seen.present {
            seen.reappear(source, at);
            return None;
        }
        let completed = source.completed > seen.completed;
        seen.completed = seen.completed.max(source.completed);
        let approval_resolved = seen.observe_approval(source.approval, at);
        if completed && self.settings.transition == Transition::Done {
            return Some(self.fire(source.actor, Cause::Completed(source.completed), at));
        }
        if approval_resolved
            && self.settings.transition == Transition::Blocked
            && let Some(decision) = self.cancel_wait(Reason::ApprovalResolved)
        {
            return Some(decision);
        }
        self.check_approval(at).or_else(|| self.expire(at))
    }

    fn check_approval(&mut self, at: Instant) -> Option<Decision> {
        if at < self.approval_deadline()? {
            return None;
        }
        let source = self.source.as_mut()?;
        let approval = source.approval.as_mut()?;
        approval.handled = true;
        let (actor, round) = (source.actor, approval.round);
        Some(self.fire(actor, Cause::Approval(round), at))
    }

    fn fire(&mut self, source: Actor, cause: Cause, at: Instant) -> Decision {
        self.pending = None;
        if let Some(reason) = self.settings.suppressed {
            return Decision::Skipped(reason);
        }
        let Some(target) = self.target else {
            return Decision::Skipped(Reason::TargetAbsent);
        };
        let candidate = Candidate {
            link: self.settings.link,
            source,
            target: target.actor,
            cause,
            action: self.settings.action,
        };
        match target.state {
            TargetState::Idle => Decision::Prepare(candidate),
            TargetState::Blocked => Decision::Skipped(Reason::TargetBlocked),
            _ if self.settings.busy == Busy::Skip => Decision::Skipped(Reason::TargetBusy),
            _ => {
                self.pending = Some(Pending {
                    candidate,
                    since: at,
                });
                Decision::Waiting(candidate)
            }
        }
    }

    fn resolve_waiting(&mut self, at: Instant) -> Option<Decision> {
        if let Some(expired) = self.expire(at) {
            return Some(expired);
        }
        let pending = self.pending.as_ref()?;
        match self.target {
            None => self.cancel_wait(Reason::TargetAbsent),
            Some(target) if target.actor != pending.candidate.target => {
                self.cancel_wait(Reason::TargetChanged)
            }
            Some(target) if target.state == TargetState::Idle => {
                let candidate = pending.candidate;
                self.pending = None;
                Some(Decision::Prepare(candidate))
            }
            Some(_) => None,
        }
    }

    fn expire(&mut self, at: Instant) -> Option<Decision> {
        if at >= self.waiting_deadline()? {
            return self.cancel_wait(Reason::BusyTimeout);
        }
        None
    }

    fn cancel_wait(&mut self, reason: Reason) -> Option<Decision> {
        self.pending.take().map(|_| Decision::Skipped(reason))
    }
}

#[cfg(test)]
mod tests;
