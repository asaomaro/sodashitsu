use super::*;
use crate::Trigger;
use uuid::Uuid;

fn id(sequence: u128) -> Id {
    Id::new(Uuid::from_u128(
        0xa1c21809325a41908012000000000000 + sequence,
    ))
    .unwrap()
}

fn at(ms: u64) -> UtcMillis {
    UtcMillis::new(ms).unwrap()
}

fn draft(label: &str, enabled: bool, trigger: Trigger, action: Action) -> Draft {
    Draft::new(label.into(), enabled, trigger, action, 300).unwrap()
}

fn once(label: &str, enabled: bool, ms: u64) -> Draft {
    draft(
        label,
        enabled,
        Trigger::Once { at_ms: at(ms) },
        Action::Agent {
            pane_id: id(1000),
            text: format!("指示\n{label}"),
        },
    )
}

fn interval(label: &str) -> Draft {
    draft(
        label,
        true,
        Trigger::Interval {
            start_ms: at(10),
            every_minutes: 1,
        },
        Action::Command {
            workspace_id: id(1001),
            command: format!("printf '%s' {label}"),
        },
    )
}

fn start(
    document: &Document,
    job: u128,
    run: u128,
    mode: StartMode,
    now: u64,
) -> (Document, Arc<Run>) {
    document
        .start(id(job), id(run), mode, at(now))
        .unwrap()
        .unwrap()
        .into_parts()
}

#[test]
fn new_and_changed_schedules_select_due_order_and_preserve_unchanged_triggers() {
    let initial = Document::default();
    let state = initial
        .insert(id(3), once("later", true, 99), at(20))
        .unwrap()
        .insert(id(2), once("equal", true, 25), at(22))
        .unwrap()
        .insert(id(1), once("earlier ID at same time", true, 25), at(23))
        .unwrap()
        .insert(id(4), once("off", false, 10), at(20))
        .unwrap();
    assert_eq!(initial.revision(), 0);
    assert_eq!(initial.jobs().len(), 0);
    assert_eq!(state.revision(), 4);
    assert_eq!(state.due(at(25)), vec![id(1), id(2)]);
    assert_eq!(state.due(at(100)), vec![id(1), id(2), id(3)]);
    let changed = state
        .update(id(2), once("renamed", true, 25), at(90))
        .unwrap();
    assert_eq!(changed.job(id(2)).unwrap().next_ms(), Some(at(25)));
    assert_eq!(changed.job(id(2)).unwrap().updated_ms(), at(90));
    let disabled = changed
        .update(id(2), once("renamed", false, 25), at(90))
        .unwrap();
    assert_eq!(disabled.due(at(90)), vec![id(1)]);
    assert_eq!(disabled.job(id(2)).unwrap().next_ms(), None);
    assert!(matches!(
        disabled.insert(id(2), once("duplicate", true, 25), at(20)),
        Err(Error::Conflict)
    ));
    assert!(matches!(
        disabled.update(id(7), once("missing", true, 25), at(20)),
        Err(Error::NotFound)
    ));
}

#[test]
fn launch_plans_use_an_immutable_snapshot_and_only_auto_consumes_the_due_occurrence() {
    let initial = Document::default()
        .insert(id(1), interval("initial"), at(10))
        .unwrap();
    assert!(
        initial
            .start(id(1), id(2), StartMode::Scheduled, at(9))
            .unwrap()
            .is_none()
    );
    let (manual, manual_run) = start(&initial, 1, 2, StartMode::Manual, 11);
    assert_eq!(manual_run.started_ms(), at(11));
    assert_eq!(manual.job(id(1)).unwrap().next_ms(), Some(at(10)));
    assert_eq!(
        initial.runs().len(),
        0,
        "discarding the plan leaves no running reservation"
    );
    assert!(matches!(
        manual.start(id(1), id(3), StartMode::Manual, at(12)),
        Err(Error::Busy)
    ));
    let completed = manual
        .finish(
            id(2),
            Completion::CommandExited {
                code: 0,
                output: "done".into(),
            },
            at(11),
        )
        .unwrap();
    let (automatic, run) = start(&completed, 1, 3, StartMode::Scheduled, 130_011);
    assert_eq!(automatic.job(id(1)).unwrap().next_ms(), Some(at(180_010)));
    assert_eq!(run.draft().label(), "initial");
    let edited = automatic
        .update(id(1), interval("replaced"), at(131_000))
        .unwrap();
    assert_eq!(edited.job(id(1)).unwrap().draft().label(), "replaced");
    assert_eq!(edited.job(id(1)).unwrap().next_ms(), Some(at(180_010)));
    assert_eq!(
        edited.runs().next_back().unwrap().draft().action().input(),
        "printf '%s' initial"
    );
    assert!(Arc::ptr_eq(&edited.runs[1], &automatic.runs[1]));
}

#[test]
fn actual_run_id_and_action_are_required_to_finish_and_output_is_bounded() {
    let initial = Document::default()
        .insert(id(1), once("agent", true, 100), at(10))
        .unwrap()
        .insert(id(2), interval("command"), at(20))
        .unwrap();
    let (state, _) = start(&initial, 1, 3, StartMode::Scheduled, 100);
    let (state, _) = start(&state, 2, 4, StartMode::Manual, 101);
    assert!(!state.job(id(1)).unwrap().draft().enabled());
    assert_eq!(state.job(id(1)).unwrap().next_ms(), None);
    assert!(matches!(
        state.finish(
            id(3),
            Completion::CommandExited {
                code: 0,
                output: String::new()
            },
            at(102)
        ),
        Err(Error::Invalid)
    ));
    assert!(matches!(
        state.finish(
            id(4),
            Completion::AgentSent {
                output: "other".into()
            },
            at(102)
        ),
        Err(Error::Invalid)
    ));
    assert!(matches!(
        state.finish(
            id(5),
            Completion::Failed {
                output: "missing".into()
            },
            at(102)
        ),
        Err(Error::NotFound)
    ));
    let state = state
        .finish(
            id(3),
            Completion::AgentSent {
                output: "送信".into(),
            },
            at(110),
        )
        .unwrap()
        .finish(
            id(4),
            Completion::CommandExited {
                code: 9,
                output: "📃".repeat(8193),
            },
            at(2),
        )
        .unwrap();
    assert!(matches!(
        state.runs[0].state(),
        RunState::Finished {
            kind: ResultKind::Sent,
            exit_code: None,
            ..
        }
    ));
    assert!(matches!(
        state.runs[1].state(),
        RunState::Finished { kind: ResultKind::Failed, at_ms, exit_code: Some(9), output }
            if *at_ms == at(101) && output.chars().count() == 8192
    ));
    assert!(matches!(
        state.finish(
            id(3),
            Completion::Interrupted {
                output: "again".into()
            },
            at(102)
        ),
        Err(Error::Conflict)
    ));
}

#[test]
fn deletion_preserves_runs_and_execution_capacity_covers_all_running_jobs() {
    let mut state = Document::default();
    for number in 1..=5 {
        state = state
            .insert(id(number), once("job", true, 3), at(10))
            .unwrap();
    }
    for job in 1..=4 {
        (state, _) = start(&state, job, job + 10, StartMode::Manual, 11);
    }
    state = state.remove(id(1)).unwrap();
    assert_eq!(state.runs().len(), 4);
    assert!(matches!(
        state.start(id(5), id(15), StartMode::Manual, at(20)),
        Err(Error::Busy)
    ));
    assert!(matches!(
        state.insert(id(1), once("reused", true, 3), at(11)),
        Err(Error::Conflict)
    ));
    state = state
        .finish(
            id(11),
            Completion::Interrupted {
                output: "stopped".into(),
            },
            at(30),
        )
        .unwrap();
    (state, _) = start(&state, 5, 15, StartMode::Manual, 31);
    assert_eq!(state.runs().len(), 5);
    assert!(state.job(id(1)).is_none());
    assert!(matches!(state.remove(id(1)), Err(Error::NotFound)));
}

#[test]
fn history_prunes_old_finished_but_never_discards_a_running_entry() {
    let mut state = Document::default()
        .insert(id(1), once("live", false, 1), at(10))
        .unwrap()
        .insert(id(2), once("past", false, 1), at(10))
        .unwrap();
    (state, _) = start(&state, 1, 3, StartMode::Manual, 12);
    for run in 10..=(10 + RUN_LIMIT as u128) {
        (state, _) = start(&state, 2, run, StartMode::Manual, 20);
        state = state
            .finish(
                id(run),
                Completion::AgentSent {
                    output: String::new(),
                },
                at(21),
            )
            .unwrap();
    }
    assert_eq!(state.runs().len(), RUN_LIMIT);
    assert!(matches!(state.runs[0].state(), RunState::Running));
    assert_eq!(state.runs[0].id(), id(3));
    assert_eq!(state.runs[1].id(), id(12));
    assert_eq!(state.runs.last().unwrap().id(), id(510));
}

#[test]
fn limits_registration_count_and_revision_overflow() {
    let mut state = Document::default();
    for next in 1..=JOB_LIMIT as u128 {
        state = state.insert(id(next), once("job", true, 1), at(1)).unwrap();
    }
    assert_eq!(state.jobs().len(), JOB_LIMIT);
    assert!(matches!(
        state.insert(id(200), once("full", false, 1), at(1)),
        Err(Error::Limit)
    ));
    state.revision = u64::MAX;
    assert!(matches!(state.remove(id(1)), Err(Error::Limit)));
    assert_eq!(state.jobs().len(), JOB_LIMIT);
}
