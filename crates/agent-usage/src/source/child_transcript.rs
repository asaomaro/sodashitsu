//! Read one selected child from the already verified Claude parent project.
use super::{BoundedFile, Record, Search, Sources, claude, record_metadata};
use crate::{conversation::text_at_limit, parse_line};
use sha2::{Digest, Sha256};
use sodashitsu_persist::{Error, Kind, Result, Stage, operation::Context};
use sodashitsu_protocol::{
    agent_conversation::{Cursor, FILE_BYTES},
    agent_report::SessionId,
    child_transcript::{Entry, MAX_ENTRIES, Page, TEXT_UNITS},
    subagent_report::Id,
};
use std::{fmt::Write as _, path::Path};

const WINDOW: u64 = 1024 * 1024;
const PREFIX: u64 = 256 * 1024;
const LINE_MAX: usize = 256 * 1024;
const OUTPUT_BUDGET: usize = 1024 * 1024 - 8192;

fn child_revision(
    context: &Context,
    file: &BoundedFile<'_>,
    offset: u64,
    session: &SessionId,
    id: &Id,
    selection: [u8; 16],
) -> Result<String> {
    let base = super::conversation::revision(context, file, offset)?;
    let mut hash = Sha256::new();
    hash.update(b"sodashitsu-child-cursor-v1\0");
    hash.update(selection);
    hash.update((session.as_str().len() as u64).to_be_bytes());
    hash.update(session.as_str().as_bytes());
    hash.update((id.as_str().len() as u64).to_be_bytes());
    hash.update(id.as_str().as_bytes());
    hash.update(base.as_bytes());
    let mut result = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(&mut result, "{byte:02x}").expect("string formatting");
    }
    Ok(result)
}

fn empty(status: &'static str, cursor: Option<&Cursor>) -> Page {
    Page {
        status,
        reason: (status == "unreadable").then_some("記録のファイルを読めません"),
        entries: Vec::new(),
        cursor: cursor.cloned(),
        reset: false,
        omitted_before: false,
        clipped: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::tests::{Temporary, run};
    use serde_json::json;
    use std::{fs, io::Write, os::unix::fs::symlink};

    #[test]
    fn projection_limits_real_text_and_does_not_expose_arbitrary_tool_fields() {
        let row = json!({"type":"assistant","timestamp":"2026-01-01T00:00:00Z","message":{"content":[
            {"type":"thinking","thinking":"hidden"},
            {"type":"text","text":"🚀".repeat(2001)},
            {"type":"tool_use","name":"Bash","input":{"command":"  first \n second  ","secret":"hidden"}}
        ]}});
        let result = items(&row);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].text.encode_utf16().count(), 4000);
        assert!(result[0].truncated);
        assert_eq!(result[1].text, "first second");
        assert_eq!(result[1].name.as_deref(), Some("Bash"));
        assert_eq!(result[1].at.as_deref(), Some("2026-01-01T00:00:00Z"));
        assert!(!format!("{result:?}").contains("hidden"));
    }

    #[tokio::test]
    async fn selected_child_reads_real_lines_pending_append_and_file_reset() {
        let home = Temporary::new();
        let project = home.0.join(".claude/projects/project");
        let dir = project.join("session/subagents");
        fs::create_dir_all(&dir).unwrap();
        fs::write(project.join("session.jsonl"), "{}\n").unwrap();
        let child = dir.join("agent-child.jsonl");
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |context| {
            let session = SessionId::parse("session").unwrap();
            let id = Id::parse("child").unwrap();
            assert_eq!(sources.child_transcript(context, &session, &id, [1; 16], None)?.status, "pending");
            let rows = [
                json!({"type":"user","timestamp":"2026-01-01T00:00:00Z","message":{"content":"first"}}),
                json!({"type":"assistant","message":{"content":[{"type":"thinking","thinking":"secret"},{"type":"tool_use","name":"Shell","input":{"command":"echo   hi","private":"DO NOT SHOW"}}]}}),
                json!({"type":"user","message":{"content":[{"type":"tool_result","content":"done","is_error":true}]}}),
            ];
            fs::write(&child, format!("{}\n{}\n{}\n{{\"type\":\"assistant\"", rows[0], rows[1], rows[2])).unwrap();
            let page = sources.child_transcript(context, &session, &id, [1; 16], None)?;
            assert_eq!(page.status, "ok");
            assert_eq!(page.entries.iter().map(|e| e.kind).collect::<Vec<_>>(), ["prompt", "tool", "result"]);
            assert_eq!(page.entries[1].text, "echo hi");
            assert_eq!(page.entries[1].name.as_deref(), Some("Shell"));
            assert_eq!(page.entries[2].error, Some(true));
            assert!(!format!("{:?}", page.entries).contains("DO NOT SHOW"));
            let cursor = page.cursor.unwrap();
            let crossed = sources.child_transcript(context, &session, &id, [2; 16], Some(&cursor))?;
            assert!(crossed.reset);
            assert_eq!(crossed.entries[0].text, "first");
            let mut out = fs::OpenOptions::new().append(true).open(&child).unwrap();
            writeln!(out, ",\"message\":{{\"content\":\"later\"}}}}").unwrap();
            drop(out);
            let next = sources.child_transcript(context, &session, &id, [1; 16], Some(&cursor))?;
            assert!(!next.reset);
            assert_eq!(next.entries.len(), 1);
            assert_eq!((next.entries[0].kind, next.entries[0].text.as_str()), ("say", "later"));
            let old = next.cursor.unwrap();
            fs::rename(&child, dir.join("old.jsonl")).unwrap();
            fs::write(&child, format!("{}\n", rows[0])).unwrap();
            let replaced = sources.child_transcript(context, &session, &id, [1; 16], Some(&old))?;
            assert!(replaced.reset);
            fs::remove_file(&child).unwrap();
            symlink(project.join("session.jsonl"), &child).unwrap();
            assert_eq!(sources.child_transcript(context, &session, &id, [1; 16], None)?.status, "unreadable");
            Ok(())
        }).await;
    }

    #[tokio::test]
    async fn continuation_skips_fragment_after_an_overlong_line() {
        let home = Temporary::new();
        let project = home.0.join(".claude/projects/project");
        let dir = project.join("session/subagents");
        fs::create_dir_all(&dir).unwrap();
        fs::write(project.join("session.jsonl"), "{}\n").unwrap();
        let child = dir.join("agent-child.jsonl");
        fs::write(&child, "").unwrap();
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |context| {
            let session = SessionId::parse("session").unwrap();
            let id = Id::parse("child").unwrap();
            let cursor = sources
                .child_transcript(context, &session, &id, [1; 16], None)?
                .cursor
                .unwrap();
            let mut out = fs::OpenOptions::new().append(true).open(&child).unwrap();
            out.write_all(&vec![b'x'; WINDOW as usize]).unwrap();
            writeln!(
                out,
                "{}",
                json!({"type":"user","message":{"content":"fabricated suffix"}})
            )
            .unwrap();
            writeln!(
                out,
                "{}",
                json!({"type":"assistant","message":{"content":"real next line"}})
            )
            .unwrap();
            drop(out);
            let first = sources.child_transcript(context, &session, &id, [1; 16], Some(&cursor))?;
            assert!(first.clipped && first.entries.is_empty());
            assert_eq!(first.cursor.as_ref().unwrap().offset(), WINDOW);
            let second =
                sources.child_transcript(context, &session, &id, [1; 16], first.cursor.as_ref())?;
            assert!(second.clipped);
            assert_eq!(second.entries.len(), 1);
            assert_eq!(second.entries[0].text, "real next line");
            Ok(())
        })
        .await;
    }

    #[tokio::test]
    async fn first_tail_retains_initial_prompt_and_latest_bounded_entries() {
        let home = Temporary::new();
        let project = home.0.join(".claude/projects/project");
        let dir = project.join("session/subagents");
        fs::create_dir_all(&dir).unwrap();
        fs::write(project.join("session.jsonl"), "{}\n").unwrap();
        let child = dir.join("agent-child.jsonl");
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |context| {
            let mut out = fs::File::create(&child).unwrap();
            writeln!(out, "{}", json!({"type":"user","message":{"content":"original instruction"}})).unwrap();
            for index in 0..1100 {
                writeln!(out, "{}", json!({"type":"assistant","message":{"content":format!("{index:04} {}", "x".repeat(1000))}})).unwrap();
            }
            drop(out);
            let session = SessionId::parse("session").unwrap();
            let id = Id::parse("child").unwrap();
            let page = sources.child_transcript(context, &session, &id, [1; 16], None)?;
            assert!(page.omitted_before);
            assert_eq!(page.entries.len(), MAX_ENTRIES);
            assert_eq!(page.entries[0].text, "original instruction");
            assert!(page.entries.last().unwrap().text.starts_with("1099 "));
            assert!(serde_json::to_vec(&page.entries).unwrap().len() < OUTPUT_BUDGET);
            assert_eq!(page.cursor.unwrap().offset(), fs::metadata(child).unwrap().len());
            Ok(())
        }).await;
    }
}
fn entry(
    kind: &'static str,
    text: &str,
    name: Option<String>,
    at: Option<String>,
    error: Option<bool>,
) -> Entry {
    let (text, truncated) = text_at_limit(text, TEXT_UNITS);
    Entry {
        kind,
        text: text.to_owned(),
        name,
        at,
        error,
        truncated,
    }
}
fn items(value: &serde_json::Value) -> Vec<Entry> {
    let message = &value["message"];
    let role = value["type"].as_str().unwrap_or("");
    if value["isMeta"] == true {
        return Vec::new();
    }
    let at = value["timestamp"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.encode_utf16().count() <= 40
                && !s.chars().any(char::is_control)
        })
        .map(str::to_owned);
    let mut output = Vec::new();
    match &message["content"] {
        serde_json::Value::String(text)
            if !text.is_empty() && (role == "user" || role == "assistant") =>
        {
            output.push(entry(
                if role == "user" { "prompt" } else { "say" },
                text,
                None,
                at,
                None,
            ))
        }
        serde_json::Value::Array(blocks) => {
            for block in blocks {
                match block["type"].as_str() {
                    Some("text") if role == "user" || role == "assistant" => {
                        if let Some(text) = block["text"].as_str().filter(|text| !text.is_empty()) {
                            output.push(entry(
                                if role == "user" { "prompt" } else { "say" },
                                text,
                                None,
                                at.clone(),
                                None,
                            ));
                        }
                    }
                    Some("tool_use") if role == "assistant" => {
                        let Some(raw_name) = block["name"].as_str() else {
                            continue;
                        };
                        let name = text_at_limit(raw_name, 64).0;
                        let name = (!name.is_empty()
                            && name.len() <= 256
                            && !name.chars().any(char::is_control))
                        .then(|| name.to_owned());
                        let text = [
                            "description",
                            "command",
                            "file_path",
                            "path",
                            "pattern",
                            "query",
                            "url",
                        ]
                        .into_iter()
                        .find_map(|key| block["input"][key].as_str().filter(|s| !s.is_empty()))
                        .unwrap_or("");
                        let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
                        let (text, shortened) = text_at_limit(&normalized, 200);
                        let mut result = entry("tool", text, name, at.clone(), None);
                        result.truncated |= shortened;
                        output.push(result);
                    }
                    Some("tool_result") if role == "user" => {
                        let content = &block["content"];
                        let text = match content {
                            serde_json::Value::String(text) => text.clone(),
                            serde_json::Value::Array(parts) => parts
                                .iter()
                                .filter(|part| part["type"] == "text")
                                .filter_map(|part| part["text"].as_str())
                                .collect::<Vec<_>>()
                                .join("\n"),
                            _ => String::new(),
                        };
                        output.push(entry(
                            "result",
                            &text,
                            None,
                            at.clone(),
                            block["is_error"].as_bool(),
                        ));
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    output
}

impl Sources {
    pub fn child_transcript(
        &self,
        context: &Context,
        session: &SessionId,
        id: &Id,
        selection: [u8; 16],
        cursor: Option<&Cursor>,
    ) -> Result<Page> {
        match self.read_child_transcript(context, session, id, selection, cursor) {
            Err(error)
                if matches!(
                    error.kind,
                    Kind::Io(_)
                        | Kind::Permissions
                        | Kind::WrongOwner
                        | Kind::Unsupported
                        | Kind::Symlink
                        | Kind::NotRegular
                        | Kind::NotDirectory
                        | Kind::InvalidPath
                        | Kind::TooLarge
                ) =>
            {
                Ok(empty("unreadable", cursor))
            }
            result => result,
        }
    }

    fn read_child_transcript(
        &self,
        context: &Context,
        session: &SessionId,
        id: &Id,
        selection: [u8; 16],
        cursor: Option<&Cursor>,
    ) -> Result<Page> {
        context.ensure_live()?;
        let mut search = Search::default();
        let filename = format!("{}.jsonl", session.as_str());
        let Some((project, parent_metadata)) =
            claude::latest(context, &mut search, &self.claude, Path::new(&filename))?
        else {
            return Ok(empty(
                if search.partial {
                    "unreadable"
                } else {
                    "pending"
                },
                cursor,
            ));
        };
        let Some(parent) = Record::open(
            context,
            &mut search,
            &project,
            Path::new(&filename),
            parent_metadata,
        )?
        else {
            return Ok(empty("unreadable", cursor));
        };
        parent.verify_size(FILE_BYTES)?;
        let Some(associated) = search.child(context, &project, Path::new(session.as_str()))? else {
            if !parent.still_named(context, &mut search)? {
                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
            }
            return Ok(empty(
                if search.partial {
                    "unreadable"
                } else {
                    "pending"
                },
                cursor,
            ));
        };
        let Some(directory) = search.child(context, &associated, Path::new("subagents"))? else {
            associated.verify_current(context)?;
            if !parent.still_named(context, &mut search)? {
                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
            }
            return Ok(empty(
                if search.partial {
                    "unreadable"
                } else {
                    "pending"
                },
                cursor,
            ));
        };
        let filename = format!("agent-{}.jsonl", id.as_str());
        let name = Path::new(&filename);
        let Some(metadata) = record_metadata(context, &mut search, &directory, name)? else {
            directory.verify_current(context)?;
            associated.verify_current(context)?;
            if !parent.still_named(context, &mut search)? {
                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
            }
            return Ok(empty(
                if search.partial {
                    "unreadable"
                } else {
                    "pending"
                },
                cursor,
            ));
        };
        let Some(record) = Record::open(context, &mut search, &directory, name, metadata)? else {
            return Ok(empty("unreadable", cursor));
        };
        record.verify_size(FILE_BYTES)?;
        let size = record.file.metadata().len;
        let valid = if let Some(cursor) = cursor {
            cursor.offset() <= size
                && child_revision(
                    context,
                    &record.file,
                    cursor.offset(),
                    session,
                    id,
                    selection,
                )? == cursor.revision()
        } else {
            false
        };
        let reset = cursor.is_some() && !valid;
        let mut start = if valid {
            cursor.unwrap().offset()
        } else {
            size.saturating_sub(WINDOW)
        };
        let mut omitted = start > 0 && !valid;
        let length = (size - start).min(WINDOW) as usize;
        let mut bytes = record.file.read_window_stable(context, start, length)?;
        let mut clipped = false;
        if valid && start > 0 && record.file.read_window_stable(context, start - 1, 1)? != b"\n" {
            let skip = bytes
                .iter()
                .position(|b| *b == b'\n')
                .map_or(bytes.len(), |n| n + 1);
            bytes.drain(..skip);
            start += skip as u64;
            clipped = true;
        }
        if omitted {
            let skip = bytes
                .iter()
                .position(|b| *b == b'\n')
                .map_or(bytes.len(), |n| n + 1);
            bytes.drain(..skip);
            start += skip as u64;
        }
        let mut output = std::collections::VecDeque::new();
        let mut budget = 0usize;
        let first_prompt = if omitted {
            let prefix_len = start.min(PREFIX) as usize;
            let prefix = record.file.read_window_stable(context, 0, prefix_len)?;
            let mut first = None;
            for line in prefix
                .split_inclusive(|byte| *byte == b'\n')
                .filter(|line| line.ends_with(b"\n"))
            {
                if line.len() <= LINE_MAX
                    && let Some(item) = parse_line(&line[..line.len() - 1])
                        .and_then(|row| items(&row).into_iter().next())
                {
                    if item.kind == "prompt" {
                        first = Some(item);
                    }
                    break;
                }
            }
            first
        } else {
            None
        };
        let mut consumed = 0usize;
        for line in bytes.split_inclusive(|byte| *byte == b'\n') {
            if !line.ends_with(b"\n") {
                break;
            }
            context.ensure_live()?;
            let values = if line.len() <= LINE_MAX + 1 {
                parse_line(&line[..line.len() - 1])
                    .map(|row| items(&row))
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            if values.len() > MAX_ENTRIES {
                clipped = true;
            }
            let line_bytes = values
                .iter()
                .try_fold(0usize, |sum, value| {
                    serde_json::to_vec(value)
                        .ok()
                        .and_then(|encoded| sum.checked_add(encoded.len() + 1))
                })
                .ok_or_else(|| Error::new(Kind::InvalidLimit, Stage::Read))?;
            if valid
                && !output.is_empty()
                && (output.len() + values.len() > MAX_ENTRIES
                    || budget + line_bytes > OUTPUT_BUDGET)
            {
                break;
            }
            for value in values {
                let length = serde_json::to_vec(&value)
                    .map_err(|_| Error::new(Kind::InvalidLimit, Stage::Read))?
                    .len()
                    + 1;
                if valid && (output.len() == MAX_ENTRIES || budget + length > OUTPUT_BUDGET) {
                    clipped = true;
                    break;
                }
                while !valid && (output.len() >= MAX_ENTRIES || budget + length > OUTPUT_BUDGET) {
                    let Some(old) = output.pop_front() else {
                        clipped = true;
                        break;
                    };
                    budget -= serde_json::to_vec(&old)
                        .map_err(|_| Error::new(Kind::InvalidLimit, Stage::Read))?
                        .len()
                        + 1;
                    omitted = true;
                }
                clipped |= value.truncated;
                budget += length;
                output.push_back(value);
            }
            consumed += line.len();
        }
        if valid && consumed == 0 && bytes.len() == WINDOW as usize {
            consumed = bytes.len();
            clipped = true;
        }
        if let Some(first) = first_prompt {
            let length = serde_json::to_vec(&first)
                .map_err(|_| Error::new(Kind::InvalidLimit, Stage::Read))?
                .len()
                + 1;
            while output.len() >= MAX_ENTRIES || budget + length > OUTPUT_BUDGET {
                let Some(old) = output.pop_front() else {
                    break;
                };
                budget -= serde_json::to_vec(&old)
                    .map_err(|_| Error::new(Kind::InvalidLimit, Stage::Read))?
                    .len()
                    + 1;
                omitted = true;
            }
            output.push_front(first);
        }
        let end = start + consumed as u64;
        let next = Cursor::new(
            end,
            child_revision(context, &record.file, end, session, id, selection)?,
        )
        .ok_or_else(|| Error::new(Kind::InvalidLimit, Stage::Read))?;
        if !record.still_named(context, &mut search)?
            || !parent.still_named(context, &mut search)?
        {
            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
        }
        directory.verify_current(context)?;
        associated.verify_current(context)?;
        if valid {
            omitted = false;
        }
        Ok(Page {
            status: "ok",
            reason: None,
            entries: output.into(),
            cursor: Some(next),
            reset,
            omitted_before: omitted,
            clipped,
        })
    }
}
