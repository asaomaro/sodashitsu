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
    assert!(matches!(state.runs[0].state(), RunState::Running {}));
    assert_eq!(state.runs[0].id(), id(3));
    assert_eq!(state.runs[1].id(), id(12));
    assert_eq!(state.runs.last().unwrap().id(), id(510));
    for index in 1_010..1_010 + (JOB_LIMIT - 2) as u128 {
        state = state
            .insert(id(index), once("extra", false, 1), at(20))
            .unwrap();
    }
    let decoded = Document::parse(&state.to_json().unwrap()).unwrap();
    assert_eq!(decoded.jobs().len(), JOB_LIMIT);
    assert_eq!(decoded.runs().len(), RUN_LIMIT);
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

#[test]
fn storage_round_trip_does_not_change_the_plan_or_forget_detached_history() {
    let state = Document::default()
        .insert(id(1), interval("scheduled"), at(10))
        .unwrap()
        .insert(id(2), once("old", false, 1), at(10))
        .unwrap();
    let (state, _) = start(&state, 1, 3, StartMode::Scheduled, 10);
    let (state, _) = start(&state, 2, 4, StartMode::Manual, 13);
    let state = state
        .finish(
            id(4),
            Completion::AgentSent {
                output: "記録".into(),
            },
            at(14),
        )
        .unwrap()
        .remove(id(2))
        .unwrap();
    let bytes = state.to_json().unwrap();
    let restored = Document::parse(&bytes).unwrap();
    assert_eq!(restored.revision(), state.revision());
    assert_eq!(restored.to_json().unwrap(), bytes);
    assert_eq!(restored.runs().next_back().unwrap().job_id(), id(2));
    assert_eq!(restored.job(id(1)).unwrap().next_ms(), Some(at(60_010)));
    assert!(matches!(
        restored.start(id(1), id(5), StartMode::Manual, at(20)),
        Err(Error::Busy)
    ));
}

#[test]
fn startup_interrupts_old_runs_and_skips_only_elapsed_interval_occurrences() {
    let state = Document::default()
        .insert(id(1), interval("period"), at(10))
        .unwrap()
        .insert(id(2), once("once", true, 12), at(10))
        .unwrap();
    let (state, _) = start(&state, 1, 3, StartMode::Manual, 11);
    let state = Document::parse(&state.to_json().unwrap()).unwrap();
    let restarted = state.recover(at(60_010)).unwrap();
    assert_eq!(restarted.revision(), state.revision() + 1);
    assert_eq!(restarted.job(id(1)).unwrap().next_ms(), Some(at(60_010)));
    assert_eq!(restarted.job(id(2)).unwrap().next_ms(), Some(at(12)));
    assert_eq!(restarted.due(at(60_010)), vec![id(2), id(1)]);
    assert!(matches!(
        restarted.runs[0].state(),
        RunState::Finished { kind: ResultKind::Interrupted, at_ms, exit_code: None, .. }
            if *at_ms == at(60_010)
    ));
    assert_eq!(
        restarted.recover(at(60_010)).unwrap().to_json().unwrap(),
        restarted.to_json().unwrap()
    );
    let (replayed, current) = start(&restarted, 1, 5, StartMode::Scheduled, 60_010);
    assert_ne!(current.id(), id(3));
    assert_eq!(replayed.job(id(1)).unwrap().next_ms(), Some(at(120_010)));
}

#[test]
fn storage_rejects_inconsistent_fields_and_duplicate_json_or_record_ids() {
    use serde_json::{Value, json};
    let state = Document::default()
        .insert(id(1), once("ready", true, 20), at(10))
        .unwrap()
        .insert(id(2), interval("running"), at(10))
        .unwrap();
    let (state, _) = start(&state, 1, 3, StartMode::Manual, 13);
    let (state, _) = start(&state, 2, 4, StartMode::Manual, 13);
    let state = state
        .finish(
            id(3),
            Completion::AgentSent {
                output: String::new(),
            },
            at(15),
        )
        .unwrap();
    let source = state.to_json().unwrap();
    let value: Value = serde_json::from_slice(&source).unwrap();
    let bad = |reason: &str, value: &Value| {
        assert!(
            matches!(
                Document::parse(&serde_json::to_vec(value).unwrap()),
                Err(Error::Invalid)
            ),
            "{reason}"
        )
    };
    for (path, replacement) in [
        ("/schema_version", json!(2)),
        ("/revision", json!(0)),
        ("/jobs/0/next_ms", json!(null)),
        ("/jobs/1/next_ms", json!(11)),
        ("/runs/0/state/kind", json!("succeeded")),
        ("/runs/0/state/at_ms", json!(12)),
        ("/runs/0/state/exit_code", json!(0)),
        ("/runs/1/id", json!(id(1))),
        ("/runs/1/id", json!(id(3))),
        (
            "/runs/1/state",
            json!({"phase":"running","output":"invalid"}),
        ),
    ] {
        let mut invalid = value.clone();
        *invalid.pointer_mut(path).unwrap() = replacement;
        bad(path, &invalid);
    }
    let mut missing = value.clone();
    missing["runs"][0]["state"]
        .as_object_mut()
        .unwrap()
        .remove("exit_code");
    bad("missing exit code", &missing);
    let mut duplicate_record = value.clone();
    duplicate_record["jobs"]
        .as_array_mut()
        .unwrap()
        .push(value["jobs"][0].clone());
    bad("duplicate job", &duplicate_record);
    let mut duplicate_active = value.clone();
    let mut third = value["runs"][1].clone();
    third["id"] = json!(id(5));
    duplicate_active["runs"].as_array_mut().unwrap().push(third);
    bad("duplicate active job", &duplicate_active);
    let duplicate_json =
        String::from_utf8(source)
            .unwrap()
            .replacen('{', r#"{"schema_version":1,"#, 1);
    assert!(matches!(
        Document::parse(duplicate_json.as_bytes()),
        Err(Error::Invalid)
    ));
    assert!(matches!(
        Document::parse(&vec![b' '; MAX_DOCUMENT_BYTES + 1]),
        Err(Error::Limit)
    ));
}

#[test]
fn byte_budget_evicts_old_finished_history_and_preserves_the_running_snapshot() {
    let action = Action::Command {
        workspace_id: id(1001),
        command: "a".repeat(16 * 1024),
    };
    let mut state = Document::default()
        .insert(
            id(1),
            draft("history", true, Trigger::Once { at_ms: at(10) }, action),
            at(10),
        )
        .unwrap()
        .insert(id(2), once("running", false, 1), at(10))
        .unwrap();
    (state, _) = start(&state, 2, 3, StartMode::Manual, 20);
    let history_draft = state.jobs[&id(1)].draft.clone();
    let output = "字".repeat(8192);
    for sequence in 10..260 {
        state.runs.push(Arc::new(Run {
            id: id(sequence),
            job_id: id(1),
            draft: history_draft.clone(),
            started_ms: at(21),
            state: RunState::Finished {
                kind: ResultKind::Succeeded,
                at_ms: at(22),
                exit_code: Some(0),
                output: output.clone(),
            },
        }));
    }
    assert!(matches!(state.to_json(), Err(Error::Limit)));
    state.fit_document().unwrap();
    let bytes = state.to_json().unwrap();
    let restored = Document::parse(&bytes).unwrap();
    assert!(bytes.len() <= MAX_DOCUMENT_BYTES);
    assert!(bytes.len() > MAX_DOCUMENT_BYTES - 64 * 1024);
    assert_eq!(restored.runs().next().unwrap().id(), id(3));
    assert!(matches!(
        restored.runs().next().unwrap().state(),
        RunState::Running {}
    ));
    assert!(restored.runs().nth(1).unwrap().id() > id(10));
    assert_eq!(restored.runs().next_back().unwrap().id(), id(259));
}

#[test]
fn persisted_document_rejects_positional_records_and_result_shapes() {
    use serde_json::{Value, json};
    assert!(matches!(
        Document::parse(b"[1,0,[],[]]"),
        Err(Error::Invalid)
    ));
    let state = Document::default()
        .insert(id(1), once("ready", true, 20), at(10))
        .unwrap();
    let (state, _) = start(&state, 1, 3, StartMode::Manual, 13);
    let wire: Value = serde_json::from_slice(&state.to_json().unwrap()).unwrap();
    let job = &wire["jobs"][0];
    let run = &wire["runs"][0];
    for (path, shape) in [
        (
            "/jobs/0",
            json!([job["id"], job["draft"], job["next_ms"], job["updated_ms"]]),
        ),
        (
            "/runs/0",
            json!([
                run["id"],
                run["job_id"],
                run["draft"],
                run["started_ms"],
                run["state"]
            ]),
        ),
        (
            "/runs/0/draft",
            json!([
                run["draft"]["label"],
                run["draft"]["enabled"],
                run["draft"]["trigger"],
                run["draft"]["action"],
                run["draft"]["timeout_seconds"]
            ]),
        ),
        ("/runs/0/state", json!(["running"])),
    ] {
        let mut invalid = wire.clone();
        *invalid.pointer_mut(path).unwrap() = shape;
        assert!(
            matches!(
                Document::parse(&serde_json::to_vec(&invalid).unwrap()),
                Err(Error::Invalid)
            ),
            "{path}"
        );
    }
}

#[test]
fn oversized_caller_output_does_not_leave_oversized_retained_storage() {
    let state = Document::default()
        .insert(id(1), once("ready", true, 20), at(10))
        .unwrap();
    let (state, _) = start(&state, 1, 3, StartMode::Manual, 13);
    let mut output = String::with_capacity(4 * 1024 * 1024);
    output.push_str("東京");
    let completed = state
        .finish(id(3), Completion::AgentSent { output }, at(14))
        .unwrap();
    let RunState::Finished { output, .. } = completed.runs[0].state() else {
        unreachable!()
    };
    assert_eq!(output, "東京");
    assert!(output.capacity() <= 4 * OUTPUT_CHARACTERS);
}

fn jobs_without_history() -> (Document, impl Fn(String) -> Draft) {
    let create = |command| {
        Draft::new(
            "a".into(),
            true,
            Trigger::Interval {
                start_ms: at(1),
                every_minutes: 1,
            },
            Action::Command {
                workspace_id: id(1001),
                command,
            },
            1,
        )
        .unwrap()
    };
    let mut document = Document::default();
    for job in 1..=85 {
        document.jobs.insert(
            id(job),
            Arc::new(Job {
                id: id(job),
                draft: Arc::new(create("\u{1}".repeat(16 * 1024))),
                next_ms: Some(at(1)),
                updated_ms: at(1),
            }),
        );
    }
    document.revision = 85;
    (document, create)
}

#[test]
fn recover_has_headroom_even_when_only_jobs_fill_the_document() {
    let (document, create) = jobs_without_history();
    assert!(matches!(
        document.insert(id(86), create("x".repeat(8119)), at(1)),
        Err(Error::Limit)
    ));
    let admitted = document
        .insert(id(86), create("x".repeat(5119)), at(1))
        .unwrap();
    assert_eq!(admitted.runs().len(), 0);
    assert_eq!(admitted.to_json().unwrap().len(), MAX_DOCUMENT_BYTES - 3000);
    let admitted = Document::parse(&admitted.to_json().unwrap()).unwrap();

    let next = admitted.recover(at(60_001)).unwrap();
    assert_eq!(next.jobs().len(), 86);
    assert!(next.jobs().all(|job| job.next_ms() == Some(at(60_001))));
    assert!(Document::parse(&next.to_json().unwrap()).is_ok());
    let latest = admitted.recover(at(UtcMillis::MAX)).unwrap();
    assert_eq!(latest.jobs().len(), 86);
    assert!(Document::parse(&latest.to_json().unwrap()).is_ok());
}

#[test]
fn uncertain_agent_delivery_is_preserved_on_restart_without_an_exit_code() {
    let state = Document::default()
        .insert(id(1), once("agent", false, 20), at(10))
        .unwrap()
        .insert(id(2), interval("shell"), at(10))
        .unwrap();
    let (state, _) = start(&state, 1, 3, StartMode::Manual, 13);
    let (state, _) = start(&state, 2, 4, StartMode::Manual, 13);
    let outcome = || Completion::AgentUnknown {
        output: "候補を確定できない".to_owned(),
    };
    assert!(matches!(
        state.finish(id(4), outcome(), at(14)),
        Err(Error::Invalid)
    ));

    let completed = state.finish(id(3), outcome(), at(14)).unwrap();
    let bytes = completed.to_json().unwrap();
    let recovered = Document::parse(&bytes).unwrap().recover(at(16)).unwrap();
    assert!(matches!(
        recovered.runs().find(|run| run.id() == id(3)).unwrap().state(),
        RunState::Finished { kind: ResultKind::Unknown, at_ms, exit_code: None, output }
            if *at_ms == at(14) && output == "候補を確定できない"
    ));
    assert!(matches!(
        recovered
            .runs()
            .find(|run| run.id() == id(4))
            .unwrap()
            .state(),
        RunState::Finished {
            kind: ResultKind::Interrupted,
            ..
        }
    ));

    let copy: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    for (path, value) in [
        ("/runs/0/state/exit_code", serde_json::json!(1)),
        ("/runs/1/state", copy["runs"][0]["state"].clone()),
    ] {
        let mut invalid = copy.clone();
        *invalid.pointer_mut(path).unwrap() = value;
        assert!(matches!(
            Document::parse(&serde_json::to_vec(&invalid).unwrap()),
            Err(Error::Invalid)
        ));
    }
}

#[test]
fn restoration_requires_canonical_agent_text_in_jobs_and_run_history() {
    let state = Document::default()
        .insert(id(1), once("agent", false, 20), at(10))
        .unwrap();
    let (state, _) = start(&state, 1, 3, StartMode::Manual, 13);
    let copy: serde_json::Value = serde_json::from_slice(&state.to_json().unwrap()).unwrap();
    for path in ["/jobs/0/draft/action/text", "/runs/0/draft/action/text"] {
        let mut invalid = copy.clone();
        *invalid.pointer_mut(path).unwrap() = serde_json::json!("\x1b[200~body\x1b[201~");
        assert!(
            matches!(
                Document::parse(&serde_json::to_vec(&invalid).unwrap()),
                Err(Error::Invalid)
            ),
            "{path}"
        );
    }
}
