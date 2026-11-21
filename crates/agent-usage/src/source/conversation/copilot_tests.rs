use super::*;
use crate::{
    MAX_LINE_BYTES,
    source::tests::{Temporary, run},
};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::symlink, path::PathBuf};

const ID: &str = "f273b50f-f048-4947-81e0-68c86d4f239d";
const OTHER: &str = "f273b50f-f048-4947-81e0-68c86d4f239e";
const ENGINE: ReportedEngine = ReportedEngine::Copilot;

fn header(id: &str) -> String {
    line(json!({"type":"session.start","data":{"sessionId":id}}))
}

fn line(row: Value) -> String {
    format!("{row}\n")
}

fn message(kind: &str, text: &str) -> String {
    line(json!({"type":kind,"data":{"content":text}}))
}

fn record_path(root: &Path) -> PathBuf {
    let dir = root.join(ID);
    fs::create_dir_all(&dir).unwrap();
    dir.join("events.jsonl")
}

fn read(sources: &Sources, context: &Context, cursor: Option<&Cursor>) -> Result<Option<Page>> {
    let session = ENGINE.parse_session(ID).unwrap();
    sources.conversation(context, ENGINE, &session, cursor)
}

fn encoded(page: Page) -> Value {
    serde_json::from_str::<Value>(&page.encode(7).unwrap()).unwrap()["result"].clone()
}

#[tokio::test]
async fn copilot_current_record_keeps_exact_page_boundaries_and_omits_child_and_tool_rows() {
    let home = Temporary::new();
    let default_root = home.0.join(".copilot/session-state");
    let default = record_path(&default_root);
    fs::write(&default, header(ID) + &message("user.message", "既定場所")).unwrap();

    let explicit_root = home.0.join("custom/session-state");
    let explicit = record_path(&explicit_root);
    let mut data = header(ID);
    for event in [
        json!({"type":"assistant.message","parentToolCallId":"child-a","data":{"content":"private"}}),
        json!({"type":"user.message","data":{"parentToolCallId":"child-b","content":"private"}}),
        json!({"type":"tool.execution_start","data":{"content":"private"}}),
        json!({"type":"session.usage_record","data":{"content":"private"}}),
        json!({"type":"assistant.message","data":{"content":{"text":"private"}}}),
        json!({"type":"user.message","data":{"content":" \u{feff}\t"}}),
    ] {
        data.push_str(&line(event));
    }

    let mut end_100 = 0;
    for index in 1..=101 {
        let kind = if index % 2 == 0 {
            "assistant.message"
        } else {
            "user.message"
        };
        data.push_str(&line(json!({
            "type":kind,"timestamp":"2026-11-21T05:00:00.000Z",
            "data":{"content":format!("明示-{index}")},
        })));
        if index == 100 {
            end_100 = data.len();
        }
    }
    let end_101 = data.len();
    data.push_str(message("user.message", "末尾途中").trim_end());
    fs::write(&explicit, &data).unwrap();

    let normal = Sources::new(Some(home.0.clone()), None, None);
    let mut custom = Sources::new(Some(home.0.clone()), None, None);
    custom.copilot = Some(explicit_root);
    run(move |context| {
        assert_eq!(
            read(&normal, context, None)?.unwrap().messages[0].text,
            "既定場所"
        );
        let initial = read(&custom, context, None)?.unwrap();
        let cursor = initial.end.clone();
        let first = encoded(initial);
        assert_eq!(first["kind"], "copilot");
        assert_eq!(first["session_id"], ID);
        let messages = first["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 100);
        for (index, row) in (1..=100).zip(messages) {
            assert_eq!(row["text"], format!("明示-{index}"));
            assert_eq!(
                row["role"],
                if index % 2 == 0 { "assistant" } else { "user" }
            );
            assert_eq!(row["at"], "2026-11-21T05:00:00.000Z");
        }
        assert_eq!(first["end"]["offset"], end_100);
        assert_eq!(first["next"], first["end"]);
        let last = encoded(read(&custom, context, Some(&cursor))?.unwrap());
        assert_eq!(last["messages"].as_array().unwrap().len(), 1);
        assert_eq!(last["messages"][0]["text"], "明示-101");
        assert_eq!(last["messages"][0]["role"], "user");
        assert_eq!(last["end"]["offset"], end_101);
        assert_eq!(last["next"], Value::Null);
        assert_eq!(last["partial"], true);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn copilot_requires_an_exact_complete_header_within_a_mebibyte() {
    let home = Temporary::new();
    let path = record_path(&home.0.join(".copilot/session-state"));
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let body = message("user.message", "本文");
        let valid = header(ID);
        let padding = MAX_LINE_BYTES - valid.len();
        let boundary = format!("{}{}\n", valid.trim_end(), " ".repeat(padding));
        assert_eq!(boundary.len(), MAX_LINE_BYTES);
        fs::write(&path, boundary.clone() + &body).unwrap();
        let first = read(&sources, context, None)?.unwrap();
        assert!(first.messages.is_empty() && first.more);
        assert_eq!(first.end.offset(), MAX_LINE_BYTES as u64);
        let output = read(&sources, context, Some(&first.end))?.unwrap();
        assert_eq!(output.messages[0].text, "本文");

        for invalid in [
            boundary.replace('\n', " \n") + &body,
            valid.trim_end().to_owned(),
            "{ malformed }\n".to_owned() + &body,
            header(OTHER) + &body,
            header(&ID.to_ascii_uppercase()) + &body,
            body,
        ] {
            fs::write(&path, invalid).unwrap();
            assert!(read(&sources, context, None)?.is_none());
        }
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn copilot_uses_the_shared_text_and_timestamp_limits() {
    let home = Temporary::new();
    let path = record_path(&home.0.join(".copilot/session-state"));
    let data = header(ID)
        + &message("user.message", "時刻なし")
        + &line(json!({"type":"assistant.message","timestamp":17,"data":{"content":"数値時刻"}}))
        + &line(json!({
            "type":"assistant.message","timestamp":format!("{}終", "1".repeat(63)),
            "data":{"content":format!("{}終", "😀".repeat(4096))},
        }));
    fs::write(&path, data).unwrap();
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let page = read(&sources, context, None)?.unwrap();
        assert_eq!(page.messages.len(), 3);
        assert!(page.messages[0].at.is_none() && page.messages[1].at.is_none());
        assert_eq!(
            page.messages[2].at.as_deref(),
            Some("1".repeat(63).as_str())
        );
        assert_eq!(page.messages[2].text, "😀".repeat(4096));
        assert!(page.partial && !page.more);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn copilot_will_not_follow_links_or_read_replacements_with_a_stale_snapshot() {
    let home = Temporary::new();
    let root = home.0.join(".copilot/session-state");
    let path = record_path(&root);
    let external = home.0.join("external");
    fs::create_dir_all(&external).unwrap();
    let external_record = external.join("events.jsonl");
    let fake = header(ID) + &message("assistant.message", "別の実体");
    fs::write(&external_record, &fake).unwrap();
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        symlink(&external_record, &path).unwrap();
        assert!(read(&sources, context, None)?.is_none());
        fs::remove_file(&path).unwrap();
        fs::hard_link(&external_record, &path).unwrap();
        assert!(read(&sources, context, None)?.is_none());
        fs::remove_file(&path).unwrap();
        let directory = path.parent().unwrap();
        fs::remove_dir(directory).unwrap();
        symlink(&external, directory).unwrap();
        assert!(read(&sources, context, None)?.is_none());
        fs::remove_file(directory).unwrap();
        fs::create_dir(directory).unwrap();

        fs::write(
            &path,
            header(ID) + &message("assistant.message", "元の本文"),
        )
        .unwrap();
        let old = read(&sources, context, None)?.unwrap().end;
        let replaced = path.clone();
        let replacement = external.join("replacement.jsonl");
        fs::write(&replacement, &fake).unwrap();
        let retired = external.join("retired.jsonl");
        sources.after_conversation_open_for_test(move |_| {
            fs::rename(&replaced, &retired).unwrap();
            fs::rename(&replacement, &replaced).unwrap();
        });
        let error = read(&sources, context, None)
            .err()
            .expect("old record was still returned");
        assert!(matches!(
            error.kind,
            Kind::IdentityChanged | Kind::ParentChanged | Kind::ConditionChanged
        ));
        assert_eq!(
            read(&sources, context, Some(&old)).err().unwrap().kind,
            Kind::ConditionChanged
        );
        let fresh = read(&sources, context, None)?.unwrap();
        assert_eq!(fresh.messages[0].text, "別の実体");
        let other = external.join("different-conversation.jsonl");
        let replaced_line = header(OTHER) + &message("assistant.message", "別の会話");
        assert_eq!(replaced_line.len() as u64, fresh.end.offset());
        let replaced_data = replaced_line + &message("assistant.message", "追記");
        fs::write(&other, replaced_data).unwrap();
        fs::rename(other, &path).unwrap();
        assert!(read(&sources, context, None)?.is_none());
        let changed = read(&sources, context, Some(&fresh.end))
            .err()
            .map(|error| error.kind);
        assert_eq!(changed, Some(Kind::ConditionChanged));
        Ok(())
    })
    .await;
}
