use serde_json::{Value, json};
use sodashitsu_domain::graph_links::{
    Document, Endpoint, Error, Patch,
    trigger::{
        APPROVAL_HOLD, Action, Actor, Cause, Decision, Event, Reason, Source, Target, TargetState,
        Trigger, WAIT_LIMIT,
    },
};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};
use uuid::Uuid;

const SOURCE_PANE: Uuid = Uuid::from_u128(0x11);
const TARGET_PANE: Uuid = Uuid::from_u128(0x12);
const OTHER_PANE: Uuid = Uuid::from_u128(0x13);
const TRIGGER: Uuid = Uuid::from_u128(0x21);
const APPROVAL: Uuid = Uuid::from_u128(0x22);
const SUPERVISE: Uuid = Uuid::from_u128(0x23);

const SOURCE: Actor = Actor {
    run_id: Uuid::from_u128(0x31),
    agent_id: Uuid::from_u128(0x41),
};
const TARGET: Actor = Actor {
    run_id: Uuid::from_u128(0x32),
    agent_id: Uuid::from_u128(0x42),
};

fn document(rule: Value, proxy: &str) -> Document {
    Document::parse(&serde_json::to_vec(&json!({
        "schema_version": 1, "revision": 6, "paused": false,
        "links": [
            { "id": TRIGGER, "from": SOURCE_PANE, "to": TARGET_PANE, "limit": 3, "paused": false, "rule": rule },
            { "id": APPROVAL, "from": SOURCE_PANE, "to": TARGET_PANE, "limit": 4, "paused": false,
              "rule": { "kind": "approval", "mode": proxy, "output_lines": 40 } },
            { "id": SUPERVISE, "from": TARGET_PANE, "to": OTHER_PANE, "limit": 10, "paused": false,
              "rule": { "kind": "supervise" } }
        ]
    })).unwrap()).unwrap()
}

fn done(prompt: &str, lines: Option<u16>) -> Value {
    json!({ "kind": "trigger", "on": "done", "prompt": prompt, "output_lines": lines, "when_busy": "wait" })
}

fn source(completed: u64, approval: Option<u64>) -> Source {
    Source {
        actor: SOURCE,
        completed,
        approval,
    }
}

fn target(state: TargetState) -> Target {
    Target {
        actor: TARGET,
        state,
    }
}

#[test]
fn current_document_rule_binds_a_completion_candidate_and_formats_its_output() {
    let terminals = HashSet::from([SOURCE_PANE, TARGET_PANE, OTHER_PANE]);
    let doc = document(done("確認 {output} / {output}", Some(2)), "notify");
    let view = doc.view(&terminals);
    assert_eq!(view.triggers().count(), 2);
    let link = view
        .triggers()
        .find(|link| link.identity().id == TRIGGER)
        .unwrap();
    assert_eq!(link.identity().from, Endpoint::Local(SOURCE_PANE));
    assert_eq!(link.identity().to, Endpoint::Local(TARGET_PANE));

    let time = Instant::now();
    let mut state = Trigger::new(
        link.settings(0),
        time,
        Some(source(4, None)),
        Some(target(TargetState::Working)),
    );
    assert_eq!(
        state.observe(Event::Source(Some(source(3, None))), time),
        None
    );
    assert_eq!(
        state.observe(Event::Source(Some(source(4, None))), time),
        None
    );
    let Some(Decision::Waiting(candidate)) =
        state.observe(Event::Source(Some(source(5, None))), time)
    else {
        panic!("the saved wait policy did not keep the fresh completion");
    };
    assert_eq!(candidate.link, link.identity());
    assert_eq!((candidate.source, candidate.target), (SOURCE, TARGET));
    assert_eq!(
        (candidate.cause, candidate.action),
        (Cause::Completed(5), Action::Trigger)
    );
    assert_eq!(state.waiting_deadline(), Some(time + WAIT_LIMIT));
    assert_eq!(
        state.observe(
            Event::Target(Some(target(TargetState::Idle))),
            time + Duration::from_secs(1)
        ),
        Some(Decision::Prepare(candidate))
    );
    let message = link
        .trigger_text(
            &["earlier data", "\x1b[31m最初\x1b[0m", "最後\u{202e}🧪"],
            96,
        )
        .unwrap();
    let expected = "確認 最初\n最後🧪 / 最初\n最後🧪";
    assert_eq!(message.as_bytes(), expected.as_bytes());
    assert!(message.len() < 96);
    assert!(
        doc.view(&HashSet::from([SOURCE_PANE, OTHER_PANE]))
            .triggers()
            .next()
            .is_none()
    );
}

#[test]
fn persisted_proxy_kind_waits_for_a_fresh_round_then_rejects_a_replacement_target() {
    let terminals = HashSet::from([SOURCE_PANE, TARGET_PANE, OTHER_PANE]);
    for (mode, expected) in [
        ("notify", Action::ApprovalNotice),
        ("delegate", Action::ApprovalDelegation),
    ] {
        let doc = document(done("本文", None), mode);
        let view = doc.view(&terminals);
        let link = view
            .triggers()
            .find(|link| link.identity().id == APPROVAL)
            .unwrap();
        let time = Instant::now();
        let mut state = Trigger::new(
            link.settings(0),
            time,
            Some(source(0, Some(9))),
            Some(target(TargetState::Unknown)),
        );
        assert_eq!(state.observe(Event::Tick, time + APPROVAL_HOLD), None);
        let begin = time + 2 * APPROVAL_HOLD;
        assert_eq!(
            state.observe(Event::Source(Some(source(0, Some(10)))), begin),
            None
        );
        let due = begin + APPROVAL_HOLD;
        let Some(Decision::Waiting(candidate)) = state.observe(Event::Tick, due) else {
            panic!("the new persisted proxy rule did not enter waiting");
        };
        assert_eq!(
            (candidate.action, candidate.cause),
            (expected, Cause::Approval(10))
        );
        assert_eq!(state.waiting_deadline(), Some(due + WAIT_LIMIT));
        let new_run = Actor {
            run_id: Uuid::from_u128(0x37),
            ..TARGET
        };
        assert_eq!(
            state.observe(
                Event::Target(Some(Target {
                    actor: new_run,
                    state: TargetState::Idle
                })),
                due
            ),
            Some(Decision::Skipped(Reason::TargetChanged))
        );
        assert_eq!(state.observe(Event::Tick, due + WAIT_LIMIT), None);
    }
}

#[test]
fn committed_pause_mutation_and_count_limit_stop_a_wait_from_the_loaded_rule() {
    let terminals = HashSet::from([SOURCE_PANE, TARGET_PANE, OTHER_PANE]);
    let doc = document(done("{output}", Some(1)), "notify");
    let view = doc.view(&terminals);
    let link = view.triggers().next().unwrap();
    let time = Instant::now();
    let mut state = Trigger::new(
        link.settings(2),
        time,
        Some(source(0, None)),
        Some(target(TargetState::Working)),
    );
    assert!(matches!(
        state.observe(Event::Source(Some(source(1, None))), time),
        Some(Decision::Waiting(_))
    ));
    assert_eq!(link.trigger_text(&["\x1b[0m"], 128), Err(Error::Invalid));

    let patch: Patch = serde_json::from_slice(
        br#"{"base_revision":6,"operations":[{"op":"pause_all","paused":true}]}"#,
    )
    .unwrap();
    let (updated, bytes) = doc.apply(patch, &terminals).unwrap();
    let rebuilt = Document::parse(&bytes).unwrap();
    assert_eq!(updated, rebuilt);
    let changed_view = rebuilt.view(&terminals);
    let changed = changed_view.triggers().next().unwrap();
    assert_eq!(
        state.configure(changed.settings(2), time),
        Ok(Some(Decision::Skipped(Reason::GraphPaused)))
    );
    assert_eq!(
        state.observe(Event::Target(Some(target(TargetState::Idle))), time),
        None
    );
    assert_eq!(state.configure(link.settings(3), time), Ok(None));
    assert_eq!(
        state.observe(Event::Source(Some(source(2, None))), time),
        Some(Decision::Skipped(Reason::LimitReached))
    );
}
