use super::*;
use crate::Kind;

const RUN: Uuid = Uuid::from_u128(1);
const FIRST: Uuid = Uuid::from_u128(2);
const SECOND: Uuid = Uuid::from_u128(3);

fn evidence(id: Uuid, evidence: Evidence) -> Agent {
    Agent::new(id, Kind::Codex, evidence).unwrap()
}

fn record(timeline: &mut Timeline, at: Instant, screen: Evidence) -> GraphState {
    timeline.record(RUN, evidence(FIRST, screen), at);
    timeline.snapshot(at).unwrap()
}

#[test]
fn startup_edge_uses_only_the_first_accepted_observation() {
    let start = Instant::now();
    let mut timeline = Timeline::default();
    assert_eq!(timeline.snapshot(start), None);
    let first = record(&mut timeline, start, Evidence::ScreenIdle);
    assert_eq!((first.evidence, first.completed), (Evidence::None, 0));
    let at = start + STARTUP_GRACE;
    let just_before = record(
        &mut timeline,
        at - Duration::from_millis(1),
        Evidence::ScreenWorking,
    );
    assert_eq!(just_before.evidence, Evidence::None);
    let first_ready = record(&mut timeline, at, Evidence::ScreenIdle);
    assert_eq!(
        (first_ready.evidence, first_ready.completed),
        (Evidence::ScreenIdle, 0)
    );
    record(
        &mut timeline,
        at + Duration::from_millis(1),
        Evidence::ScreenWorking,
    );
    let done = record(
        &mut timeline,
        at + Duration::from_millis(2),
        Evidence::ScreenIdle,
    );
    assert_eq!(
        (done.run_id, done.agent_id, done.completed),
        (RUN, FIRST, 1)
    );
}

#[test]
fn working_idle_counts_but_ambiguous_blocked_and_repeated_idle_do_not() {
    let start = Instant::now();
    let mut timeline = Timeline::default();
    record(&mut timeline, start, Evidence::ScreenIdle);
    let states = [
        (Evidence::ScreenWorking, 0),
        (Evidence::None, 0),
        (Evidence::ScreenIdle, 0),
        (Evidence::ScreenWorking, 0),
        (Evidence::ScreenBlocked, 0),
        (Evidence::ScreenIdle, 0),
        (Evidence::ScreenWorking, 0),
        (Evidence::ScreenIdle, 1),
        (Evidence::ScreenIdle, 1),
        (Evidence::ScreenWorking, 1),
        (Evidence::ScreenIdle, 2),
    ];
    for (i, (screen, count)) in states.into_iter().enumerate() {
        let captured = start + STARTUP_GRACE + Duration::from_millis(i as u64);
        assert_eq!(record(&mut timeline, captured, screen).completed, count);
    }
}

#[test]
fn first_blocked_is_baseline_and_uncertainty_hides_but_does_not_increment_round() {
    let start = Instant::now();
    let mut timeline = Timeline::default();
    record(&mut timeline, start, Evidence::ScreenBlocked);
    let states = [
        (Evidence::ScreenBlocked, None),
        (Evidence::None, None),
        (Evidence::ScreenBlocked, None),
        (Evidence::ScreenWorking, None),
        (Evidence::ScreenBlocked, Some(1)),
        (Evidence::ScreenBlocked, Some(1)),
        (Evidence::None, None),
        (Evidence::ScreenBlocked, Some(1)),
        (Evidence::ScreenIdle, None),
        (Evidence::ScreenBlocked, Some(2)),
    ];
    for (i, (screen, round)) in states.into_iter().enumerate() {
        let captured = start + STARTUP_GRACE + Duration::from_millis(i as u64);
        assert_eq!(
            record(&mut timeline, captured, screen).approval_round,
            round
        );
    }
}

#[test]
fn equal_and_older_capture_times_cannot_rewind_the_current_transition() {
    let start = Instant::now();
    let mut timeline = Timeline::default();
    record(&mut timeline, start, Evidence::ScreenIdle);
    let at = start + STARTUP_GRACE;
    record(&mut timeline, at, Evidence::ScreenWorking);
    let at = at + Duration::from_millis(100);
    let current = record(&mut timeline, at, Evidence::ScreenIdle);
    timeline.record(RUN, evidence(FIRST, Evidence::ScreenWorking), at);
    timeline.record(
        RUN,
        evidence(SECOND, Evidence::ScreenBlocked),
        at - Duration::from_millis(1),
    );
    assert_eq!(timeline.snapshot(at), Some(current));
    assert_eq!(timeline.snapshot(at - Duration::from_millis(1)), None);
    assert_eq!(
        record(
            &mut timeline,
            at + Duration::from_millis(1),
            Evidence::ScreenIdle
        )
        .completed,
        1
    );
}

#[test]
fn last_confirmed_sample_owns_the_exact_expiry_and_no_completion_crosses_the_gap() {
    let start = Instant::now();
    let mut timeline = Timeline::default();
    record(&mut timeline, start, Evidence::ScreenIdle);
    let seen = start + STARTUP_GRACE;
    let working = record(&mut timeline, seen, Evidence::ScreenWorking);
    let before = seen + FRESHNESS - Duration::from_millis(1);
    let expired = seen + FRESHNESS;
    assert_eq!(timeline.snapshot(before), Some(working));
    assert_eq!(timeline.snapshot(expired), None);
    timeline.expire(before);
    assert_eq!(timeline.snapshot(before), Some(working));
    timeline.expire(expired);
    let new = record(&mut timeline, expired, Evidence::ScreenIdle);
    assert_eq!((new.evidence, new.completed), (Evidence::None, 0));
    assert_eq!(
        record(&mut timeline, expired + STARTUP_GRACE, Evidence::ScreenIdle).completed,
        0
    );
}

#[test]
fn an_actor_change_or_teardown_starts_with_no_old_work_or_approval() {
    let start = Instant::now();
    let mut timeline = Timeline::default();
    record(&mut timeline, start, Evidence::ScreenIdle);
    let at = start + STARTUP_GRACE;
    record(&mut timeline, at, Evidence::ScreenWorking);
    let old = record(
        &mut timeline,
        at + Duration::from_millis(1),
        Evidence::ScreenBlocked,
    );
    assert_eq!(old.approval_round, Some(1));
    let switched_at = at + Duration::from_millis(2);
    timeline.record(RUN, evidence(SECOND, Evidence::ScreenBlocked), switched_at);
    let new = timeline.snapshot(switched_at).unwrap();
    assert_eq!(new.agent_id, SECOND);
    assert_eq!(
        (new.completed, new.approval_round, new.evidence),
        (0, None, Evidence::None)
    );
    timeline.clear();
    assert_eq!(timeline.snapshot(switched_at), None);
}

#[test]
fn expiry_retains_capture_and_ordinal_watermarks_for_the_same_actor() {
    let start = Instant::now();
    let mut timeline = Timeline::default();
    record(&mut timeline, start, Evidence::ScreenIdle);
    let warm = start + STARTUP_GRACE;
    record(&mut timeline, warm, Evidence::ScreenWorking);
    record(
        &mut timeline,
        warm + Duration::from_millis(1),
        Evidence::ScreenIdle,
    );
    let captured = warm + Duration::from_millis(2);
    let old = record(&mut timeline, captured, Evidence::ScreenBlocked);
    assert_eq!((old.completed, old.approval_round), (1, Some(1)));

    let expiry = captured + FRESHNESS;
    timeline.expire(expiry);
    timeline.record(RUN, evidence(FIRST, Evidence::ScreenIdle), captured);
    assert_eq!(timeline.snapshot(expiry), None);

    let baseline = record(&mut timeline, expiry, Evidence::ScreenBlocked);
    assert_eq!((baseline.completed, baseline.approval_round), (1, None));
    let warm = expiry + STARTUP_GRACE;
    assert_eq!(
        record(&mut timeline, warm, Evidence::ScreenBlocked).approval_round,
        None
    );
    record(
        &mut timeline,
        warm + Duration::from_millis(1),
        Evidence::ScreenIdle,
    );
    let next = record(
        &mut timeline,
        warm + Duration::from_millis(2),
        Evidence::ScreenBlocked,
    );
    assert_eq!((next.completed, next.approval_round), (1, Some(2)));
}
