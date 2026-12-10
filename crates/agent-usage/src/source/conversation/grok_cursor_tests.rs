use super::*;
use crate::source::tests::{Temporary, run};
use std::fs;

#[tokio::test]
async fn provider_conversation_checks_identity_duplicates_and_complete_lines() {
    let home = Temporary::new();
    let id = "12345678-1234-4234-8234-123456789abc";
    for engine in [ReportedEngine::Grok, ReportedEngine::Cursor] {
        let root = if engine == ReportedEngine::Grok {
            home.0.join(".grok/sessions")
        } else {
            home.0.join(".cursor/projects")
        };
        let parent = if engine == ReportedEngine::Grok {
            root.join("group").join(id)
        } else {
            root.join("group/agent-transcripts").join(id)
        };
        fs::create_dir_all(&parent).unwrap();
        let file = if engine == ReportedEngine::Grok {
            parent.join("chat_history.jsonl")
        } else {
            parent.join(format!("{id}.jsonl"))
        };
        let line = if engine == ReportedEngine::Grok {
            r#"{"type":"user","content":[{"type":"text","text":"hello"}]}"#
        } else {
            r#"{"role":"user","message":{"content":[{"type":"text","text":"hello"}]}}"#
        };
        fs::write(&file, format!("{line}\n{{")).unwrap();
        let session = engine.parse_session(id).unwrap();
        let sources = Sources::new(Some(home.0.clone()), None, None);
        let first = run(move |context| {
            Ok(sources
                .conversation(context, engine, &session, None)?
                .unwrap())
        });
        let page = first.await;
        assert_eq!(page.messages[0].text, "hello");
        assert_eq!(page.end.offset(), line.len() as u64 + 1);
        let duplicate = if engine == ReportedEngine::Grok {
            root.join("other").join(id)
        } else {
            root.join("other/agent-transcripts").join(id)
        };
        fs::create_dir_all(&duplicate).unwrap();
        if engine == ReportedEngine::Grok {
            // Grok locates the UUID directory before selecting its transcript.
            let sources = Sources::new(Some(home.0.clone()), None, None);
            let session = engine.parse_session(id).unwrap();
            assert!(
                run(move |context| sources.conversation(context, engine, &session, None))
                    .await
                    .is_none()
            );
        }
        let duplicate = if engine == ReportedEngine::Grok {
            duplicate.join("chat_history.jsonl")
        } else {
            duplicate.join(format!("{id}.jsonl"))
        };
        fs::write(duplicate, format!("{line}\n")).unwrap();
        let sources = Sources::new(Some(home.0.clone()), None, None);
        let session = engine.parse_session(id).unwrap();
        assert!(
            run(move |context| sources.conversation(context, engine, &session, None))
                .await
                .is_none()
        );
    }
}
