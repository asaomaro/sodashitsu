use super::*;

const SOURCE: Actor = Actor {
    run_id: Uuid::from_u128(10),
    agent_id: Uuid::from_u128(11),
};
const DEST: Actor = Actor {
    run_id: Uuid::from_u128(12),
    agent_id: Uuid::from_u128(13),
};

fn link(rule: Rule) -> Link {
    Link {
        id: Uuid::from_u128(1),
        from: super::super::Endpoint::Local(Uuid::from_u128(2)),
        to: super::super::Endpoint::Local(Uuid::from_u128(3)),
        rule,
        limit: 10,
        paused: false,
        usage: Default::default(),
    }
}

fn rule(on: Transition, when_busy: Busy) -> Rule {
    Rule::Trigger {
        on,
        when_busy,
        prompt: "次の作業を続けてください".into(),
        output_lines: None,
    }
}

fn settings(on: Transition, busy: Busy) -> Settings {
    TriggerLink::new(&link(rule(on, busy)), false)
        .unwrap()
        .settings(0)
}

fn source(completed: u64, approval: Option<u64>) -> Source {
    Source {
        actor: SOURCE,
        completed,
        approval,
    }
}

fn target(state: TargetState) -> Target {
    Target { actor: DEST, state }
}

fn observe_source(
    state: &mut Trigger,
    at: Instant,
    seq: u64,
    round: Option<u64>,
) -> Option<Decision> {
    state.observe(Event::Source(Some(source(seq, round))), at)
}

fn observe_target(state: &mut Trigger, at: Instant, phase: TargetState) -> Option<Decision> {
    state.observe(Event::Target(Some(target(phase))), at)
}

fn expected(settings: Settings, cause: Cause) -> Candidate {
    Candidate {
        link: settings.link,
        source: SOURCE,
        target: DEST,
        cause,
        action: settings.action,
    }
}

#[test]
fn completion_baseline_never_rewinds_or_replays_on_first_or_replacement() {
    let at = Instant::now();
    let conf = settings(Transition::Done, Busy::Wait);
    let mut state = Trigger::new(conf, at, None, Some(target(TargetState::Idle)));
    for seq in [5, 4, 5, 3] {
        assert_eq!(observe_source(&mut state, at, seq, None), None);
    }
    assert_eq!(
        observe_source(&mut state, at, 6, None),
        Some(Decision::Prepare(expected(conf, Cause::Completed(6))))
    );
    assert_eq!(observe_source(&mut state, at, 6, None), None);
    let replacement = Actor {
        run_id: Uuid::from_u128(14),
        ..SOURCE
    };
    assert_eq!(
        state.observe(
            Event::Source(Some(Source {
                actor: replacement,
                ..source(17, None)
            })),
            at
        ),
        None
    );
    let next = Candidate {
        source: replacement,
        ..expected(conf, Cause::Completed(18))
    };
    assert_eq!(
        state.observe(
            Event::Source(Some(Source {
                actor: replacement,
                ..source(18, None)
            })),
            at
        ),
        Some(Decision::Prepare(next))
    );
}

#[test]
fn temporary_source_disappearance_with_same_identity_does_not_rearm_old_completion() {
    let at = Instant::now();
    let conf = settings(Transition::Done, Busy::Wait);
    let mut state = Trigger::new(
        conf,
        at,
        Some(source(5, None)),
        Some(target(TargetState::Working)),
    );
    assert_eq!(
        observe_source(&mut state, at, 6, None),
        Some(Decision::Waiting(expected(conf, Cause::Completed(6))))
    );
    assert_eq!(
        state.observe(Event::Source(None), at),
        Some(Decision::Skipped(Reason::SourceChanged))
    );
    assert_eq!(observe_source(&mut state, at, 3, None), None);
    assert_eq!(observe_source(&mut state, at, 6, None), None);
    assert_eq!(observe_target(&mut state, at, TargetState::Idle), None);
    assert_eq!(
        observe_source(&mut state, at, 7, None),
        Some(Decision::Prepare(expected(conf, Cause::Completed(7))))
    );
}

#[test]
fn approval_has_a_full_one_second_hold_and_initial_round_is_a_baseline() {
    let at = Instant::now();
    let conf = settings(Transition::Blocked, Busy::Wait);
    let mut state = Trigger::new(
        conf,
        at,
        Some(source(60, Some(4))),
        Some(target(TargetState::Idle)),
    );
    assert_eq!(state.approval_deadline(), None);
    assert_eq!(state.observe(Event::Tick, at + APPROVAL_HOLD), None);
    assert_eq!(
        observe_source(&mut state, at + APPROVAL_HOLD, 60, None),
        None
    );
    let began = at + Duration::from_secs(2);
    let ready = began + APPROVAL_HOLD;
    assert_eq!(observe_source(&mut state, began, 60, Some(5)), None);
    assert_eq!(state.approval_deadline(), Some(ready));
    assert_eq!(
        state.observe(Event::Tick, ready - Duration::from_millis(1)),
        None
    );
    assert_eq!(
        state.observe(Event::Tick, ready),
        Some(Decision::Prepare(expected(conf, Cause::Approval(5))))
    );
    assert_eq!(state.observe(Event::Tick, ready + APPROVAL_HOLD), None);
    assert_eq!(state.approval_deadline(), None);
}

#[test]
fn approval_new_round_retires_old_wait_and_a_resolved_round_cannot_be_rearmed() {
    let at = Instant::now();
    let conf = settings(Transition::Blocked, Busy::Wait);
    let mut state = Trigger::new(
        conf,
        at,
        Some(source(1, None)),
        Some(target(TargetState::Unknown)),
    );
    assert_eq!(observe_source(&mut state, at, 1, Some(8)), None);
    assert_eq!(
        state.observe(Event::Tick, at + APPROVAL_HOLD),
        Some(Decision::Waiting(expected(conf, Cause::Approval(8))))
    );
    let new_round = at + Duration::from_secs(3);
    assert_eq!(
        observe_source(&mut state, new_round, 2, Some(9)),
        Some(Decision::Skipped(Reason::ApprovalResolved))
    );
    assert_eq!(
        observe_target(&mut state, new_round, TargetState::Idle),
        None
    );
    assert_eq!(observe_source(&mut state, new_round, 2, Some(7)), None);
    assert_eq!(
        state.observe(Event::Tick, new_round + APPROVAL_HOLD),
        Some(Decision::Prepare(expected(conf, Cause::Approval(9))))
    );
    assert_eq!(
        observe_source(&mut state, new_round + APPROVAL_HOLD, 2, None),
        None
    );
    assert_eq!(
        observe_source(&mut state, new_round + APPROVAL_HOLD, 2, Some(9)),
        None
    );
    assert_eq!(
        state.observe(Event::Tick, new_round + 2 * APPROVAL_HOLD),
        None
    );
}

#[test]
fn approval_correction_for_older_clock_does_not_clear_current_round() {
    let at = Instant::now();
    let conf = settings(Transition::Blocked, Busy::Wait);
    let mut state = Trigger::new(
        conf,
        at,
        Some(source(0, None)),
        Some(target(TargetState::Idle)),
    );
    let newer = at + Duration::from_secs(5);
    assert_eq!(observe_source(&mut state, newer, 1, Some(2)), None);
    assert_eq!(observe_source(&mut state, at, 0, None), None);
    assert_eq!(
        state.observe(Event::Tick, newer + APPROVAL_HOLD),
        Some(Decision::Prepare(expected(conf, Cause::Approval(2))))
    );
}

#[test]
fn approval_notification_and_delegation_hold_working_target_and_keep_action() {
    let at = Instant::now();
    for (mode, action) in [
        (ApprovalMode::Notify, Action::ApprovalNotice),
        (ApprovalMode::Delegate, Action::ApprovalDelegation),
    ] {
        let link = link(Rule::Approval {
            mode,
            output_lines: 40,
        });
        let conf = TriggerLink::new(&link, false).unwrap().settings(0);
        let mut state = Trigger::new(
            conf,
            at,
            Some(source(0, None)),
            Some(target(TargetState::Working)),
        );
        let ready = at + APPROVAL_HOLD;
        let candidate = Candidate {
            action,
            ..expected(conf, Cause::Approval(1))
        };
        observe_source(&mut state, at, 0, Some(1));
        assert_eq!(
            state.observe(Event::Tick, ready),
            Some(Decision::Waiting(candidate))
        );
        assert_eq!(
            observe_target(&mut state, ready, TargetState::Idle),
            Some(Decision::Prepare(candidate))
        );
    }
}

#[test]
fn busy_wait_is_replaced_and_same_target_blocking_keeps_the_original_deadline() {
    let at = Instant::now();
    let conf = settings(Transition::Done, Busy::Wait);
    let mut state = Trigger::new(
        conf,
        at,
        Some(source(0, None)),
        Some(target(TargetState::Working)),
    );
    assert_eq!(
        observe_source(&mut state, at, 1, None),
        Some(Decision::Waiting(expected(conf, Cause::Completed(1))))
    );
    let last = at + Duration::from_secs(5);
    let second = expected(conf, Cause::Completed(2));
    assert_eq!(
        observe_source(&mut state, last, 2, None),
        Some(Decision::Waiting(second))
    );
    assert_eq!(
        observe_target(&mut state, at + WAIT_LIMIT, TargetState::Blocked),
        None
    );
    assert_eq!(state.waiting_deadline(), Some(last + WAIT_LIMIT));
    assert_eq!(
        observe_target(
            &mut state,
            last + WAIT_LIMIT - Duration::from_millis(1),
            TargetState::Idle
        ),
        Some(Decision::Prepare(second))
    );
    assert_eq!(state.waiting_deadline(), None);
}

#[test]
fn exactly_expired_target_cannot_release_waiting() {
    let at = Instant::now();
    let conf = settings(Transition::Done, Busy::Wait);
    let mut state = Trigger::new(
        conf,
        at,
        Some(source(0, None)),
        Some(target(TargetState::Working)),
    );
    observe_source(&mut state, at, 1, None);
    assert_eq!(
        observe_target(&mut state, at + WAIT_LIMIT, TargetState::Idle),
        Some(Decision::Skipped(Reason::BusyTimeout))
    );
    assert_eq!(state.observe(Event::Tick, at + WAIT_LIMIT), None);
}

#[test]
fn firing_ignores_absent_initially_blocked_and_skip_busy_targets() {
    let at = Instant::now();
    let conf = settings(Transition::Done, Busy::Skip);
    for (candidate, reason) in [
        (None, Reason::TargetAbsent),
        (Some(target(TargetState::Blocked)), Reason::TargetBlocked),
        (Some(target(TargetState::Working)), Reason::TargetBusy),
        (Some(target(TargetState::Unknown)), Reason::TargetBusy),
    ] {
        let mut state = Trigger::new(conf, at, Some(source(0, None)), candidate);
        assert_eq!(
            observe_source(&mut state, at, 1, None),
            Some(Decision::Skipped(reason))
        );
        assert_eq!(state.waiting_deadline(), None);
    }
}

#[test]
fn waiting_cannot_retarget_a_new_actor_or_absent_endpoint() {
    let at = Instant::now();
    let conf = settings(Transition::Done, Busy::Wait);
    let next_actor = Actor {
        agent_id: Uuid::from_u128(15),
        ..DEST
    };
    for (new_target, reason) in [
        (None, Reason::TargetAbsent),
        (
            Some(Target {
                actor: next_actor,
                state: TargetState::Idle,
            }),
            Reason::TargetChanged,
        ),
    ] {
        let mut state = Trigger::new(
            conf,
            at,
            Some(source(0, None)),
            Some(target(TargetState::Working)),
        );
        observe_source(&mut state, at, 1, None);
        assert_eq!(
            state.observe(Event::Target(new_target), at),
            Some(Decision::Skipped(reason))
        );
        assert_eq!(observe_target(&mut state, at, TargetState::Idle), None);
    }
}

#[test]
fn committed_pause_or_exhausted_limit_retires_waiting_without_replay() {
    let at = Instant::now();
    let mut link = link(rule(Transition::Done, Busy::Wait));
    let normal = TriggerLink::new(&link, false).unwrap().settings(9);
    let exhausted = TriggerLink::new(&link, false).unwrap().settings(10);
    link.paused = true;
    for (conf, reason) in [
        (exhausted, Reason::LimitReached),
        (
            TriggerLink::new(&link, true).unwrap().settings(12),
            Reason::GraphPaused,
        ),
        (
            TriggerLink::new(&link, false).unwrap().settings(9),
            Reason::LinkPaused,
        ),
    ] {
        let mut state = Trigger::new(
            normal,
            at,
            Some(source(0, None)),
            Some(target(TargetState::Working)),
        );
        observe_source(&mut state, at, 1, None);
        assert_eq!(
            state.configure(conf, at),
            Ok(Some(Decision::Skipped(reason)))
        );
        assert_eq!(
            observe_source(&mut state, at, 2, None),
            Some(Decision::Skipped(reason))
        );
        assert_eq!(state.configure(normal, at), Ok(None));
        assert_eq!(observe_target(&mut state, at, TargetState::Idle), None);
        assert_eq!(observe_source(&mut state, at, 2, None), None);
    }
}

#[test]
fn switching_to_approval_treats_current_round_as_baseline_and_disallows_other_link_settings() {
    let at = Instant::now();
    let old = settings(Transition::Done, Busy::Wait);
    let changed = settings(Transition::Blocked, Busy::Wait);
    let mut state = Trigger::new(
        old,
        at,
        Some(source(0, None)),
        Some(target(TargetState::Working)),
    );
    observe_source(&mut state, at, 1, Some(31));
    assert_eq!(
        state.configure(changed, at),
        Ok(Some(Decision::Skipped(Reason::PolicyChanged)))
    );
    let other = Settings {
        link: LinkIdentity {
            id: Uuid::from_u128(4),
            ..changed.link
        },
        ..changed
    };
    assert_eq!(state.configure(other, at), Err(Error::Invalid));
    assert_eq!(state.observe(Event::Tick, at + APPROVAL_HOLD), None);
    assert_eq!(
        observe_target(&mut state, at + APPROVAL_HOLD, TargetState::Idle),
        None
    );
}

#[test]
fn a_new_completion_during_target_approval_does_not_send_the_old_wait() {
    let at = Instant::now();
    let conf = settings(Transition::Done, Busy::Wait);
    let mut state = Trigger::new(
        conf,
        at,
        Some(source(0, None)),
        Some(target(TargetState::Working)),
    );
    assert!(matches!(
        observe_source(&mut state, at, 1, None),
        Some(Decision::Waiting(_))
    ));
    assert_eq!(observe_target(&mut state, at, TargetState::Blocked), None);
    assert_eq!(state.waiting_deadline(), Some(at + WAIT_LIMIT));
    assert_eq!(
        observe_source(&mut state, at, 2, None),
        Some(Decision::Skipped(Reason::TargetBlocked))
    );
    assert_eq!(state.waiting_deadline(), None);
    assert_eq!(observe_target(&mut state, at, TargetState::Idle), None);
}

#[test]
fn target_observation_at_the_hold_boundary_uses_the_arriving_state_once() {
    let at = Instant::now();
    let conf = settings(Transition::Blocked, Busy::Wait);
    let mut state = Trigger::new(
        conf,
        at,
        Some(source(0, None)),
        Some(target(TargetState::Working)),
    );
    assert_eq!(observe_source(&mut state, at, 0, Some(1)), None);
    assert_eq!(
        observe_target(&mut state, at + APPROVAL_HOLD, TargetState::Idle),
        Some(Decision::Prepare(expected(conf, Cause::Approval(1))))
    );
    assert_eq!(state.observe(Event::Tick, at + APPROVAL_HOLD), None);
}

#[test]
fn closure_reports_a_cancelled_wait_without_leaving_a_live_state() {
    let at = Instant::now();
    let conf = settings(Transition::Done, Busy::Wait);
    let mut state = Trigger::new(
        conf,
        at,
        Some(source(0, None)),
        Some(target(TargetState::Working)),
    );
    observe_source(&mut state, at, 1, None);
    assert_eq!(state.cancel(), Some(Decision::Skipped(Reason::Cancelled)));
    let conf = settings(Transition::Blocked, Busy::Wait);
    let mut state = Trigger::new(
        conf,
        at,
        Some(source(0, None)),
        Some(target(TargetState::Working)),
    );
    observe_source(&mut state, at, 0, Some(1));
    assert_eq!(state.approval_deadline(), Some(at + APPROVAL_HOLD));
    assert_eq!(state.cancel(), None);
}

#[test]
fn machine_loss_cancels_wait_and_reappearance_uses_fresh_baseline() {
    let at = Instant::now();
    let conf = settings(Transition::Done, Busy::Wait);
    let mut state = Trigger::new(
        conf,
        at,
        Some(source(5, None)),
        Some(target(TargetState::Working)),
    );
    assert_eq!(
        observe_source(&mut state, at, 6, None),
        Some(Decision::Waiting(expected(conf, Cause::Completed(6))))
    );
    assert_eq!(
        state.machine_unavailable(),
        Some(Decision::Skipped(Reason::MachineUnavailable))
    );
    assert_eq!(state.machine_unavailable(), None);
    assert_eq!(state.waiting_deadline(), None);
    assert_eq!(observe_source(&mut state, at, 9, None), None);
    assert_eq!(observe_target(&mut state, at, TargetState::Idle), None);
    assert_eq!(observe_source(&mut state, at, 9, None), None);
    assert_eq!(
        observe_source(&mut state, at, 10, None),
        Some(Decision::Prepare(expected(conf, Cause::Completed(10))))
    );
}

#[test]
fn machine_loss_discards_approval_hold_and_baselines_current_round() {
    let at = Instant::now();
    let conf = settings(Transition::Blocked, Busy::Wait);
    let mut state = Trigger::new(
        conf,
        at,
        Some(source(0, None)),
        Some(target(TargetState::Idle)),
    );
    assert_eq!(observe_source(&mut state, at, 0, Some(1)), None);
    assert!(state.approval_deadline().is_some());
    assert_eq!(state.machine_unavailable(), None);
    assert_eq!(state.approval_deadline(), None);
    assert_eq!(observe_target(&mut state, at, TargetState::Idle), None);
    assert_eq!(observe_source(&mut state, at, 0, Some(1)), None);
    assert_eq!(state.observe(Event::Tick, at + APPROVAL_HOLD), None);
}
