use super::*;
use crate::source::tests::{Temporary, run};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    agent_conversation::{MESSAGE_COUNT, Role},
    agent_report::Engine,
};
use std::{fs, io::Write, path::PathBuf};

fn row(value: Value) -> String {
    format!("{value}\n")
}
fn claude(role: &str, text: &str) -> String {
    row(json!({"message":{"role":role,"content":text}}))
}
fn codex(role: &str, text: &str) -> String {
    row(json!({"type":"response_item","payload":{"role":role,"content":text}}))
}

fn fixture(home: &Temporary, engine: Engine, session: &SessionId) -> (PathBuf, usize) {
    let (directory, file, prefix, excluded, entries) = match engine {
        Engine::Claude => (
            home.0.join(".claude/projects/summary"),
            format!("{}.jsonl", session.as_str()),
            String::new(),
            row(
                json!({"message":{"role":"user","content":[{"type":"tool_result","content":"private tool"}]}}),
            ),
            claude("user", "質問") + &claude("assistant", "回答"),
        ),
        Engine::Codex => (
            home.0.join(".codex/sessions/2026/11/22"),
            format!("rollout-2026-{session}.jsonl", session = session.as_str()),
            row(json!({"type":"session_meta","payload":{"id":session.as_str()}})),
            row(
                json!({"type":"response_item","isMeta":true,"payload":{"role":"assistant","content":"private meta"}}),
            ) + &row(
                json!({"type":"response_item","payload":{"role":"user","content":[{"type":"function_call_output","text":"private tool"}]}}),
            ),
            codex("user", "質問") + &codex("assistant", "回答"),
        ),
    };
    fs::create_dir_all(&directory).unwrap();
    let file = directory.join(file);
    let user_offset = prefix.len() + excluded.len();
    fs::write(&file, prefix + &excluded + &entries).unwrap();
    (file, user_offset)
}

#[tokio::test]
async fn summary_reads_verified_real_claude_and_codex_files_and_carries_the_cursor() {
    for (engine, id) in [
        (Engine::Claude, "abc-summary"),
        (Engine::Codex, "0452ef55-ed70-4f22-9fd7-0c2b457f8f2e"),
    ] {
        let home = Temporary::new();
        let session = SessionId::parse(id).unwrap();
        let (file, first) = fixture(&home, engine, &session);
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |context| {
            let input = sources
                .summary_input(context, engine.into(), &session, None)?
                .unwrap();
            assert_eq!(input.engine, ReportedEngine::Core(engine));
            assert!(input.session_id == session);
            assert!(!input.remaining() && !input.history_incomplete);
            assert_eq!(input.start.offset(), 0);
            assert_eq!(input.end.offset(), fs::metadata(&file).unwrap().len());
            assert_eq!(input.messages.len(), 2);
            assert_eq!(
                input.messages[0].id,
                format!("{}:{}:{first}", engine.as_str(), session.as_str())
            );
            assert_eq!(input.messages[0].role, Role::User);
            assert_eq!(input.messages[0].text, "質問");
            assert_eq!(input.messages[1].role, Role::Assistant);
            assert_eq!(input.messages[1].text, "回答");
            assert_eq!(
                sources.verify_summary_cursor(context, engine.into(), &session, &input.end)?,
                Some(input.end.offset())
            );
            let mut append = fs::OpenOptions::new().append(true).open(&file).unwrap();
            append.write_all(b"{}\n").unwrap();
            let empty = sources
                .summary_input(context, engine.into(), &session, Some(&input.end))?
                .unwrap();
            assert_eq!(empty.engine, ReportedEngine::Core(engine));
            assert!(empty.session_id == session);
            assert_eq!(empty.start, input.end);
            assert_eq!(empty.end.offset(), input.end.offset() + 3);
            assert!(empty.messages.is_empty() && !empty.remaining() && !empty.history_incomplete);

            let last = match engine {
                Engine::Claude => claude("user", "追記"),
                Engine::Codex => codex("user", "追記"),
            };
            append
                .write_all(last.trim_end_matches('\n').as_bytes())
                .unwrap();
            let unfinished = sources
                .summary_input(context, engine.into(), &session, Some(&empty.end))?
                .unwrap();
            assert_eq!(unfinished.engine, ReportedEngine::Core(engine));
            assert!(unfinished.session_id == session);
            assert_eq!(unfinished.end, empty.end);
            assert!(unfinished.remaining() && !unfinished.history_incomplete);
            append.write_all(b"\n").unwrap();
            let next = sources
                .summary_input(context, engine.into(), &session, Some(&unfinished.end))?
                .unwrap();
            assert!(!next.remaining() && !next.history_incomplete);
            assert_eq!(next.start, empty.end);
            assert_eq!(next.messages.len(), 1);
            assert_eq!(next.messages[0].text, "追記");
            Ok(())
        })
        .await;
    }
}

#[tokio::test]
async fn summary_rewinds_on_in_place_edit_truncation_and_same_name_replacement() {
    let home = Temporary::new();
    let session = SessionId::parse("summary-change").unwrap();
    let (file, _) = fixture(&home, Engine::Claude, &session);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let initial = sources
            .summary_input(context, Engine::Claude.into(), &session, None)?
            .unwrap();
        let mut changed = fs::OpenOptions::new().write(true).open(&file).unwrap();
        changed.write_all(b"!").unwrap();
        assert_eq!(
            sources.verify_summary_cursor(
                context,
                Engine::Claude.into(),
                &session,
                &initial.end
            )?,
            None
        );
        let edited = sources
            .summary_input(context, Engine::Claude.into(), &session, Some(&initial.end))?
            .unwrap();
        assert_eq!(edited.start.offset(), 0);
        assert!(edited.history_incomplete);

        fs::write(&file, claude("user", "短い")).unwrap();
        let shorter = sources
            .summary_input(context, Engine::Claude.into(), &session, Some(&edited.end))?
            .unwrap();
        assert_eq!(shorter.start.offset(), 0);
        assert!(!shorter.history_incomplete);
        assert_eq!(shorter.messages[0].text, "短い");

        fs::rename(&file, file.with_extension("old")).unwrap();
        fs::write(&file, claude("user", "短い")).unwrap();
        assert_eq!(
            sources.verify_summary_cursor(
                context,
                Engine::Claude.into(),
                &session,
                &shorter.end
            )?,
            None
        );
        let replaced = sources
            .summary_input(context, Engine::Claude.into(), &session, Some(&shorter.end))?
            .unwrap();
        assert_eq!(replaced.start.offset(), 0);
        assert_ne!(replaced.end.revision(), shorter.end.revision());
        Ok(())
    })
    .await;
}

fn captured(bytes: &[u8]) -> Captured {
    capture(
        Engine::Claude.into(),
        &SessionId::parse("bounds").unwrap(),
        bytes.len() as u64,
        0,
        |offset, length| {
            let start = offset as usize;
            Ok::<_, std::convert::Infallible>(bytes[start..start + length].to_vec())
        },
    )
    .unwrap()
}

#[test]
fn summary_page_budget_preserves_the_first_unread_row() {
    let line = claude("user", "x");
    let mut input = line.repeat(MESSAGE_COUNT * PAGES);
    let end = input.len();
    let exact = captured(input.as_bytes());
    assert_eq!(exact.end, end as u64);
    assert_eq!(exact.messages.len(), MESSAGE_COUNT * PAGES);
    assert!(!exact.history_incomplete);
    input.push_str(&line);
    let capped = captured(input.as_bytes());
    assert_eq!(capped.end, end as u64);
    assert_eq!(capped.messages.len(), MESSAGE_COUNT * PAGES);
    assert!(!capped.history_incomplete);
}

#[test]
fn summary_byte_budget_counts_actual_io_across_long_record_windows() {
    let long = 8 * 1024 * 1024;
    let boundaries = [
        long,
        2 * long,
        3 * long,
        4 * long,
        5 * long,
        6 * long,
        SOURCE_BYTES,
        SOURCE_BYTES + 4,
    ];
    for size in [SOURCE_BYTES, SOURCE_BYTES + 4] {
        let mut read = 0;
        let input = capture(
            Engine::Claude.into(),
            &SessionId::parse("bytes").unwrap(),
            size,
            0,
            |offset, length| {
                read += length as u64;
                let mut raw = vec![b'x'; length];
                for position in boundaries
                    .into_iter()
                    .filter(|pos| offset < *pos && *pos <= offset + length as u64)
                {
                    raw[(position - offset - 1) as usize] = b'\n';
                }
                Ok::<_, std::convert::Infallible>(raw)
            },
        )
        .unwrap();
        assert_eq!(read, SOURCE_BYTES);
        assert_eq!(input.end, SOURCE_BYTES);
        assert!(
            input.history_incomplete,
            "previous overlong lines were skipped"
        );
        assert!(input.messages.is_empty());
    }
}

#[test]
fn summary_text_budget_counts_utf16_and_preserves_the_processed_boundary() {
    let line = claude("user", &"🌿".repeat(4096));
    let mut input = line.repeat(12);
    input.push_str(&claude("assistant", &"語".repeat(1696)));
    let exact = captured(input.as_bytes());
    assert_eq!(exact.end, input.len() as u64);
    assert_eq!(
        exact
            .messages
            .iter()
            .map(|msg| msg.text.encode_utf16().count())
            .sum::<usize>(),
        TEXT_UNITS
    );
    assert!(!exact.history_incomplete);
    input.push_str(&claude("assistant", "余"));
    let capped = captured(input.as_bytes());
    assert_eq!(capped.end, input.len() as u64);
    assert_eq!(capped.messages.len(), 13);
    assert!(capped.history_incomplete);
}

#[test]
fn summary_can_skip_a_long_record_that_exceeds_the_normal_page_scan() {
    let mut input = vec![b'x'; 20 * 1024 * 1024];
    input.push(b'\n');
    let position = input.len();
    input.extend_from_slice(claude("user", "after long record").as_bytes());
    let result = captured(&input);
    assert_eq!(result.end, input.len() as u64);
    assert!(result.history_incomplete);
    assert!(!result.blocked_by_record);
    assert_eq!(result.messages.len(), 1);
    assert_eq!(result.messages[0].id, format!("claude:bounds:{position}"));
    assert_eq!(result.messages[0].text, "after long record");
}

#[test]
fn summary_reports_a_single_record_that_cannot_fit_the_whole_budget() {
    let mut read = 0;
    let result = capture(
        Engine::Claude.into(),
        &SessionId::parse("blocked").unwrap(),
        SOURCE_BYTES + 1,
        0,
        |_, length| {
            read += length as u64;
            Ok::<_, std::convert::Infallible>(vec![b'x'; length])
        },
    )
    .unwrap();
    assert_eq!(read, SOURCE_BYTES);
    assert_eq!(result.end, 0);
    assert!(result.blocked_by_record);
    assert!(!result.history_incomplete);
}

#[tokio::test]
async fn summary_rejects_an_open_descriptor_after_its_directory_is_replaced() {
    let home = Temporary::new();
    let session = SessionId::parse("summary-live-replacement").unwrap();
    let (file, _) = fixture(&home, Engine::Claude, &session);
    let directory = file.parent().unwrap().to_owned();
    let moved = home.0.join("previous-summary-dir");
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        sources.after_conversation_open_for_test({
            let replacement = file.clone();
            move |_| {
                fs::rename(&directory, &moved).unwrap();
                fs::create_dir(&directory).unwrap();
                fs::write(replacement, claude("user", "新しい記録")).unwrap();
            }
        });
        let caught = sources
            .summary_input(context, Engine::Claude.into(), &session, None)
            .unwrap_err();
        assert!(matches!(
            caught.kind,
            Kind::IdentityChanged | Kind::ParentChanged
        ));
        let current = sources
            .summary_input(context, Engine::Claude.into(), &session, None)?
            .unwrap();
        assert_eq!(current.messages.len(), 1);
        assert_eq!(current.messages[0].text, "新しい記録");
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn copilot_summary_checks_same_record_header_for_input_and_cursor() {
    const ID: &str = "0452ef55-ed70-4f22-9fd7-0c2b457f8f2e";
    const OTHER: &str = "1452ef55-ed70-4f22-9fd7-0c2b457f8f2e";
    let home = Temporary::new();
    let directory = home.0.join(".copilot/session-state").join(ID);
    fs::create_dir_all(&directory).unwrap();
    let file = directory.join("events.jsonl");
    let header = |id| row(json!({"type":"session.start","data":{"sessionId":id}}));
    let message = |content| row(json!({"type":"user.message","data":{"content":content}}));
    fs::write(&file, header(ID) + &message("初回")).unwrap();
    let sources = Sources::new(Some(home.0.clone()), None, None);
    let session = ReportedEngine::Copilot.parse_session(ID).unwrap();
    run(move |context| {
        let initial = sources
            .summary_input(context, ReportedEngine::Copilot, &session, None)?
            .unwrap();
        assert_eq!(initial.engine, ReportedEngine::Copilot);
        assert_eq!(initial.messages.len(), 1);
        assert_eq!(initial.messages[0].text, "初回");
        let mut append = fs::OpenOptions::new().append(true).open(&file).unwrap();
        append
            .write_all(message("追記").trim_end().as_bytes())
            .unwrap();
        let partial = sources
            .summary_input(
                context,
                ReportedEngine::Copilot,
                &session,
                Some(&initial.end),
            )?
            .unwrap();
        assert_eq!(partial.end, initial.end);
        assert!(partial.remaining());
        append.write_all(b"\n").unwrap();
        drop(append);
        let next = sources
            .summary_input(
                context,
                ReportedEngine::Copilot,
                &session,
                Some(&initial.end),
            )?
            .unwrap();
        assert_eq!(next.messages.len(), 1);
        assert_eq!(next.messages[0].text, "追記");
        assert!(
            sources
                .verify_summary_cursor(context, ReportedEngine::Copilot, &session, &next.end)?
                .is_some()
        );
        fs::write(&file, header(OTHER) + &message("無関係")).unwrap();
        assert!(
            sources
                .summary_input(context, ReportedEngine::Copilot, &session, None)?
                .is_none()
        );
        assert!(
            sources
                .verify_summary_cursor(context, ReportedEngine::Copilot, &session, &next.end)?
                .is_none()
        );
        fs::write(&file, header(ID).trim_end()).unwrap();
        assert!(
            sources
                .summary_input(context, ReportedEngine::Copilot, &session, None)?
                .is_none()
        );
        assert!(
            sources
                .verify_summary_cursor(context, ReportedEngine::Copilot, &session, &next.end)?
                .is_none()
        );
        Ok(())
    })
    .await;
}
