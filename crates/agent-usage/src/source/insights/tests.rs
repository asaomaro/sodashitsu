use super::*;
use crate::{
    insights::{Payload, Positions},
    source::tests::{Temporary, run},
};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    time::{Duration, Instant},
};
#[derive(Default)]
struct Resume {
    positions: Positions,
    cursors: BTreeMap<String, Cursor>,
    sessions: BTreeMap<String, Session>,
}
impl InsightsResume for Resume {
    fn cursor(&mut self, key: &str) -> Result<Option<Cursor>> {
        Ok(self.cursors.get(key).cloned())
    }
    fn session(&mut self, id: &str) -> Result<Option<Session>> {
        Ok(self.sessions.get(id).cloned())
    }
    fn positions(&mut self) -> Result<Positions> {
        Ok(self.positions.clone())
    }
}
impl Resume {
    fn adopt(&mut self, slice: &InsightsSlice) {
        for id in &slice.reset_sessions {
            self.cursors.retain(|_, cursor| &cursor.session != id);
        }
        for cursor in &slice.cursors {
            self.cursors.insert(cursor.file_key.clone(), cursor.clone());
        }
        for session in &slice.sessions {
            self.sessions.insert(session.id.clone(), session.clone());
        }
        self.positions = slice.positions.clone();
    }
}
fn limits() -> SliceLimits {
    SliceLimits {
        soft_deadline: Instant::now() + Duration::from_secs(2),
        retention_floor_ms: 0,
    }
}
#[tokio::test]
async fn source_projects_three_providers_and_reuses_cursors() {
    let home = Temporary::new();
    let claude = home.0.join(".claude/projects/p");
    let codex = home.0.join(".codex/sessions/2026/01/01");
    let copilot = home
        .0
        .join(".copilot/session-state/12345678-1234-4234-8234-123456789012");
    fs::create_dir_all(&claude).unwrap();
    fs::create_dir_all(&codex).unwrap();
    fs::create_dir_all(&copilot).unwrap();
    let at = "2026-01-01T00:00:00Z";
    fs::write(claude.join("s1.jsonl"),format!("{}\n",json!({"type":"assistant","timestamp":at,"message":{"id":"r1","usage":{"input_tokens":100,"output_tokens":20}}}))).unwrap();
    let id = "12345678-1234-4234-8234-123456789012";
    let file = codex.join(format!("rollout-2026-01-01T00-00-00-{id}.jsonl"));
    fs::write(file,format!("{}\n{}\n",json!({"type":"session_meta","payload":{"id":id}}),json!({"type":"token_usage_record","timestamp":at,"payload":{"response_id":"r","usage":{"input_tokens":100,"output_tokens":20,"cached_input_tokens":50}}}))).unwrap();
    fs::write(copilot.join("events.jsonl"),format!("{}\n{}\n",json!({"type":"session.start","timestamp":at,"id":"start","data":{"sessionId":id}}),json!({"type":"session.usage_record","timestamp":at,"id":"r","data":{"usage":{"inputTokens":5,"outputTokens":1}}}))).unwrap();
    let source = Sources::new(Some(home.0.clone()), None, None);
    run(move |ctx| {
        let mut resume = Resume::default();
        let mut all = Vec::new();
        let first = source.read_insights_slice(ctx, &mut resume, limits())?;
        assert!(first.collecting);
        all.extend(first.events.iter().cloned());
        resume.adopt(&first);
        let second = source.read_insights_slice(ctx, &mut resume, limits())?;
        assert!(!second.collecting);
        assert_eq!(second.positions.remaining_mask, 0);
        all.extend(second.events.iter().cloned());
        resume.adopt(&second);
        assert_eq!(
            all.iter()
                .filter(|e| matches!(&e.payload, Payload::Response { .. }))
                .count(),
            3
        );
        let before = resume.cursors.len();
        let slice = source.read_insights_slice(ctx, &mut resume, limits())?;
        assert!(slice.events.is_empty());
        assert_eq!(resume.cursors.len(), before);
        Ok(())
    })
    .await;
}
#[tokio::test]
async fn long_copilot_header_advances_and_other_kinds_get_next_turn() {
    let home = Temporary::new();
    let id = "12345678-1234-4234-8234-123456789012";
    let copilot = home.0.join(".copilot/session-state").join(id);
    fs::create_dir_all(&copilot).unwrap();
    let header = json!({"type":"session.start","id":"start","timestamp":"2026-01-01T00:00:00Z","data":{"sessionId":id,"padding":"x".repeat(700_000)}});
    let event = json!({"type":"session.usage_record","id":"r","timestamp":"2026-01-01T00:00:01Z","data":{"usage":{"inputTokens":2,"outputTokens":1},"padding":"x".repeat(800_000)}});
    fs::write(copilot.join("events.jsonl"), format!("{header}\n{event}\n")).unwrap();
    let source = Sources::new(Some(home.0.clone()), None, None);
    run(move |ctx| {
        let mut resume = Resume::default();
        resume.positions.next_kind = Kind::Copilot;
        let slice = source.read_insights_slice(ctx, &mut resume, limits())?;
        assert_eq!(slice.positions.next_kind, Kind::Claude);
        assert!(
            slice
                .events
                .iter()
                .any(|event| matches!(&event.payload, Payload::Response { .. }))
        );
        assert!(slice.cursors.iter().any(|c| !c.header_hash.is_empty()));
        Ok(())
    })
    .await;
}
#[tokio::test]
async fn reset_of_later_copy_discards_earlier_copy_results() {
    let home = Temporary::new();
    let root = home.0.join(".claude/projects");
    let a = root.join("a");
    let b = root.join("b");
    fs::create_dir_all(&a).unwrap();
    fs::create_dir_all(&b).unwrap();
    let row = |id: &str| {
        format!(
            "{}\n",
            json!({"type":"assistant","timestamp":"2026-01-01T00:00:00Z","message":{"id":id,"usage":{"input_tokens":1,"output_tokens":1}}})
        )
    };
    let mut paths = [a.join("same.jsonl"), b.join("same.jsonl")];
    paths.sort_by_key(|p| digest(p.as_os_str().as_bytes()));
    fs::write(&paths[0], row("first")).unwrap();
    fs::write(&paths[1], row("second")).unwrap();
    let source = Sources::new(Some(home.0.clone()), None, None);
    run(move |ctx| {
        use std::io::Write;
        let mut resume = Resume::default();
        let first = source.read_insights_slice(ctx, &mut resume, limits())?;
        resume.adopt(&first);
        let mut file = fs::OpenOptions::new().append(true).open(&paths[0]).unwrap();
        write!(file, "{}", row("new-first")).unwrap();
        drop(file);
        fs::write(&paths[1], row("replacement")).unwrap();
        resume.positions.next_kind = Kind::Claude;
        resume.positions.remaining_mask = 7;
        let reset = source.read_insights_slice(ctx, &mut resume, limits())?;
        assert_eq!(reset.reset_sessions.len(), 1);
        assert!(reset.collecting);
        let id = &reset.reset_sessions[0];
        assert_eq!(reset.cursors.iter().filter(|c| &c.session == id).count(), 1);
        resume.adopt(&reset);
        resume.positions.next_kind = Kind::Claude;
        resume.positions.remaining_mask = 7;
        let resumed = source.read_insights_slice(ctx, &mut resume, limits())?;
        assert!(resumed.events.iter().any(|e| &e.session == id));
        Ok(())
    })
    .await;
}
#[tokio::test]
async fn codex_append_preserves_prior_project_role_and_parent() {
    let home = Temporary::new();
    let dir = home.0.join(".codex/sessions/2026/01/01");
    fs::create_dir_all(&dir).unwrap();
    let id = "12345678-1234-4234-8234-123456789012";
    let parent = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let file = dir.join(format!("rollout-2026-01-01T00-00-00-{id}.jsonl"));
    fs::write(&file,format!("{}\n",json!({"type":"session_meta","timestamp":"2020-01-01T00:00:00Z","payload":{"id":id,"cwd":"/work/example","source":{"subagent":{"thread_spawn":{"parent_thread_id":parent}}}}}))).unwrap();
    let source = Sources::new(Some(home.0.clone()), None, None);
    run(move |ctx| {
        use std::io::Write;
        let mut resume=Resume::default();resume.positions.next_kind=Kind::Codex;
        let first=source.read_insights_slice(ctx,&mut resume,limits())?;
        let expected=first.sessions.iter().find(|s|s.kind==Kind::Codex).unwrap().clone();
        assert_eq!(expected.role,Role::Sub);assert!(expected.parent.is_some());assert_eq!(expected.project_label,"example");
        assert_eq!(expected.first_observed_ms, Some("2020-01-01T00:00:00Z".parse::<jiff::Timestamp>().unwrap().as_millisecond()));
        resume.adopt(&first);
        let mut stream=fs::OpenOptions::new().append(true).open(&file).unwrap();writeln!(stream,"{}",json!({"type":"token_usage_record","timestamp":"2026-01-01T00:00:00Z","payload":{"response_id":"r","usage":{"input_tokens":1,"output_tokens":1}}})).unwrap();drop(stream);
        resume.positions.next_kind=Kind::Codex;resume.positions.remaining_mask=7;
        let appended=source.read_insights_slice(ctx,&mut resume,limits())?;
        let actual=appended.sessions.iter().find(|s|s.id==expected.id).unwrap();
        assert_eq!(actual.role,expected.role);assert_eq!(actual.parent,expected.parent);assert_eq!(actual.project,expected.project);assert_eq!(actual.project_label,expected.project_label);
        assert_eq!(actual.first_observed_ms, expected.first_observed_ms);
        Ok(())
    }).await;
}
