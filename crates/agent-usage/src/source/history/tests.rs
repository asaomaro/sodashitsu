use super::*;
use crate::source::tests::{Temporary, run};
use serde_json::json;
use std::{
    fs::{self, FileTimes},
    os::unix::fs::symlink,
    time::UNIX_EPOCH,
};

const CODEX_ID: &str = "11111111-1111-4111-8111-111111111111";

fn claude(home: &Temporary, project: &str, name: &str, title: &str, modified: u64) -> PathBuf {
    let parent = home.0.join(".claude/projects").join(project);
    fs::create_dir_all(&parent).unwrap();
    let path = parent.join(format!("{name}.jsonl"));
    let row = json!({"cwd":"/work/test","message":{"role":"user","content":title}});
    fs::write(&path, format!("{row}\n")).unwrap();
    set_modified(&path, modified);
    path
}

fn codex(home: &Temporary, day: &str, id: &str, head: &str, title: &str, modified: u64) -> PathBuf {
    let parent = home.0.join(".codex/sessions/2026/11").join(day);
    fs::create_dir_all(&parent).unwrap();
    let path = parent.join(format!("rollout-2026-11-{day}T00-00-00-{id}.jsonl"));
    let first = json!({"type":"session_meta","payload":{"id":head,"cwd":"/work/codex"}});
    let row = json!({"type":"response_item","payload":{"role":"user","content":title}});
    fs::write(&path, format!("{first}\n{row}\n")).unwrap();
    set_modified(&path, modified);
    path
}

fn set_modified(path: &Path, modified: u64) {
    fs::File::open(path)
        .unwrap()
        .set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(modified)))
        .unwrap();
}

#[tokio::test]
async fn catalogue_reads_verified_recent_records_and_skips_duplicates_and_links() {
    let home = Temporary::new();
    let current = claude(&home, "recent", "session-1", "動画を作る", 200);
    claude(&home, "older", "session-1", "古い会話", 100);
    claude(&home, "recent", "session-3", "別の会話", 40);
    claude(&home, "recent", "--help", "引数ではない", 300);
    let outside = home.0.join("outside.jsonl");
    fs::copy(&current, &outside).unwrap();
    symlink(&outside, current.with_file_name("linked.jsonl")).unwrap();
    fs::hard_link(&outside, current.with_file_name("hardlink.jsonl")).unwrap();
    codex(&home, "20", CODEX_ID, "another-id", "無関係な記録", 210);
    codex(&home, "19", CODEX_ID, CODEX_ID, "Codex の記録", 145);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let catalogue = sources.catalogue(context)?;
        let summaries: Vec<_> = catalogue
            .sessions
            .iter()
            .map(|row| (row.engine, row.title.as_str(), row.updated_at))
            .collect();
        assert_eq!(
            summaries,
            [
                (Engine::Claude.into(), "動画を作る", 200_000),
                (Engine::Codex.into(), "Codex の記録", 145_000),
                (Engine::Claude.into(), "別の会話", 40_000),
            ]
        );
        assert!(catalogue.partial);
        let found = |engine: Engine, id| {
            sources.resume_record(context, engine.into(), &ResumeSessionId::parse(id).unwrap())
        };
        assert!(found(Engine::Claude, "session-1")?.is_some());
        assert!(
            found(Engine::Codex, CODEX_ID)?
                .unwrap()
                .parent
                .ends_with("19")
        );
        for id in ["linked", "hardlink"] {
            assert!(found(Engine::Claude, id)?.is_none());
        }
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn catalogue_search_collapses_whitespace_beyond_the_conversation_page_cap() {
    use sodashitsu_protocol::{agent_history::ListRequest, agent_report::SessionId};

    let home = Temporary::new();
    let text = format!("{}動画を作る", " ".repeat(8192));
    claude(&home, "project", "spaced", &text, 100);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let catalogue = sources.catalogue(context)?;
        let query = ListRequest::parse(json!({"kind":"claude","query":"動画"})).unwrap();
        let reply = catalogue.encode(1, &query).unwrap();
        let value: serde_json::Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(value["result"]["sessions"][0]["title"], " 動画を作る");
        assert_eq!(value["result"]["sessions"][0]["session_id"], "spaced");

        let page = sources
            .conversation(
                context,
                Engine::Claude.into(),
                &SessionId::parse("spaced").unwrap(),
                None,
            )?
            .unwrap();
        assert!(page.partial);
        assert_eq!(page.messages[0].text, " ".repeat(8192));
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn catalogue_reads_at_most_the_latest_three_hundred_headers() {
    let home = Temporary::new();
    for index in 1..=305 {
        claude(
            &home,
            "many",
            &format!("session-{index}"),
            "同じ見出し",
            index,
        );
    }
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let result = sources.catalogue(context)?;
        assert_eq!(result.sessions.len(), HEADERS);
        assert_eq!(result.sessions[0].session_id.as_str(), "session-305");
        assert_eq!(
            result.sessions.last().unwrap().session_id.as_str(),
            "session-6"
        );
        assert!(result.partial);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn catalogue_and_resume_evidence_refuse_a_replaced_selected_name() {
    let home = Temporary::new();
    let current = claude(&home, "project", "session-1", "old", 100);
    let retired = home.0.join("retired.jsonl");
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let mut search = Search::default();
        let mut candidates = sources.history_candidates(context, &mut search)?;
        assert_eq!(candidates.len(), 1);
        let id = ResumeSessionId::parse("session-1").unwrap();
        let old = sources
            .resume_record(context, Engine::Claude.into(), &id)?
            .unwrap();
        fs::rename(&current, retired).unwrap();
        fs::write(
            &current,
            b"{\"message\":{\"role\":\"user\",\"content\":\"other\"}}\n",
        )
        .unwrap();
        assert!(
            candidates
                .pop()
                .unwrap()
                .row(context, &mut search)?
                .is_none()
        );
        assert!(search.partial);
        let new = sources
            .resume_record(context, Engine::Claude.into(), &id)?
            .unwrap();
        assert!(old != new);
        assert_eq!(sources.catalogue(context)?.sessions[0].title, "other");
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn codex_list_and_resume_choose_the_same_copy_when_mtime_disagrees_with_day_order() {
    let home = Temporary::new();
    codex(&home, "20", CODEX_ID, CODEX_ID, "日付の新しい方", 100);
    codex(&home, "19", CODEX_ID, CODEX_ID, "更新した方", 200);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let listed = sources.catalogue(context)?.sessions;
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].title, "更新した方");
        let proof = sources
            .resume_record(context, Engine::Codex.into(), &listed[0].session_id)?
            .unwrap();
        assert!(proof.parent.ends_with("19"));
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn vanished_catalogue_candidate_marks_partial_and_retains_other_rows() {
    let home = Temporary::new();
    let vanished = claude(&home, "project", "gone", "消えた会話", 200);
    claude(&home, "project", "remaining", "残る会話", 100);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let mut search = Search::default();
        let candidates = sources.history_candidates(context, &mut search)?;
        assert_eq!(candidates.len(), 2);
        fs::remove_file(vanished).unwrap();
        let mut rows = Vec::new();
        for candidate in candidates {
            if let Some(row) = candidate.row(context, &mut search)? {
                rows.push(row);
            }
        }
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "残る会話");
        assert!(search.partial);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn codex_walk_stops_opening_siblings_at_the_soft_cutoff() {
    let home = Temporary::new();
    for day in ["20", "19", "18"] {
        codex(&home, day, CODEX_ID, CODEX_ID, "記録", 100);
    }
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let mut search = Search::default();
        let mut visited = None;
        codex::days(
            context,
            &mut search,
            sources.codex.as_deref(),
            |search, _, _| {
                assert!(visited.replace(search.visited).is_none());
                search.cutoff = Some(Instant::now());
                Ok(None::<()>)
            },
        )?;
        assert_eq!(Some(search.visited), visited);
        assert!(search.partial);
        context.ensure_live()?;
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn resume_uses_the_same_bounded_candidates_as_a_partial_catalogue() {
    let home = Temporary::new();
    codex(&home, "20", CODEX_ID, CODEX_ID, "一覧に載るコピー", 200);
    for index in 0..CANDIDATES_PER_ENGINE - 1 {
        let id = format!("00000000-0000-4000-8000-{index:012x}");
        codex(&home, "20", &id, &id, "同時に探索する記録", 100);
    }
    codex(&home, "19", CODEX_ID, CODEX_ID, "上限外のコピー", 350);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let catalogue = sources.catalogue(context)?;
        assert!(catalogue.partial);
        assert_eq!(catalogue.sessions[0].title, "一覧に載るコピー");
        let proof = sources
            .resume_record(
                context,
                Engine::Codex.into(),
                &catalogue.sessions[0].session_id,
            )?
            .unwrap();
        assert!(proof.parent.ends_with("20"));
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn copilot_history_verified_and_resume_rechecks_identity() {
    let home = Temporary::new();
    let id = "f273b50f-f048-4947-81e0-68c86d4f239d";
    let parent = home.0.join(".copilot/session-state").join(id);
    fs::create_dir_all(parent.join("nested")).unwrap();
    let path = parent.join("events.jsonl");
    let head =
        json!({"type":"session.start","data":{"sessionId":id,"context":{"cwd":"/not-used"}}});
    let child = json!({"type":"user.message","data":{"content":"child","parentToolCallId":"x"}});
    let user = json!({"type":"user.message","data":{"content":"real title"},"cwd":"/work/copilot"});
    fs::write(&path, format!("{head}\n{child}\n{user}\n")).unwrap();
    set_modified(&path, 300);
    claude(&home, "project", "claude-id", "other", 200);
    let wrong = home
        .0
        .join(".copilot/session-state/11111111-1111-4111-8111-111111111111");
    fs::create_dir_all(&wrong).unwrap();
    fs::write(wrong.join("events.jsonl"), format!("{head}\n")).unwrap();
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let c = sources.catalogue(context)?;
        assert_eq!(c.sessions.len(), 2);
        assert_eq!(c.sessions[0].engine, ReportedEngine::Copilot);
        assert_eq!(c.sessions[0].title, "real title");
        assert_eq!(c.sessions[0].cwd.as_deref(), Some("/work/copilot"));
        assert!(c.partial);
        let selected = sources
            .resume_record(
                context,
                ReportedEngine::Copilot,
                &ResumeSessionId::parse(id).unwrap(),
            )?
            .unwrap();
        assert!(selected.verify_current().is_ok());
        fs::rename(&path, path.with_extension("old")).unwrap();
        fs::write(&path, format!("{head}\n")).unwrap();
        assert!(selected.verify_current().is_err());
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn copilot_candidates_are_bounded_and_mark_partial() {
    let home = Temporary::new();
    for n in 1..=301_u128 {
        let id = format!("00000000-0000-0000-0000-{n:012x}");
        let parent = home.0.join(".copilot/session-state").join(&id);
        fs::create_dir_all(&parent).unwrap();
        fs::write(
            parent.join("events.jsonl"),
            format!(
                "{}\n",
                json!({"type":"session.start","data":{"sessionId":id}})
            ),
        )
        .unwrap();
    }
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let result = sources.catalogue(context)?;
        assert_eq!(result.sessions.len(), 300);
        assert!(result.partial);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn agy_transcript_uses_exact_uuid_path_for_conversation_history_and_resume() {
    let home = Temporary::new();
    let id = "11111111-1111-4111-8111-111111111111";
    let directory = home
        .0
        .join(".gemini/antigravity-cli/brain")
        .join(id)
        .join(".system_generated/logs");
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join("transcript.jsonl");
    let user = json!({"type":"USER_INPUT","created_at":"2026-10-15T12:00:00Z","content":"依頼  次","cwd":"/fixture"});
    let assistant = json!({"type":"PLANNER_RESPONSE","status":"DONE","step_index":1,"created_at":"2026-10-15T12:00:01Z","content":"応答","input_tokens":100,"output_tokens":20,"cache_read_tokens":30});
    fs::write(&path, format!("{user}\n{assistant}\n")).unwrap();
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let session = ReportedEngine::Agy.parse_session(id).unwrap();
        let page = sources.conversation(context, ReportedEngine::Agy, &session, None)?.unwrap();
        assert_eq!(page.messages.len(), 2);
        assert_eq!(page.messages[0].text, "依頼  次");
        assert_eq!(page.messages[1].text, "応答");
        let counts = |reading: sodashitsu_protocol::agent_usage::Reading| {
            let sodashitsu_protocol::agent_usage::State::Agy { usage: Some(usage), .. } = reading.state else { panic!("missing AGY usage") };
            (usage.tokens.input, usage.tokens.output, usage.tokens.cache_read, usage.tokens.total)
        };
        assert_eq!(counts(sources.read_agy(context, &session)?), (100, 20, 30, 150));
        use std::io::Write;
        let mut append = fs::OpenOptions::new().append(true).open(&path).unwrap();
        let next = json!({"type":"PLANNER_RESPONSE","status":"DONE","step_index":2,"created_at":"2026-10-15T12:00:02Z","input_tokens":3,"output_tokens":4,"cache_read_tokens":5});
        writeln!(append, "{assistant}\n{next}").unwrap();
        drop(append);
        assert_eq!(counts(sources.read_agy(context, &session)?), (103, 24, 35, 162));
        assert_eq!(counts(sources.read_agy(context, &session)?), (103, 24, 35, 162));
        fs::write(&path, format!("{user}\n{next}\n")).unwrap();
        assert_eq!(counts(sources.read_agy(context, &session)?), (3, 4, 5, 12));
        let catalogue = sources.catalogue(context)?;
        let entry = catalogue.sessions.iter().find(|s| s.engine == ReportedEngine::Agy).unwrap();
        assert_eq!(entry.session_id.as_str(), id);
        assert_eq!(entry.title, "依頼 次");
        assert_eq!(entry.cwd.as_deref(), Some("/fixture"));
        let record = sources.resume_record(context, ReportedEngine::Agy, &ResumeSessionId::parse(id).unwrap())?.unwrap();
        assert!(record.verify_current().is_ok());
        fs::rename(&path, directory.join("old.jsonl")).unwrap();
        assert!(record.verify_current().is_err());
        Ok(())
    }).await;
}

#[tokio::test]
async fn muse_same_record_body_history_usage_and_ambiguous_or_replaced_path() {
    use std::io::Write;
    let home = Temporary::new();
    let id = "01991b28-c400-7000-8000-000000000001";
    let dates = ["2025/09/05", "2025/09/04"];
    let root = home.0.join(".local/share/muse/sessions");
    let dir = root.join(&dates[0]).join(id);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("session.jsonl");
    let user = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":id},"recorded_at":1792000000000000i64,"payload_type":"runtime.user_intent.accepted","payload":{"surface":"main","semantic_kind":{"kind":"chat"},"source_session_id":id,"model_messages":[{"content":[{"kind":"text","text":"依頼"}]}]}});
    let metadata = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":id},"recorded_at":1792000000000000i64,"payload_type":"runtime.session.metadata","payload":{"kind":"metadata","record":{"workspace_root":"/fixture"}}});
    let usage = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":id},"recorded_at":1792000000000000i64,"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"goal_usage_attribution","record":{"schema_version":1,"usage_family":"provider","usage_id":"one","quantity":{"reported":true,"unit":"tokens","input_tokens":100,"output_tokens":20,"cached_tokens":30}}}}});
    let answer = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":id},"recorded_at":1792000000000000i64,"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"assistant_message_committed","text":"応答"}}});
    fs::write(&path, format!("{metadata}\n{user}\n{answer}\n{usage}\n")).unwrap();
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let session = ReportedEngine::Muse.parse_session(id).unwrap();
        let page = sources
            .conversation(context, ReportedEngine::Muse, &session, None)?
            .unwrap();
        assert_eq!(page.messages.len(), 2);
        assert_eq!(page.messages[0].text, "依頼");
        assert_eq!(page.messages[1].text, "応答");
        let counts = |reading: sodashitsu_protocol::agent_usage::Reading| {
            let sodashitsu_protocol::agent_usage::State::Muse {
                usage: Some(usage), ..
            } = reading.state
            else {
                panic!("missing muse usage")
            };
            (
                usage.tokens.input,
                usage.tokens.output,
                usage.tokens.cache_read,
                usage.tokens.total,
            )
        };
        assert_eq!(
            counts(sources.read_muse(context, &session)?),
            (70, 20, 30, 120)
        );
        let catalog = sources.catalogue(context)?;
        let item = catalog
            .sessions
            .iter()
            .find(|x| x.engine == ReportedEngine::Muse)
            .unwrap();
        assert_eq!(item.title, "依頼");
        assert_eq!(item.cwd.as_deref(), Some("/fixture"));
        let record = sources
            .resume_record(
                context,
                ReportedEngine::Muse,
                &ResumeSessionId::parse(id).unwrap(),
            )?
            .unwrap();
        let mut next = usage.clone();
        next["payload"]["event"]["record"]["usage_id"] = json!("two");
        let mut append = fs::OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(append, "{usage}\n{next}").unwrap();
        drop(append);
        assert_eq!(
            counts(sources.read_muse(context, &session)?),
            (140, 40, 60, 240)
        );
        fs::write(&path, format!("{user}\n{next}\n")).unwrap();
        assert_eq!(
            counts(sources.read_muse(context, &session)?),
            (70, 20, 30, 120)
        );
        assert!(record.verify_current().is_err());
        let other = root.join(&dates[1]).join(id);
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("session.jsonl"), format!("{user}\n")).unwrap();
        assert!(
            sources
                .conversation(context, ReportedEngine::Muse, &session, None)?
                .is_none()
        );
        assert!(
            sources
                .resume_record(
                    context,
                    ReportedEngine::Muse,
                    &ResumeSessionId::parse(id).unwrap()
                )?
                .is_none()
        );
        let catalog = sources.catalogue(context)?;
        assert!(
            catalog
                .sessions
                .iter()
                .all(|x| x.engine != ReportedEngine::Muse)
        );
        fs::remove_file(other.join("session.jsonl")).unwrap();
        fs::rename(&path, dir.join("old.jsonl")).unwrap();
        assert!(record.verify_current().is_err());
        let current = sources.resume_record(
            context,
            ReportedEngine::Muse,
            &ResumeSessionId::parse(id).unwrap(),
        )?;
        assert!(current.is_none());
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn muse_symlinked_root_does_not_expose_external_record() {
    let home = Temporary::new();
    let id = "01991c52-9c00-7000-8000-000000000001";
    let external = home.0.join("external");
    let dir = external.join("2025/09/06").join(id);
    fs::create_dir_all(&dir).unwrap();
    let row = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":id},"payload_type":"runtime.user_intent.accepted","payload":{"surface":"main","semantic_kind":{"kind":"chat"},"source_session_id":id,"model_messages":[{"content":[{"kind":"text","text":"outside"}]}]}});
    fs::write(dir.join("session.jsonl"), format!("{row}\n")).unwrap();
    let parent = home.0.join(".local/share/muse");
    fs::create_dir_all(&parent).unwrap();
    symlink(&external, parent.join("sessions")).unwrap();
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let session = ReportedEngine::Muse.parse_session(id).unwrap();
        assert!(
            sources
                .conversation(context, ReportedEngine::Muse, &session, None)?
                .is_none()
        );
        assert!(
            sources
                .resume_record(
                    context,
                    ReportedEngine::Muse,
                    &ResumeSessionId::parse(id).unwrap()
                )?
                .is_none()
        );
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn muse_fork_uuid_timestamp_is_not_the_calendar_locator() {
    use sodashitsu_protocol::{agent_history::ResumeSessionId, agent_usage::State};
    let home = Temporary::new();
    let id = "00000000-0000-7478-a3ec-77f9a6158b9c";
    let root = home.0.join(".local/share/muse/sessions");
    let dir = root.join("2026/12/09").join(id);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("session.jsonl");
    let user = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":id},"payload_type":"runtime.user_intent.accepted","payload":{"surface":"main","semantic_kind":{"kind":"chat"},"source_session_id":id,"model_messages":[{"content":[{"kind":"text","text":"fork message"}]}]}});
    let usage = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":id},"recorded_at":1792000000000000i64,"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"goal_usage_attribution","record":{"schema_version":1,"usage_family":"provider","usage_id":"one","quantity":{"reported":true,"unit":"tokens","input_tokens":10,"output_tokens":2,"cached_tokens":3}}}}});
    fs::write(&file, format!("{user}\n{usage}\n")).unwrap();
    let roots = Sources::new(Some(home.0.clone()), None, None);
    run(move |ctx| {
        let session = ReportedEngine::Muse.parse_session(id).unwrap();
        let page = roots
            .conversation(ctx, ReportedEngine::Muse, &session, None)?
            .unwrap();
        assert_eq!(page.messages[0].text, "fork message");
        assert!(matches!(
            roots.read_muse(ctx, &session)?.state,
            State::Muse { usage: Some(_), .. }
        ));
        assert!(
            roots
                .catalogue(ctx)?
                .sessions
                .iter()
                .any(|row| row.session_id.as_str() == id)
        );
        assert!(
            roots
                .resume_record(
                    ctx,
                    ReportedEngine::Muse,
                    &ResumeSessionId::parse(id).unwrap()
                )?
                .is_some()
        );
        let duplicate = root.join("2026/12/10").join(id);
        fs::create_dir_all(&duplicate).unwrap();
        fs::write(duplicate.join("session.jsonl"), format!("{user}\n")).unwrap();
        assert!(
            roots
                .conversation(ctx, ReportedEngine::Muse, &session, None)?
                .is_none()
        );
        let catalogue = roots.catalogue(ctx)?;
        assert!(
            catalogue.partial
                && !catalogue
                    .sessions
                    .iter()
                    .any(|row| row.session_id.as_str() == id)
        );
        assert!(
            roots
                .resume_record(
                    ctx,
                    ReportedEngine::Muse,
                    &ResumeSessionId::parse(id).unwrap()
                )?
                .is_none()
        );
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn muse_calendar_cutoff_cannot_confirm_partial_unique_result() {
    let home = Temporary::new();
    let id = "00000000-0000-7478-a3ec-77f9a6158b9c";
    let root = home.0.join(".local/share/muse/sessions");
    let selected = root.join("2099/12/31").join(id);
    fs::create_dir_all(&selected).unwrap();
    fs::write(selected.join("session.jsonl"), "{}\n").unwrap();
    for year in 2000..2025 {
        for month in 1..=12 {
            fs::create_dir_all(root.join(format!("{year:04}/{month:02}/01"))).unwrap();
        }
    }
    run(move |ctx| {
        let mut search = Search::default();
        let session = ReportedEngine::Muse.parse_session(id).unwrap();
        let found = super::muse::visit(ctx, &mut search, Some(&root), &session, 1024, |_, _| {
            Ok(Some(()))
        })?;
        assert!(search.partial);
        assert!(found.is_none());
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn grok_empty_duplicate_directory_is_not_listed_or_resumable() {
    const DUPLICATE: &str = "12345678-1234-4234-8234-123456789abc";
    const UNIQUE: &str = "22345678-1234-4234-8234-123456789abc";
    let home = Temporary::new();
    let root = home.0.join(".grok/sessions");
    let group = root.join("first");
    for id in [DUPLICATE, UNIQUE] {
        let parent = group.join(id);
        fs::create_dir_all(&parent).unwrap();
        let row = json!({"type":"user","content":[{"type":"text","text":"visible"}]});
        fs::write(parent.join("chat_history.jsonl"), format!("{row}\n")).unwrap();
    }
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let initial = sources.catalogue(context)?;
        assert!(
            initial
                .sessions
                .iter()
                .any(|row| row.engine == ReportedEngine::Grok
                    && row.session_id.as_str() == DUPLICATE)
        );
        assert!(
            sources
                .resume_record(
                    context,
                    ReportedEngine::Grok,
                    &ResumeSessionId::parse(DUPLICATE).unwrap()
                )?
                .is_some()
        );

        fs::create_dir_all(root.join("second").join(DUPLICATE)).unwrap();
        let after = sources.catalogue(context)?;
        assert!(after.partial);
        assert!(
            !after
                .sessions
                .iter()
                .any(|row| row.engine == ReportedEngine::Grok
                    && row.session_id.as_str() == DUPLICATE)
        );
        assert!(
            after
                .sessions
                .iter()
                .any(|row| row.engine == ReportedEngine::Grok && row.session_id.as_str() == UNIQUE)
        );
        assert!(
            sources
                .resume_record(
                    context,
                    ReportedEngine::Grok,
                    &ResumeSessionId::parse(DUPLICATE).unwrap()
                )?
                .is_none()
        );
        assert!(
            sources
                .resume_record(
                    context,
                    ReportedEngine::Grok,
                    &ResumeSessionId::parse(UNIQUE).unwrap()
                )?
                .is_some()
        );
        Ok(())
    })
    .await;
}
