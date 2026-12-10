//! Incremental numeric scan of the verified child record, owned by one selection.
use super::{Record, Search, Sources, record_metadata};
use crate::{READ_BYTES, child_usage::Accumulator, parse_line};
use sodashitsu_persist::{Error, Kind, Result, Stage, operation::Context};
use sodashitsu_protocol::{
    agent_conversation::FILE_BYTES,
    agent_report::{ReportedEngine, SessionId},
    child_usage::Usage,
    subagent_report::Id,
};
use std::path::Path;

const CHILD_LIMIT: u64 = 512 * 1024 * 1024;
const LINE_LIMIT: usize = 256 * 1024;

#[derive(Clone, Default)]
pub struct ChildUsageScan {
    offset: u64,
    checkpoint: Option<String>,
    skipping: bool,
    replaced: bool,
    accumulator: Accumulator,
}

impl ChildUsageScan {
    pub fn replaced(&self) -> bool {
        self.replaced
    }
}

impl Sources {
    /// A failure never mutates the caller's previous numeric scan.
    pub fn child_usage(
        &self,
        context: &Context,
        session: &SessionId,
        id: &Id,
        started_at: u64,
        scan: ChildUsageScan,
    ) -> Result<(ChildUsageScan, Option<Usage>)> {
        let mut pending = Some(scan);
        let (result, search_partial) = self.with_conversation_record(
            context,
            ReportedEngine::Core(sodashitsu_protocol::agent_report::Engine::Claude),
            session,
            FILE_BYTES,
            |search, parent| {
                read_child(
                    context,
                    search,
                    parent,
                    session,
                    id,
                    started_at,
                    pending
                        .take()
                        .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Read))?,
                )
            },
        )?;
        let Some((mut scan, mut usage)) = result.flatten() else {
            return Ok((ChildUsageScan::default(), None));
        };
        if search_partial {
            scan.accumulator.mark_partial();
            if let Some(value) = &mut usage {
                value.partial = true;
            }
        }
        Ok((scan, usage))
    }
}

fn read_child(
    context: &Context,
    search: &mut Search,
    parent: Record<'_, '_>,
    session: &SessionId,
    id: &Id,
    started_at: u64,
    mut scan: ChildUsageScan,
) -> Result<Option<(ChildUsageScan, Option<Usage>)>> {
    let Some(associated) = search.child(context, parent.parent, Path::new(session.as_str()))?
    else {
        if !parent.still_named(context, search)? {
            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
        }
        return Ok(None);
    };
    let Some(directory) = search.child(context, &associated, Path::new("subagents"))? else {
        associated.verify_current(context)?;
        if !parent.still_named(context, search)? {
            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
        }
        return Ok(None);
    };
    let name = format!("agent-{}.jsonl", id.as_str());
    let Some(metadata) = record_metadata(context, search, &directory, Path::new(&name))? else {
        directory.verify_current(context)?;
        associated.verify_current(context)?;
        if !parent.still_named(context, search)? {
            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
        }
        return Ok(None);
    };
    let Some(record) = Record::open(context, search, &directory, Path::new(&name), metadata)?
    else {
        return Ok(None);
    };
    record.verify_size(CHILD_LIMIT)?;
    let size = record.file.metadata().len;
    let valid = scan.offset <= size
        && match &scan.checkpoint {
            Some(expected) => {
                super::conversation::revision(context, &record.file, scan.offset)? == *expected
            }
            None => scan.offset == 0,
        };
    scan.replaced = !valid;
    if !valid {
        scan = ChildUsageScan {
            replaced: true,
            ..Default::default()
        };
    }
    let length = (size - scan.offset).min(READ_BYTES as u64) as usize;
    let bytes = record
        .file
        .read_window_stable(context, scan.offset, length)?;
    let consumed = scan_lines(context, &bytes, &mut scan.skipping, |row| {
        if let Some(row) = row {
            scan.accumulator.record(&row, id.as_str(), started_at);
        } else {
            scan.accumulator.mark_partial();
        }
    })?;
    scan.offset += consumed as u64;
    scan.checkpoint = Some(super::conversation::revision(
        context,
        &record.file,
        scan.offset,
    )?);
    if !record.still_named(context, search)? || !parent.still_named(context, search)? {
        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
    }
    directory.verify_current(context)?;
    associated.verify_current(context)?;
    let scanning = scan.offset < size || scan.skipping;
    let usage = scan.accumulator.usage(scanning);
    Ok(Some((scan, usage)))
}

/// Consume complete records, keeping an overlong fragment in skip mode across reads.
pub(super) fn scan_lines(
    context: &Context,
    bytes: &[u8],
    skipping: &mut bool,
    mut record: impl FnMut(Option<serde_json::Value>),
) -> Result<usize> {
    let mut consumed = 0usize;
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        context.ensure_live()?;
        let complete = line.ends_with(b"\n");
        if *skipping {
            consumed += line.len();
            if complete {
                *skipping = false;
            }
            continue;
        }
        if !complete {
            if line.len() > LINE_LIMIT {
                record(None);
                *skipping = true;
                consumed += line.len();
            }
            break;
        }
        consumed += line.len();
        if line.len() > LINE_LIMIT + 1 {
            record(None);
            continue;
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        record(parse_line(&line[..line.len() - 1]));
    }
    Ok(consumed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::tests::{Temporary, run};
    use serde_json::json;
    use std::{fs, io::Write};

    #[tokio::test]
    async fn long_record_scans_past_budget_and_skips_long_line_fragments() {
        let home = Temporary::new();
        let project = home.0.join(".claude/projects/project");
        let directory = project.join("session/subagents");
        fs::create_dir_all(&directory).unwrap();
        fs::write(project.join("session.jsonl"), "{}\n").unwrap();
        let path = directory.join("agent-child.jsonl");
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |context| {
            let session = SessionId::parse("session").unwrap();
            let child = Id::parse("child").unwrap();
            let mut file = fs::File::create(&path).unwrap();
            let row = |id: &str, n| json!({"type":"assistant","timestamp":"2026-01-01T00:00:01Z","message":{"id":id,"usage":{"input_tokens":n,"output_tokens":2,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}});
            writeln!(file, "{}", row("first", 7)).unwrap();
            file.write_all(&vec![b'x'; READ_BYTES + 200]).unwrap();
            writeln!(file).unwrap();
            writeln!(file, "{}", row("tail", 3)).unwrap();
            drop(file);
            let (scan, first) = sources.child_usage(context, &session, &child, 1_767_225_600_000, ChildUsageScan::default())?;
            let first = first.unwrap();
            assert!(first.scanning && first.partial);
            assert_eq!(first.tokens.unwrap().input, Some(7));
            let (_, second) = sources.child_usage(context, &session, &child, 1_767_225_600_000, scan)?;
            let second = second.unwrap();
            assert!(!second.scanning && second.partial);
            assert_eq!(second.tokens.unwrap().input, Some(10));
            Ok(())
        }).await;
    }

    #[tokio::test]
    async fn incremental_scan_waits_for_complete_lines_and_resets_replaced_record() {
        let home = Temporary::new();
        let project = home.0.join(".claude/projects/project");
        let directory = project.join("session/subagents");
        fs::create_dir_all(&directory).unwrap();
        fs::write(project.join("session.jsonl"), "{}\n").unwrap();
        let path = directory.join("agent-child.jsonl");
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |context| {
            let session = SessionId::parse("session").unwrap();
            let child = Id::parse("child").unwrap();
            let row = |id: &str, n| json!({"type":"assistant","timestamp":"2026-01-01T00:00:01Z","message":{"id":id,"usage":{"input_tokens":n,"output_tokens":2,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}).to_string();
            fs::write(&path, format!("{}\n{}", row("a", 7), row("b", 3))).unwrap();
            let (scan, first) = sources.child_usage(context, &session, &child, 1_767_225_600_000, ChildUsageScan::default())?;
            assert_eq!(first.unwrap().tokens.unwrap().input, Some(7));
            let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
            writeln!(file).unwrap(); drop(file);
            let (scan, second) = sources.child_usage(context, &session, &child, 1_767_225_600_000, scan)?;
            assert_eq!(second.unwrap().tokens.unwrap().input, Some(10));
            fs::rename(&path, directory.join("old.jsonl")).unwrap();
            fs::write(&path, format!("{}\n", row("new", 4))).unwrap();
            let (scan, replacement) = sources.child_usage(context, &session, &child, 1_767_225_600_000, scan)?;
            assert!(scan.replaced());
            assert_eq!(replacement.unwrap().tokens.unwrap().input, Some(4));
            Ok(())
        }).await;
    }
}
