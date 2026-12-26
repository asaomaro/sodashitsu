//! Graph reads and watch, owned by the existing tab-management socket.
use super::*;
use sodashitsu_protocol::graph::GraphScreen;
use sodashitsu_protocol::graph_pane::{self, AddRequest, Receipt};

pub(crate) fn receipt_advances(old: &Receipt, new: &Receipt) -> bool {
    use graph_pane::Phase;
    if new.boot_id != old.boot_id
        || new.operation_id != old.operation_id
        || new.attempt < old.attempt
    {
        return false;
    }
    if let (Some(before), Some(after)) = (&old.location, &new.location) {
        if before.workspace_id != after.workspace_id
            || before.tab_id != after.tab_id
            || before.pane_id != after.pane_id
            || before.run_id.is_some_and(|run| after.run_id != Some(run))
        {
            return false;
        }
    } else if old.location.is_some() && new.location.is_none() {
        return false;
    }
    if new.attempt > old.attempt {
        if matches!(old.phase, Phase::Ready | Phase::Rejected | Phase::Unknown) {
            return false;
        }
        // An intervening failure and explicit retry can have been observed by a
        // second connection. Once a run is known, a retry can only be for
        // supervision, so its name must still advance on that same run.
        return !old
            .location
            .as_ref()
            .is_some_and(|location| location.run_id.is_some())
            || name_advances(&old.name_result, &new.name_result);
    }
    let rank = |phase| match phase {
        Phase::Creating => 0,
        Phase::Starting => 1,
        Phase::Supervising => 2,
        _ => 3,
    };
    let (before, after) = (rank(old.phase), rank(new.phase));
    if after < before || (before == 3 && (old.phase != new.phase || old.reason != new.reason)) {
        return false;
    }
    name_advances(&old.name_result, &new.name_result)
}

fn name_advances(
    old: &Option<graph_pane::NameResult>,
    new: &Option<graph_pane::NameResult>,
) -> bool {
    use graph_pane::NameResult;
    match (old, new) {
        (None, None) => true,
        (Some(NameResult::Pending { name: before }), Some(NameResult::Pending { name: after })) => {
            before.is_none() || before == after
        }
        (Some(NameResult::Pending { name: before }), Some(NameResult::Bound { name, .. })) => {
            before.is_none_or(|v| v == *name)
        }
        (
            Some(NameResult::Pending { name: before }),
            Some(NameResult::Failed { name: after, .. }),
        ) => before.is_none() || before == after,
        (Some(before), Some(after)) => before == after,
        _ => false,
    }
}

pub(crate) fn receipt_matches(operation: &AddRequest, receipt: &Receipt) -> bool {
    receipt.matches_request(operation)
}

/// Form requests share the management socket and outlive the form that sent them.
#[derive(Default)]
pub(super) struct FormRequests {
    pending: Vec<FormPending>,
    results: VecDeque<FormReply>,
    tracked: Option<(AddRequest, Option<Receipt>)>,
    uncertain_continue: Option<u16>,
}
struct FormPending {
    id: u32,
    deadline: Option<Instant>,
    pane: bool,
    mutation: bool,
    update: bool,
    request: Option<serde_json::Value>,
    continuation: Option<graph_pane::ContinueRequest>,
}
pub(crate) struct FormReply {
    pub id: u32,
    pub result: Result<String, String>,
    mutation: bool,
}
impl FormRequests {
    fn push(&mut self, reply: FormReply) {
        let size = |reply: &FormReply| match &reply.result {
            Ok(s) | Err(s) => s.len(),
        };
        while self.results.len() >= 32
            || self.results.iter().map(size).sum::<usize>() + size(&reply) > 16 * 1024 * 1024
        {
            let Some(index) = self.results.iter().position(|r| !r.mutation) else {
                break;
            };
            self.results.remove(index);
        }
        if self.results.len() < 32
            && self.results.iter().map(size).sum::<usize>() + size(&reply) <= 16 * 1024 * 1024
        {
            self.results.push_back(reply);
        }
    }
    pub(super) fn reply(&mut self, id: u32, text: &str) -> bool {
        let Some(index) = self.pending.iter().position(|p| p.id == id) else {
            return false;
        };
        let pending = self.pending.swap_remove(index);
        let result = serde_json::from_str::<serde_json::Value>(text)
            .ok()
            .and_then(|v| {
                let object = v.as_object()?;
                if object.len() != 2 || object.get("id")?.as_u64()? != u64::from(id) {
                    return None;
                }
                if let Some(result) = object.get("result") {
                    let encoded = serde_json::to_string(result).ok()?;
                    let limit = if pending.pane {
                        8 * 1024
                    } else {
                        sodashitsu_domain::MAX_DOCUMENT_BYTES + 8192
                    };
                    if encoded.len() > limit {
                        return None;
                    }
                    if pending.update {
                        result
                            .get("revision")?
                            .as_u64()
                            .filter(|n| *n < (1 << 53))?;
                        return Some(Ok("{}".into()));
                    }
                    return Some(Ok(encoded));
                }
                let error = object.get("error")?.as_object()?;
                if error.len() != 1 {
                    return None;
                }
                Some(Err(error.get("code")?.as_str()?.to_owned()))
            })
            .unwrap_or_else(|| Err("invalid_response".into()));
        if pending.pane {
            if matches!(&result, Err(code) if code == "busy" || code == "capacity") {
                if let (Some(continuation), Some((operation, Some(receipt)))) =
                    (&pending.continuation, &self.tracked)
                {
                    if continuation.boot_id == operation.boot_id
                        && continuation.operation_id == operation.operation_id
                        && receipt.boot_id == continuation.boot_id
                        && receipt.operation_id == continuation.operation_id
                        && receipt.attempt == continuation.expected_attempt
                        && self.uncertain_continue == Some(continuation.expected_attempt)
                    {
                        self.uncertain_continue = None;
                    }
                }
            }
            if let (Some((operation, latest)), Ok(raw)) = (&mut self.tracked, &result) {
                if let Some(receipt) = graph_pane::decode::<Receipt>(raw.as_bytes()).filter(|r| {
                    receipt_matches(operation, r)
                        && latest.as_ref().is_none_or(|old| receipt_advances(old, r))
                }) {
                    if self
                        .uncertain_continue
                        .is_some_and(|expected| receipt.attempt > expected)
                    {
                        self.uncertain_continue = None;
                    }
                    *latest = Some(receipt);
                }
            }
        }
        self.push(FormReply {
            id,
            result,
            mutation: pending.mutation,
        });
        true
    }
    fn expire(&mut self, now: Instant) {
        let mut expired = Vec::new();
        for pending in &mut self.pending {
            if pending.deadline.is_some_and(|d| now >= d) {
                pending.deadline = None;
                expired.push(FormReply {
                    id: pending.id,
                    result: Err("outcome_unknown".into()),
                    mutation: pending.mutation,
                });
            }
        }
        for reply in expired {
            self.push(reply);
        }
    }
    fn deadline(&self) -> Option<Instant> {
        self.pending.iter().filter_map(|p| p.deadline).min()
    }
}

#[derive(Default)]
pub(crate) struct Channel {
    pub screen: Option<GraphScreen>,
    read_started: Option<Instant>,
    screen_started: Option<Instant>,
    pub watch: Option<Uuid>,
    pub watch_pending: Option<u32>,
    pub read_pending: Option<u32>,
    pub unwatch_pending: Option<u32>,
    pub floor: u64,
    pub stale: bool,
    pub queued: bool,
    pub success: Option<Instant>,
    pub deadline: Option<Instant>,
    watch_deadline: Option<Instant>,
    unwatch_deadline: Option<Instant>,
    retired: Vec<u32>,
    unwatch_failed: bool,
    generation: u64,
    read_generation: u64,
    pub(super) forms: FormRequests,
}
impl Channel {
    fn state(&mut self, value: &serde_json::Value) -> bool {
        match value
            .as_object()
            .and_then(|v| v.get("kind"))
            .and_then(|v| v.as_str())
        {
            Some("current") if value.as_object().is_some_and(|v| v.len() == 2) => {
                let Some(revision) = value["revision"].as_u64().filter(|r| *r < (1 << 53)) else {
                    return false;
                };
                self.floor = self.floor.max(revision);
                if self
                    .screen
                    .as_ref()
                    .is_some_and(|s| s.revision < self.floor)
                {
                    self.stale = true;
                }
            }
            Some("unread" | "readback_required")
                if value.as_object().is_some_and(|v| v.len() == 1) =>
            {
                self.stale = true
            }
            _ => return false,
        }
        self.queued = true;
        self.generation = self.generation.wrapping_add(1);
        true
    }
    pub(super) fn reply(&mut self, id: u32, body: Option<&str>) -> bool {
        if self.watch_pending == Some(id) {
            self.watch_pending = None;
            self.watch_deadline = None;
            let value = body.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok());
            if let Some(v) = value.filter(|v| v.as_object().is_some_and(|m| m.len() == 2)) {
                self.watch = v["subscription_id"]
                    .as_str()
                    .and_then(sodashitsu_protocol::pane_invocation::parse_id);
                if self.watch.is_none() || !self.state(&v["state"]) {
                    self.watch = None;
                    self.stale = true;
                }
            } else {
                self.stale = true;
            }
            return true;
        }
        if self.read_pending == Some(id) {
            self.read_pending = None;
            self.deadline = None;
            let screen = body.and_then(|s| GraphScreen::decode(s.as_bytes()));
            if let Some(mut screen) = screen
                .filter(|s| s.revision >= self.floor && self.read_generation == self.generation)
            {
                if let Some(started) = self.read_started {
                    let now = Instant::now();
                    for pane in &mut screen.panes {
                        if pane.named_agent.is_some_and(|a| {
                            now >= started + Duration::from_millis(u64::from(a.fresh_for_ms))
                        }) {
                            pane.named_agent = None;
                        }
                    }
                } else {
                    for pane in &mut screen.panes {
                        pane.named_agent = None;
                    }
                }
                self.screen = Some(screen);
                self.screen_started = self.read_started.take();
                self.stale = false;
                self.success = Some(Instant::now());
            } else {
                self.stale = true;
            }
            return true;
        }
        if self.unwatch_pending == Some(id) {
            self.unwatch_pending = None;
            self.unwatch_deadline = None;
            self.watch = None;
            self.unwatch_failed = body
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                != Some(json!({"completed":true}));
            return true;
        }
        if let Some(index) = self.retired.iter().position(|retired| *retired == id) {
            self.retired.swap_remove(index);
            return true;
        }
        false
    }
    pub(super) fn changed(&mut self, text: &str) -> bool {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
            return false;
        };
        let Some(watch) = self.watch else {
            return false;
        };
        if value.as_object().is_none_or(|v| v.len() != 3)
            || value["subscription_id"]
                .as_str()
                .and_then(sodashitsu_protocol::pane_invocation::parse_id)
                != Some(watch)
        {
            return false;
        }
        self.state(&value["state"])
    }
    pub(super) fn catalog_changed(&mut self, text: &str) -> bool {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
            return false;
        };
        let Some(watch) = self.watch else {
            return false;
        };
        if value["subscription_id"]
            .as_str()
            .and_then(sodashitsu_protocol::pane_invocation::parse_id)
            != Some(watch)
        {
            return false;
        }
        self.queued = true;
        true
    }
    fn expire_names(&mut self, now: Instant) {
        if let (Some(started), Some(screen)) = (self.screen_started, self.screen.as_mut()) {
            for pane in &mut screen.panes {
                if pane.named_agent.is_some_and(|a| {
                    now >= started + Duration::from_millis(u64::from(a.fresh_for_ms))
                }) {
                    pane.named_agent = None;
                }
            }
        }
    }
    pub fn fresh(&self, now: Instant) -> bool {
        !self.stale
            && self.watch.is_some()
            && self
                .success
                .is_some_and(|at| now.saturating_duration_since(at) < Duration::from_secs(6))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_changed_accepts_matching_watch_and_ignores_stale_watch() {
        let mut channel = Channel::default();
        let watch = Uuid::from_u128(42);
        let msg = json!({
            "event": "graph_remote_catalog_changed",
            "subscription_id": watch,
            "scope": "observations",
        })
        .to_string();
        assert!(!channel.catalog_changed(&msg));
        channel.watch = Some(watch);
        assert!(channel.catalog_changed(&msg));
        assert!(channel.queued);
        let other = json!({
            "event": "graph_remote_catalog_changed",
            "subscription_id": Uuid::from_u128(99),
            "scope": "observations",
        })
        .to_string();
        assert!(!channel.catalog_changed(&other));
    }
    #[test]
    fn watch_coalesces_and_discards_a_read_older_than_the_notification() {
        let id = Uuid::from_u128(1);
        let mut channel = Channel {
            watch_pending: Some(10),
            stale: true,
            ..Channel::default()
        };
        assert!(channel.reply(
            10,
            Some(
                &json!({"subscription_id":id,"state":{"kind":"current","revision":2}}).to_string()
            )
        ));
        assert_eq!(channel.watch, Some(id));
        channel.queued = false;
        channel.read_pending = Some(11);
        channel.read_generation = channel.generation;
        assert!(channel.changed(&json!({"event":"graph_settings_changed","subscription_id":id,"state":{"kind":"current","revision":3}}).to_string()));
        let old =
            json!({"revision":2,"paused":false,"panes":[],"links":[],"origins":[]}).to_string();
        assert!(channel.reply(11, Some(&old)));
        assert!(channel.screen.is_none());
        assert!(channel.stale);
        assert!(channel.queued);
        channel.read_pending = Some(12);
        channel.read_generation = channel.generation;
        let current =
            json!({"revision":3,"paused":false,"panes":[],"links":[],"origins":[]}).to_string();
        assert!(channel.reply(12, Some(&current)));
        assert!(channel.fresh(Instant::now()));
        assert!(!channel.fresh(Instant::now() + Duration::from_secs(6)));
        assert!(!channel.reply(11, Some(&old)));
    }
    #[test]
    fn names_expire_from_request_start_and_late_reads_do_not_restore_them() {
        let started = Instant::now();
        let body = json!({"revision":0,"paused":false,"panes":[{
            "workspace_id":"11111111-1111-4111-8111-111111111111",
            "tab_id":"22222222-2222-4222-8222-222222222222",
            "pane_id":"33333333-3333-4333-8333-333333333333",
            "kind":"terminal","run_id":"44444444-4444-4444-8444-444444444444",
            "agent":null,"subagents":null,"named_agent":{
                "id":"55555555-5555-4555-8555-555555555555","kind":"muse",
                "name":"worker","expires_at":1,"fresh_for_ms":1000}}],
            "links":[],"origins":[]})
        .to_string();
        let mut channel = Channel {
            read_pending: Some(1),
            read_started: Some(started),
            ..Channel::default()
        };
        assert!(channel.reply(1, Some(&body)));
        assert!(
            channel.screen.as_ref().unwrap().panes[0]
                .named_agent
                .is_some()
        );
        channel.expire_names(started + Duration::from_millis(1000));
        assert!(
            channel.screen.as_ref().unwrap().panes[0]
                .named_agent
                .is_none()
        );
        channel.read_pending = Some(2);
        channel.read_started = Some(started - Duration::from_secs(2));
        assert!(channel.reply(2, Some(&body)));
        assert!(
            channel.screen.as_ref().unwrap().panes[0]
                .named_agent
                .is_none()
        );
        assert!(!channel.reply(1, Some(&body)));
    }
    #[test]
    fn timed_out_form_request_still_drains_its_late_reply() {
        let mut requests = FormRequests::default();
        requests.pending.push(FormPending {
            id: 12,
            deadline: Some(Instant::now()),
            pane: true,
            mutation: true,
            update: false,
            request: None,
            continuation: None,
        });
        requests.expire(Instant::now());
        assert_eq!(
            requests.results.pop_front().unwrap().result.unwrap_err(),
            "outcome_unknown"
        );
        assert!(requests.reply(12, &json!({"id":12,"result":{"state":"late"}}).to_string()));
        assert_eq!(requests.results.pop_front().unwrap().id, 12);
        assert!(!requests.reply(12, "{}"));
    }
    #[test]
    fn obsolete_large_read_results_are_evicted_before_mutation_results() {
        let mut requests = FormRequests::default();
        requests.push(FormReply {
            id: 1,
            result: Ok("accepted".into()),
            mutation: true,
        });
        for id in 2..8 {
            requests.push(FormReply {
                id,
                result: Ok("x".repeat(4 * 1024 * 1024)),
                mutation: false,
            });
        }
        assert!(requests.results.iter().any(|r| r.id == 1));
        assert!(
            requests
                .results
                .iter()
                .map(|r| r.result.as_ref().map_or_else(|s| s.len(), |s| s.len()))
                .sum::<usize>()
                <= 16 * 1024 * 1024
        );
    }
    #[test]
    fn late_older_attempt_or_phase_cannot_replace_confirmed_receipt() {
        use graph_pane::{Location, Phase, Reason};
        let id = Uuid::from_u128(1);
        let location = Location {
            workspace_id: id,
            tab_id: id,
            pane_id: id,
            run_id: Some(id),
        };
        let ready = Receipt {
            boot_id: id,
            operation_id: id,
            attempt: 2,
            phase: Phase::Ready,
            location: Some(location),
            reason: None,
            name_result: None,
        };
        let mut earlier = ready.clone();
        earlier.attempt = 1;
        assert!(!receipt_advances(&ready, &earlier));
        earlier.attempt = 2;
        earlier.phase = Phase::Unknown;
        earlier.reason = Some(Reason::OutcomeUnknown);
        assert!(!receipt_advances(&ready, &earlier));
        earlier = ready.clone();
        earlier.location.as_mut().unwrap().pane_id = Uuid::from_u128(2);
        assert!(!receipt_advances(&ready, &earlier));
    }
    #[test]
    fn newer_attempt_readback_accepts_unseen_settlement_but_preserves_known_identity() {
        use graph_pane::{Location, NameReason, NameResult, Phase, Reason};
        let id = Uuid::from_u128(1);
        let run = Uuid::from_u128(2);
        let agent = Uuid::from_u128(3);
        let name = sodashitsu_protocol::agent_names::AgentName::parse("claude-1").unwrap();
        let other = sodashitsu_protocol::agent_names::AgentName::parse("claude-2").unwrap();
        let location = Location {
            workspace_id: id,
            tab_id: id,
            pane_id: id,
            run_id: None,
        };
        let starting = Receipt {
            boot_id: id,
            operation_id: id,
            attempt: 1,
            phase: Phase::Starting,
            location: Some(location.clone()),
            reason: None,
            name_result: Some(NameResult::Pending { name: Some(name) }),
        };
        let mut newer = Receipt {
            boot_id: id,
            operation_id: id,
            attempt: 2,
            phase: Phase::Ready,
            location: Some(Location {
                run_id: Some(run),
                ..location.clone()
            }),
            reason: None,
            name_result: Some(NameResult::Bound {
                name,
                agent_id: agent,
            }),
        };
        assert!(receipt_advances(&starting, &newer));
        let supervising_failed = Receipt {
            boot_id: id,
            operation_id: id,
            attempt: 1,
            phase: Phase::SupervisionFailed,
            location: Some(Location {
                run_id: Some(run),
                ..location
            }),
            reason: Some(Reason::Capacity),
            name_result: Some(NameResult::Pending { name: Some(name) }),
        };
        assert!(receipt_advances(&supervising_failed, &newer));
        newer.phase = Phase::Supervising;
        assert!(receipt_advances(&supervising_failed, &newer));
        newer.location.as_mut().unwrap().run_id = Some(Uuid::from_u128(4));
        assert!(!receipt_advances(&supervising_failed, &newer));
        newer.location.as_mut().unwrap().run_id = Some(run);
        newer.name_result = Some(NameResult::Bound {
            name: other,
            agent_id: agent,
        });
        assert!(!receipt_advances(&supervising_failed, &newer));
        newer.name_result = Some(NameResult::Bound {
            name,
            agent_id: agent,
        });
        for phase in [Phase::Ready, Phase::Rejected, Phase::Unknown] {
            let mut terminal = supervising_failed.clone();
            terminal.phase = phase;
            match phase {
                Phase::Ready => terminal.reason = None,
                Phase::Rejected => {
                    terminal.location = None;
                    terminal.reason = Some(Reason::Capacity);
                    terminal.name_result = Some(NameResult::Failed {
                        name: Some(name),
                        reason: NameReason::Capacity,
                    });
                }
                Phase::Unknown => terminal.reason = Some(Reason::OutcomeUnknown),
                _ => unreachable!(),
            }
            assert!(!receipt_advances(&terminal, &newer));
        }
        newer.attempt = 0;
        assert!(!receipt_advances(&supervising_failed, &newer));
    }
    #[test]
    fn correlated_continue_busy_releases_reconstructed_latch_only_for_wire_rejection() {
        let id = Uuid::from_u128(1);
        let operation = AddRequest {
            boot_id: id,
            operation_id: id,
            workspace_id: id,
            tab_id: id,
            anchor_pane_id: id,
            target_stamp: "a".repeat(64),
            name: "pane".into(),
            kind: graph_pane::Kind::Shell,
            agent_name: None,
            supervisor: None,
        };
        let receipt = Receipt {
            boot_id: id,
            operation_id: id,
            attempt: 1,
            phase: graph_pane::Phase::StartFailed,
            location: Some(graph_pane::Location {
                workspace_id: id,
                tab_id: id,
                pane_id: id,
                run_id: None,
            }),
            reason: Some(graph_pane::Reason::StartFailed),
            name_result: None,
        };
        for (reply, released) in [
            (json!({"id":20,"error":{"code":"busy"}}), true),
            (json!({"id":20,"error":{"code":"capacity"}}), true),
            (json!({"id":20,"error":{"code":"outcome_unknown"}}), false),
            (json!({"id":20,"result":{"malformed":true}}), false),
        ] {
            let mut requests = FormRequests::default();
            requests.tracked = Some((operation.clone(), Some(receipt.clone())));
            requests.uncertain_continue = Some(1);
            requests.pending.push(FormPending {
                id: 20,
                deadline: Some(Instant::now()),
                pane: true,
                mutation: true,
                update: false,
                request: None,
                continuation: Some(graph_pane::ContinueRequest {
                    boot_id: id,
                    operation_id: id,
                    expected_attempt: 1,
                }),
            });
            assert!(!requests.reply(19, &json!({"id":19,"error":{"code":"busy"}}).to_string()));
            assert_eq!(requests.uncertain_continue, Some(1));
            assert!(requests.reply(20, &reply.to_string()));
            assert_eq!(requests.uncertain_continue.is_none(), released);
        }
        let mut requests = FormRequests::default();
        requests.tracked = Some((operation, Some(receipt)));
        requests.uncertain_continue = Some(1);
        requests.pending.push(FormPending {
            id: 20,
            deadline: Some(Instant::now()),
            pane: true,
            mutation: true,
            update: false,
            request: None,
            continuation: Some(graph_pane::ContinueRequest {
                boot_id: id,
                operation_id: Uuid::from_u128(2),
                expected_attempt: 1,
            }),
        });
        assert!(requests.reply(20, &json!({"id":20,"error":{"code":"busy"}}).to_string()));
        assert_eq!(requests.uncertain_continue, Some(1));
    }
    #[test]
    fn name_progress_and_retry_keep_run_and_attempt_identity() {
        use graph_pane::{Location, NameReason, NameResult, Phase, Reason};
        let id = Uuid::from_u128(1);
        let name = sodashitsu_protocol::agent_names::AgentName::parse("claude-1").unwrap();
        let mut old = Receipt {
            boot_id: id,
            operation_id: id,
            attempt: 1,
            phase: Phase::SupervisionFailed,
            location: Some(Location {
                workspace_id: id,
                tab_id: id,
                pane_id: id,
                run_id: Some(id),
            }),
            reason: Some(Reason::Capacity),
            name_result: Some(NameResult::Pending { name: Some(name) }),
        };
        let mut next = old.clone();
        next.name_result = Some(NameResult::Bound {
            name,
            agent_id: Uuid::from_u128(2),
        });
        assert!(receipt_advances(&old, &next));
        assert!(!receipt_advances(&next, &old));
        old = next.clone();
        next.name_result = Some(NameResult::Failed {
            name: Some(name),
            reason: NameReason::Unobserved,
        });
        assert!(!receipt_advances(&old, &next));
        next = old.clone();
        next.attempt = 2;
        next.phase = Phase::Supervising;
        next.reason = None;
        assert!(receipt_advances(&old, &next));
        next.location.as_mut().unwrap().run_id = Some(Uuid::from_u128(3));
        assert!(!receipt_advances(&old, &next));
    }
}
impl TabConnection {
    pub(crate) async fn graph_form_request(
        &mut self,
        method: &'static str,
        params: Option<serde_json::Value>,
    ) -> Result<u32, Error> {
        if self.graph.forms.pending.len() >= 32 {
            return Err(Error::Transport);
        }
        let id = self.request_id()?;
        let pane = method.starts_with("graph_pane_");
        let mut request = json!({"id":id,"method":method});
        if let Some(params) = params {
            request["params"] = params;
        }
        if pane
            && serde_json::to_vec(&request)
                .map_err(|_| Error::Protocol)?
                .len()
                > 8 * 1024
        {
            return Err(Error::Protocol);
        }
        let continuation = if method == "graph_pane_continue" {
            let bytes = serde_json::to_vec(&request["params"]).map_err(|_| Error::Protocol)?;
            Some(graph_pane::decode::<graph_pane::ContinueRequest>(&bytes).ok_or(Error::Protocol)?)
        } else {
            None
        };
        let update = method == "graph_links_update";
        let mutation = update || method == "graph_pane_add" || method == "graph_pane_continue";
        self.graph.forms.pending.push(FormPending {
            id,
            deadline: None,
            pane,
            mutation,
            update,
            request: Some(request),
            continuation,
        });
        self.graph_progress().await?;
        Ok(id)
    }
    pub(crate) fn graph_form_cancel_unsent(&mut self, id: u32) {
        if let Some(index) = self
            .graph
            .forms
            .pending
            .iter()
            .position(|p| p.id == id && p.request.is_some())
        {
            self.graph.forms.pending.swap_remove(index);
        }
    }
    pub(crate) fn graph_tracked_operation(
        &self,
    ) -> Option<(AddRequest, Option<Receipt>, Option<u16>)> {
        self.graph
            .forms
            .tracked
            .clone()
            .map(|(operation, receipt)| (operation, receipt, self.graph.forms.uncertain_continue))
    }
    pub(crate) fn inherit_graph_operation(&mut self, previous: &Self) {
        // A Viewer keeps the same local endpoint and normal session. Never copy
        // across its remote-machine boundary or transfer socket request IDs.
        if self.local && previous.local {
            self.graph.forms.tracked = previous.graph.forms.tracked.clone();
            self.graph.forms.uncertain_continue = previous.graph.forms.uncertain_continue;
        }
    }
    pub(crate) fn graph_forget_finished_operation(&mut self) {
        if self
            .graph
            .forms
            .tracked
            .as_ref()
            .and_then(|(_, r)| r.as_ref())
            .is_some_and(|r| {
                r.settled()
                    && matches!(
                        r.phase,
                        graph_pane::Phase::Ready | graph_pane::Phase::Rejected
                    )
            })
        {
            self.graph.forms.tracked = None;
        }
    }
    pub(crate) fn graph_form_reply(&mut self) -> Option<FormReply> {
        self.graph.forms.results.pop_front()
    }
    pub(crate) async fn graph_watch(&mut self) -> Result<(), Error> {
        let id = self.request_id()?;
        let retired = std::mem::take(&mut self.graph.retired);
        let forms = std::mem::take(&mut self.graph.forms);
        self.graph = Channel {
            stale: true,
            watch_pending: Some(id),
            watch_deadline: Some(Instant::now() + REPLY_TIME),
            queued: true,
            retired,
            forms,
            ..Channel::default()
        };
        self.send(json!({"id":id,"method":"graph_settings_watch"}))
            .await
    }
    pub(crate) async fn graph_refresh(&mut self) -> Result<(), Error> {
        self.graph.queued = true;
        if self.graph_active
            && self.graph.watch.is_none()
            && self.graph.watch_pending.is_none()
            && self.graph.unwatch_pending.is_none()
        {
            let id = self.request_id()?;
            self.graph.watch_pending = Some(id);
            self.graph.watch_deadline = Some(Instant::now() + REPLY_TIME);
            self.send(json!({"id":id,"method":"graph_settings_watch"}))
                .await?;
        }
        self.graph_progress().await
    }
    pub(crate) async fn graph_progress(&mut self) -> Result<(), Error> {
        if self.graph.read_pending.is_none()
            && !self
                .graph
                .forms
                .pending
                .iter()
                .any(|p| p.deadline.is_some())
        {
            if let Some(pending) = self
                .graph
                .forms
                .pending
                .iter_mut()
                .find(|p| p.request.is_some())
            {
                let request = pending.request.take().ok_or(Error::Protocol)?;
                pending.deadline = Some(Instant::now() + Duration::from_secs(12));
                if request["method"] == "graph_pane_add" {
                    if let Ok(bytes) = serde_json::to_vec(&request["params"]) {
                        if let Some(operation) = graph_pane::decode::<AddRequest>(&bytes) {
                            self.graph.forms.tracked = Some((operation, None));
                            self.graph.forms.uncertain_continue = None;
                        }
                    }
                }
                if request["method"] == "graph_pane_continue" {
                    self.graph.forms.uncertain_continue = request["params"]["expected_attempt"]
                        .as_u64()
                        .and_then(|v| u16::try_from(v).ok());
                }
                self.send(request).await?;
                return Ok(());
            }
        }
        if self.graph_active
            && self.graph.watch.is_some()
            && self.graph.read_pending.is_none()
            && !self
                .graph
                .forms
                .pending
                .iter()
                .any(|p| p.deadline.is_some() || p.request.is_some())
            && self.graph.queued
        {
            let id = self.request_id()?;
            self.graph.queued = false;
            self.graph.read_pending = Some(id);
            self.graph.read_started = Some(Instant::now());
            self.graph.read_generation = self.graph.generation;
            self.graph.deadline = Some(Instant::now() + REPLY_TIME);
            self.send(json!({"id":id,"method":"graph_screen_read"}))
                .await?;
        }
        Ok(())
    }
    pub(crate) async fn graph_unwatch(&mut self) -> Result<(), Error> {
        if let Some(subscription) = self.graph.watch.take() {
            let id = self.request_id()?;
            self.graph.unwatch_pending = Some(id);
            self.graph.unwatch_deadline = Some(Instant::now() + REPLY_TIME);
            self.send(json!({"id":id,"method":"graph_settings_unwatch","params":{"subscription_id":subscription}})).await?;
        }
        Ok(())
    }
    pub(crate) fn graph_channel(&self) -> &Channel {
        &self.graph
    }
    pub(crate) fn graph_deadline(&self) -> Option<Instant> {
        [
            self.graph.deadline,
            self.graph.watch_deadline,
            self.graph.unwatch_deadline,
            self.graph.forms.deadline(),
            self.graph.screen_started.and_then(|started| {
                self.graph.screen.as_ref().and_then(|screen| {
                    screen
                        .panes
                        .iter()
                        .filter_map(|pane| {
                            pane.named_agent
                                .map(|a| started + Duration::from_millis(u64::from(a.fresh_for_ms)))
                        })
                        .min()
                })
            }),
        ]
        .into_iter()
        .flatten()
        .min()
    }
    pub(crate) fn graph_expire(&mut self) -> Result<(), Error> {
        let now = Instant::now();
        self.graph.forms.expire(now);
        self.graph.expire_names(now);
        if self.graph.unwatch_failed {
            return Err(Error::Transport);
        }
        // A lost watch/unwatch reply leaves its subscription ownership unknown.
        if self.graph.watch_deadline.is_some_and(|d| now >= d)
            || self.graph.unwatch_deadline.is_some_and(|d| now >= d)
        {
            return Err(Error::Transport);
        }
        if self.graph.deadline.is_some_and(|d| now >= d) {
            if self.graph.retired.len() >= 64 {
                return Err(Error::Transport);
            }
            if let Some(id) = self.graph.read_pending.take() {
                self.graph.retired.push(id);
            }
            self.graph.deadline = None;
            self.graph.stale = true;
        }
        Ok(())
    }
}
