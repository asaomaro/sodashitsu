use super::*;
use crate::source::{
    FILE_LIMIT,
    tests::{Temporary, run},
};
use serde_json::json;
use sodashitsu_persist::file::ReadPolicy;
use std::{
    fs::{self, FileTimes, OpenOptions},
    io::{Seek, SeekFrom, Write},
    os::unix::fs::symlink,
    path::PathBuf,
    time::{Duration, UNIX_EPOCH},
};

fn project(home: &Temporary, name: &str) -> PathBuf {
    let path = home.0.join(".claude/projects").join(name);
    fs::create_dir_all(&path).unwrap();
    path
}

fn claude_row(text: &str) -> String {
    format!("{}\n", json!({"message":{"role":"user","content":text}}))
}

#[tokio::test]
async fn conversation_uses_the_newest_claude_main_record_and_refuses_file_links() {
    let home = Temporary::new();
    let old = project(&home, "old").join("conversation.jsonl");
    fs::write(&old, claude_row("以前の記録")).unwrap();
    fs::File::open(&old)
        .unwrap()
        .set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(10)))
        .unwrap();
    let current = project(&home, "current");
    fs::write(current.join("conversation.jsonl"), claude_row("現在の記録")).unwrap();
    let external = home.0.join("external.jsonl");
    fs::write(&external, claude_row("無関係な記録")).unwrap();
    symlink(&external, current.join("symlink.jsonl")).unwrap();
    fs::hard_link(&external, current.join("hardlink.jsonl")).unwrap();
    let roots = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let find = |id| {
            roots.conversation(
                context,
                Engine::Claude.into(),
                &SessionId::parse(id).unwrap(),
                None,
            )
        };
        let page = find("conversation")?.unwrap();
        assert_eq!(page.messages.len(), 1);
        assert_eq!(page.messages[0].text, "現在の記録");
        for id in ["symlink", "hardlink"] {
            assert!(find(id)?.is_none());
        }
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn conversation_shares_codex_candidates_but_requires_the_matching_header() {
    const ID: &str = "0452ef55-ed70-4f22-9fd7-0c2b457f8f2e";
    let home = Temporary::new();
    let name = format!("rollout-same-{ID}.jsonl");
    for (day, session, content) in [
        ("05", ID, "採用する本文"),
        ("06", "different", "無関係な本文"),
    ] {
        let directory = home.0.join(".codex/sessions/2026/11").join(day);
        fs::create_dir_all(&directory).unwrap();
        let header = json!({"type":"session_meta","payload":{"id":session}});
        let response =
            json!({"type":"response_item","payload":{"role":"assistant","content":content}});
        fs::write(directory.join(&name), format!("{header}\n{response}\n")).unwrap();
    }
    let roots = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let page = roots
            .conversation(
                context,
                Engine::Codex.into(),
                &SessionId::parse(ID).unwrap(),
                None,
            )?
            .unwrap();
        assert_eq!(page.messages.len(), 1);
        assert_eq!(page.messages[0].text, "採用する本文");
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn retries_when_the_chosen_record_disappears_after_metadata_lookup() {
    let home = Temporary::new();
    let alternate = project(&home, "old").join("conversation.jsonl");
    fs::write(&alternate, claude_row("読み直した記録")).unwrap();
    fs::File::open(&alternate)
        .unwrap()
        .set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(10)))
        .unwrap();
    let chosen = project(&home, "current").join("conversation.jsonl");
    fs::write(&chosen, claude_row("開く前に移動した記録")).unwrap();
    let retired = home.0.join("retired.jsonl");
    let roots = Sources::new(Some(home.0.clone()), None, None);
    *roots.before_conversation_open.lock().unwrap() = Some(Box::new(move || {
        fs::rename(&chosen, &retired).unwrap();
    }));
    run(move |context| {
        let session = SessionId::parse("conversation").unwrap();
        let selected = roots.conversation(context, Engine::Claude.into(), &session, None)?;
        assert_eq!(
            selected
                .map(|page| page.messages[0].text.clone())
                .as_deref(),
            Some("読み直した記録")
        );
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn cursor_resumes_after_append_but_rejects_replacement_and_non_newline_boundaries() {
    let home = Temporary::new();
    let directory = project(&home, "current");
    let path = directory.join("conversation.jsonl");
    let first = claude_row("完成した行");
    let unfinished = claude_row("書き込み中の行");
    fs::write(&path, format!("{first}{}", unfinished.trim_end())).unwrap();
    let roots = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let session = SessionId::parse("conversation").unwrap();
        let read = |cursor| roots.conversation(context, Engine::Claude.into(), &session, cursor);
        let initial = read(None)?.unwrap();
        assert_eq!(initial.messages.len(), 1);
        assert_eq!(initial.end.offset(), first.len() as u64);
        assert!(initial.partial && !initial.more);
        OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"\n")
            .unwrap();
        let complete = read(Some(&initial.end))?.unwrap();
        assert_eq!(complete.messages.len(), 1);
        assert_eq!(complete.messages[0].text, "書き込み中の行");
        assert!(read(Some(&complete.end))?.unwrap().messages.is_empty());

        let file = BoundedFile::open(context, &path, ReadPolicy::private(FILE_LIMIT)?)?;
        let middle = Cursor::new(2, revision(context, &file, 2)?).unwrap();
        drop(file);
        assert_eq!(read(Some(&middle)).err().unwrap().kind, Kind::InvalidLimit);
        let replacement = directory.join("replacement.jsonl");
        let new_line = claude_row(&"改行位置を変える本文".repeat(10));
        assert_ne!(
            new_line.as_bytes()[initial.end.offset() as usize - 1],
            b'\n'
        );
        fs::write(&replacement, new_line).unwrap();
        fs::rename(replacement, &path).unwrap();
        assert_eq!(
            read(Some(&initial.end)).err().unwrap().kind,
            Kind::ConditionChanged
        );
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn returns_a_reusable_cursor_at_two_gib_and_rejects_an_over_limit_file() {
    let home = Temporary::new();
    let path = project(&home, "current").join("conversation.jsonl");
    let text = claude_row("上限ちょうどの行");
    let max = FILE_LIMIT as u64;
    let start = max - text.len() as u64;
    let mut file = fs::File::create(&path).unwrap();
    file.seek(SeekFrom::Start(start - 1)).unwrap();
    writeln!(file, "\n{}", text.trim_end()).unwrap();
    drop(file);
    assert_eq!(fs::metadata(&path).unwrap().len(), max);
    let roots = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let file = BoundedFile::open(context, &path, ReadPolicy::private(FILE_LIMIT)?)?;
        let checkpoint = Cursor::new(start, revision(context, &file, start)?).unwrap();
        drop(file);
        let session = SessionId::parse("conversation").unwrap();
        let read = |cursor| roots.conversation(context, Engine::Claude.into(), &session, cursor);
        let end = read(Some(&checkpoint))?.unwrap();
        assert_eq!(end.end.offset(), max);
        assert_eq!(end.messages[0].text, "上限ちょうどの行");
        assert!(!end.more && !end.partial);
        let eof = read(Some(&end.end))?.unwrap();
        assert!(eof.messages.is_empty());
        assert_eq!(eof.end, end.end);
        OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(max + 1)
            .unwrap();
        assert!(read(Some(&end.end))?.is_none());
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn notification_excerpt_reads_only_verified_complete_suffix() {
    let home = Temporary::new();
    let path = project(&home, "project").join("conversation.jsonl");
    let mut content = vec![b'x'; 1024 * 1024 + 10];
    content.push(b'\n');
    content.extend_from_slice(claude_row("末尾").as_bytes());
    content.extend_from_slice(b"unfinished");
    fs::write(&path, content).unwrap();
    let roots = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let session = SessionId::parse("conversation").unwrap();
        let excerpt = roots
            .notification_excerpt(context, Engine::Claude.into(), &session)?
            .unwrap();
        assert_eq!(excerpt.messages.len(), 1);
        assert_eq!(excerpt.messages[0].message.text, "末尾");
        assert!(excerpt.partial && excerpt.earlier_omitted);
        assert!(
            roots
                .notification_excerpt(
                    context,
                    Engine::Claude.into(),
                    &SessionId::parse("missing").unwrap()
                )?
                .is_none()
        );
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn notification_excerpt_rejects_replaced_record() {
    let home = Temporary::new();
    let directory = project(&home, "project");
    let path = directory.join("conversation.jsonl");
    fs::write(&path, claude_row("old")).unwrap();
    let roots = Sources::new(Some(home.0.clone()), None, None);
    roots.after_conversation_open_for_test(move |_| {
        let replacement = directory.join("replacement");
        fs::write(&replacement, claude_row("new")).unwrap();
        fs::rename(replacement, path).unwrap();
    });
    run(move |context| {
        let result = roots.notification_excerpt(
            context,
            Engine::Claude.into(),
            &SessionId::parse("conversation").unwrap(),
        );
        assert_eq!(result.unwrap_err().kind, Kind::IdentityChanged);
        Ok(())
    })
    .await;
}
