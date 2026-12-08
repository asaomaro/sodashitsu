//! Bounded reads of a selected child whose rollout proves its parent relation.
use super::{Record, Search, Sources, child_transcript, child_usage, codex, conversation};
use crate::{READ_BYTES, codex_child_usage::CodexAccumulator, parse_line};
use sodashitsu_persist::{Error, Kind, Result, Stage, file::Metadata, operation::Context};
use sodashitsu_protocol::{
    agent_conversation::{Cursor, FILE_BYTES},
    agent_report::SessionId,
    child_transcript::{Entry, Page},
    child_usage::Usage,
    subagent_report::Id,
};
use std::path::{Path, PathBuf};

const HEADER: u64 = 256 * 1024;
const USAGE_LIMIT: u64 = 512 * 1024 * 1024;

/// Server-owned proof for a control target. Never serialize this value or expose its path to clients.
#[derive(Clone)]
pub struct CodexChildControl {
    configured_root: PathBuf,
    path: PathBuf,
    metadata: Metadata,
    parent: String,
    child: String,
}
impl CodexChildControl {
    /// Canonical selected rollout path, only for the internal control transport.
    pub fn file_path(&self) -> &Path {
        &self.path
    }
}

#[derive(Clone, Default)]
pub struct CodexChildUsageScan {
    parent: Option<String>,
    child: Option<String>,
    birth: u64,
    offset: u64,
    checkpoint: Option<String>,
    skipping: bool,
    replaced: bool,
    accumulator: Option<CodexAccumulator>,
}
impl CodexChildUsageScan {
    pub fn replaced(&self) -> bool {
        self.replaced
    }
}

fn header(
    context: &Context,
    record: &Record<'_, '_>,
    limit: u64,
) -> Result<Option<serde_json::Value>> {
    let bytes = record.file.read_window_stable(
        context,
        0,
        record.file.metadata().len.min(limit) as usize,
    )?;
    let Some(end) = bytes.iter().position(|b| *b == b'\n') else {
        return Ok(None);
    };
    Ok(parse_line(&bytes[..end]))
}

pub(super) fn visit<T>(
    sources: &Sources,
    context: &Context,
    search: &mut Search,
    parent: &SessionId,
    id: &Id,
    limit: u64,
    mut read: impl FnMut(&mut Search, Record<'_, '_>) -> Result<Option<T>>,
) -> Result<Option<T>> {
    if sources.invalid_codex_root
        || !codex::uuid_name(parent.as_str())
        || parent.as_str() == id.as_str()
    {
        return Ok(None);
    }
    let selected = codex::visit_with_header_limit(
        context,
        search,
        sources.codex.as_deref(),
        id.as_str(),
        limit,
        HEADER,
        |search, record| {
            let Some(row) = header(context, &record, HEADER)? else {
                return Ok(Some(None));
            };
            if row["type"] != "session_meta"
                || row["payload"]["id"].as_str() != Some(id.as_str())
                || row["payload"]["source"]["subagent"]["thread_spawn"]["parent_thread_id"].as_str()
                    != Some(parent.as_str())
            {
                return Ok(Some(None));
            }
            Ok(Some(read(search, record)?))
        },
    )?;
    Ok(selected.flatten())
}

impl Sources {
    /// Open the current first child locator and prove the exact provider relation.
    pub fn codex_child_control(
        &self,
        context: &Context,
        parent: &SessionId,
        id: &Id,
    ) -> Result<Option<CodexChildControl>> {
        context.ensure_live()?;
        let Some(root) = self.codex.as_ref().filter(|_| !self.invalid_codex_root) else {
            return Ok(None);
        };
        let mut search = Search::default();
        let found = visit(
            self,
            context,
            &mut search,
            parent,
            id,
            FILE_BYTES,
            |search, record| {
                let metadata = record.file.metadata();
                let path = record.parent.path().join(record.name);
                if !record.still_named(context, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                Ok(Some(CodexChildControl {
                    configured_root: root.clone(),
                    path,
                    metadata,
                    parent: parent.as_str().to_owned(),
                    child: id.as_str().to_owned(),
                }))
            },
        )?;
        context.ensure_live()?;
        if search.partial || search.changed {
            return Ok(None);
        }
        Ok(found)
    }

    /// Reselect the first verified locator; never fall back to an older matching file.
    pub fn verify_codex_child_control(
        &self,
        context: &Context,
        parent: &SessionId,
        id: &Id,
        target: &CodexChildControl,
    ) -> Result<bool> {
        context.ensure_live()?;
        if target.parent != parent.as_str()
            || target.child != id.as_str()
            || self.codex.as_deref() != Some(target.configured_root.as_path())
            || self.invalid_codex_root
        {
            return Ok(false);
        }
        Ok(self
            .codex_child_control(context, parent, id)?
            .is_some_and(|current| {
                current.path == target.path
                    && current.metadata == target.metadata
                    && current.configured_root == target.configured_root
            }))
    }
}

fn codex_items(row: &serde_json::Value) -> Vec<Entry> {
    if row["type"] != "response_item" || row["payload"]["type"] != "message" {
        return Vec::new();
    }
    let payload = &row["payload"];
    let kind = match payload["role"].as_str() {
        Some("user") => "prompt",
        Some("assistant") => "say",
        _ => return Vec::new(),
    };
    let at = row["timestamp"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.encode_utf16().count() <= 40
                && !s.chars().any(char::is_control)
        })
        .map(str::to_owned);
    payload["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| {
            if !matches!(block["type"].as_str(), Some("input_text" | "output_text")) {
                return None;
            }
            let text = block["text"].as_str().filter(|s| !s.is_empty())?;
            Some(child_transcript::entry(kind, text, None, at.clone(), None))
        })
        .collect()
}

impl Sources {
    pub fn codex_child_transcript(
        &self,
        context: &Context,
        parent: &SessionId,
        id: &Id,
        selection: [u8; 16],
        cursor: Option<&Cursor>,
    ) -> Result<Page> {
        let result: Result<Page> = (|| {
            context.ensure_live()?;
            let mut search = Search::default();
            let page = visit(
                self,
                context,
                &mut search,
                parent,
                id,
                FILE_BYTES,
                |search, record| {
                    child_transcript::page(
                        context,
                        search,
                        &record,
                        parent,
                        id.as_str(),
                        selection,
                        cursor,
                        codex_items,
                    )
                    .map(Some)
                },
            )?;
            context.ensure_live()?;
            if search.partial || search.changed {
                return Ok(child_transcript::empty("unreadable", cursor));
            }
            Ok(page.unwrap_or_else(|| child_transcript::empty("pending", cursor)))
        })();
        match result {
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
                Ok(child_transcript::empty("unreadable", cursor))
            }
            result => result,
        }
    }

    pub fn codex_child_usage(
        &self,
        context: &Context,
        parent: &SessionId,
        id: &Id,
        birth: u64,
        scan: CodexChildUsageScan,
    ) -> Result<(CodexChildUsageScan, Option<Usage>)> {
        context.ensure_live()?;
        let mut search = Search::default();
        let mut pending = Some(scan);
        let result = visit(
            self,
            context,
            &mut search,
            parent,
            id,
            USAGE_LIMIT,
            |search, record| {
                let mut scan = pending
                    .take()
                    .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Read))?;
                let same = scan.parent.as_deref() == Some(parent.as_str())
                    && scan.child.as_deref() == Some(id.as_str())
                    && scan.birth == birth;
                let size = record.file.metadata().len;
                let valid = same
                    && scan.offset <= size
                    && match &scan.checkpoint {
                        Some(expected) => {
                            conversation::revision(context, &record.file, scan.offset)? == *expected
                        }
                        None => scan.offset == 0,
                    };
                scan.replaced = false;
                if !valid {
                    let replaced = same && scan.checkpoint.is_some();
                    scan = CodexChildUsageScan {
                        parent: Some(parent.as_str().to_owned()),
                        child: Some(id.as_str().to_owned()),
                        birth,
                        replaced,
                        accumulator: Some(CodexAccumulator::new(id.as_str(), birth)),
                        ..Default::default()
                    };
                }
                let length = (size - scan.offset).min(READ_BYTES as u64) as usize;
                let bytes = record
                    .file
                    .read_window_stable(context, scan.offset, length)?;
                let accumulator = scan
                    .accumulator
                    .as_mut()
                    .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Read))?;
                let consumed =
                    child_usage::scan_lines(context, &bytes, &mut scan.skipping, |row| {
                        if let Some(row) = row {
                            accumulator.record(&row);
                        } else {
                            accumulator.mark_partial();
                        }
                    })?;
                scan.offset += consumed as u64;
                scan.checkpoint = Some(conversation::revision(context, &record.file, scan.offset)?);
                if !record.still_named(context, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                let scanning = scan.offset < size || scan.skipping;
                let usage = scan
                    .accumulator
                    .as_ref()
                    .expect("initialized")
                    .usage(scanning);
                Ok(Some((scan, usage)))
            },
        )?;
        context.ensure_live()?;
        if search.partial || search.changed {
            return Ok((CodexChildUsageScan::default(), None));
        }
        Ok(result.unwrap_or_default())
    }

    pub fn verify_codex_parent(
        &self,
        context: &Context,
        parent: &SessionId,
        expected_cwd: &Path,
        expected: Metadata,
    ) -> Result<bool> {
        context.ensure_live()?;
        if self.invalid_codex_root || !expected_cwd.is_absolute() {
            return Ok(false);
        }
        let mut search = Search::default();
        let found = codex::visit(
            context,
            &mut search,
            self.codex.as_deref(),
            parent.as_str(),
            USAGE_LIMIT,
            |search, record| {
                if record.file.metadata() != expected {
                    return Ok(Some(false));
                }
                let Some(row) = header(context, &record, codex::HEADER_BYTES)? else {
                    return Ok(Some(false));
                };
                if row["type"] != "session_meta"
                    || row["payload"]["id"].as_str() != Some(parent.as_str())
                    || row["payload"]["cwd"].as_str().map(Path::new) != Some(expected_cwd)
                {
                    return Ok(Some(false));
                }
                if !record.still_named(context, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                Ok(Some(true))
            },
        )?;
        context.ensure_live()?;
        Ok(found == Some(true) && !search.partial && !search.changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::{
        CodexParentScan,
        tests::{Temporary, run},
    };
    use serde_json::json;
    use std::{fs, io::Write, os::unix::fs::symlink};
    const P: &str = "11111111-1111-4111-8111-111111111111";
    const C: &str = "22222222-2222-4222-8222-222222222222";
    const OTHER: &str = "33333333-3333-4333-8333-333333333333";
    const BIRTH: u64 = 1_767_225_600_000;
    fn child_header(parent: &str, padding: usize) -> String {
        json!({"type":"session_meta","payload":{"id":C,"padding":"x".repeat(padding),"source":{"subagent":{"thread_spawn":{"parent_thread_id":parent}}}}}).to_string()
    }
    fn text(role: &str, message: &str) -> String {
        json!({"type":"response_item","timestamp":"2026-01-01T00:00:01Z","payload":{"type":"message","role":role,"content":[{"type":"input_text","text":message},{"type":"image","text":"SECRET"}]}}).to_string()
    }
    fn token(id: &str, input: u64) -> String {
        json!({"type":"token_usage_record","timestamp":"2026-01-01T00:00:01Z","payload":{"thread_id":C,"response_id":id,"usage":{"input_tokens":input,"cached_input_tokens":0,"output_tokens":2,"total_tokens":input+2,"reasoning_output_tokens":1}}}).to_string()
    }
    fn setup(
        home: &Temporary,
    ) -> (
        Sources,
        std::path::PathBuf,
        std::path::PathBuf,
        std::path::PathBuf,
    ) {
        let dir = home.0.join(".codex/sessions/2026/01/01");
        fs::create_dir_all(&dir).unwrap();
        let cwd = home.0.join("project");
        fs::create_dir_all(&cwd).unwrap();
        let parent = dir.join(format!("rollout-2026-01-01T00-00-00-{P}.jsonl"));
        let child = dir.join(format!("rollout-2026-01-01T00-00-00-{C}.jsonl"));
        fs::write(
            &parent,
            format!(
                "{}\n{}\n",
                json!({"type":"session_meta","payload":{"id":P,"cwd":cwd}}),
                json!({"type":"event_msg","timestamp":"2026-01-01T00:00:01Z","payload":{"type":"item_completed","thread_id":P,"item":{"type":"SubAgentActivity","id":"start","agent_thread_id":C,"kind":"started"}}})
            ),
        )
        .unwrap();
        (
            Sources::new(Some(home.0.clone()), None, None),
            parent,
            child,
            cwd,
        )
    }
    #[tokio::test]
    async fn control_target_is_bound_to_relation_current_file_and_metadata() {
        let home = Temporary::new();
        let (sources, _parent, path, _cwd) = setup(&home);
        run(move |ctx| {
            let p = SessionId::parse(P).unwrap();
            let other = SessionId::parse(OTHER).unwrap();
            let id = Id::parse(C).unwrap();
            fs::write(&path, format!("{}\n", child_header(P, 0))).unwrap();
            let target = sources.codex_child_control(ctx, &p, &id)?.unwrap();
            assert_eq!(target.file_path(), path.as_path());
            assert!(sources.verify_codex_child_control(ctx, &p, &id, &target)?);
            assert!(!sources.verify_codex_child_control(ctx, &other, &id, &target)?);
            let mut f = fs::OpenOptions::new().append(true).open(&path).unwrap();
            writeln!(f, "{{}}").unwrap();
            drop(f);
            assert!(!sources.verify_codex_child_control(ctx, &p, &id, &target)?);
            let appended = sources.codex_child_control(ctx, &p, &id)?.unwrap();
            fs::rename(&path, path.with_extension("old")).unwrap();
            fs::write(&path, format!("{}\n", child_header(P, 0))).unwrap();
            assert!(!sources.verify_codex_child_control(ctx, &p, &id, &appended)?);
            let replacement = sources.codex_child_control(ctx, &p, &id)?.unwrap();
            fs::write(&path, format!("{}\n", child_header(OTHER, 0))).unwrap();
            assert!(!sources.verify_codex_child_control(ctx, &p, &id, &replacement)?);
            assert!(sources.codex_child_control(ctx, &p, &id)?.is_none());
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn control_does_not_fall_back_to_older_same_id_locator() {
        let home = Temporary::new();
        let (sources, _parent, path, _cwd) = setup(&home);
        run(move |ctx| {
            let p = SessionId::parse(P).unwrap();
            let id = Id::parse(C).unwrap();
            fs::write(&path, format!("{}\n", child_header(P, 0))).unwrap();
            let target = sources.codex_child_control(ctx, &p, &id)?.unwrap();
            let newer = path.parent().unwrap().parent().unwrap().join("02");
            fs::create_dir_all(&newer).unwrap();
            let newer_path = newer.join(format!("rollout-2026-01-02T00-00-00-{C}.jsonl"));
            fs::write(&newer_path, format!("{}\n", child_header(OTHER, 0))).unwrap();
            assert!(!sources.verify_codex_child_control(ctx, &p, &id, &target)?);
            assert!(sources.codex_child_control(ctx, &p, &id)?.is_none());
            fs::write(&newer_path, format!("{}\n", child_header(P, 0))).unwrap();
            assert!(!sources.verify_codex_child_control(ctx, &p, &id, &target)?);
            let new_target = sources.codex_child_control(ctx, &p, &id)?.unwrap();
            assert_eq!(new_target.file_path(), newer_path.as_path());
            assert!(sources.verify_codex_child_control(ctx, &p, &id, &new_target)?);
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn transcript_relation_projection_append_replacement_and_links() {
        let home = Temporary::new();
        let (sources, _parent, path, _cwd) = setup(&home);
        run(move |ctx| {
            let p = SessionId::parse(P).unwrap();
            let other = SessionId::parse(OTHER).unwrap();
            let id = Id::parse(C).unwrap();
            assert_eq!(
                sources
                    .codex_child_transcript(ctx, &p, &id, [1; 16], None)?
                    .status,
                "pending"
            );
            fs::write(
                &path,
                format!(
                    "{}\n{}\n{}\n",
                    child_header(P, 70_000),
                    text("user", "hello"),
                    json!({"type":"response_item","payload":{"type":"reasoning","secret":"SECRET"}})
                ),
            )
            .unwrap();
            let page = sources.codex_child_transcript(ctx, &p, &id, [1; 16], None)?;
            assert_eq!(page.status, "ok");
            assert_eq!(page.entries.len(), 1);
            assert_eq!(page.entries[0].text, "hello");
            assert!(!format!("{:?}", page.entries).contains("SECRET"));
            assert_ne!(
                sources
                    .codex_child_transcript(ctx, &other, &id, [1; 16], None)?
                    .status,
                "ok"
            );
            let cursor = page.cursor.unwrap();
            assert!(
                sources
                    .codex_child_transcript(ctx, &p, &id, [2; 16], Some(&cursor))?
                    .reset
            );
            let mut out = fs::OpenOptions::new().append(true).open(&path).unwrap();
            write!(out, "{}", text("assistant", "later")).unwrap();
            drop(out);
            let partial = sources.codex_child_transcript(ctx, &p, &id, [1; 16], Some(&cursor))?;
            assert!(partial.entries.is_empty());
            let mut out = fs::OpenOptions::new().append(true).open(&path).unwrap();
            writeln!(out).unwrap();
            drop(out);
            let next = sources.codex_child_transcript(ctx, &p, &id, [1; 16], Some(&cursor))?;
            assert_eq!(next.entries[0].text, "later");
            let old = next.cursor.unwrap();
            fs::rename(&path, path.with_extension("old")).unwrap();
            fs::write(
                &path,
                format!("{}\n{}\n", child_header(P, 0), text("user", "new")),
            )
            .unwrap();
            assert!(
                sources
                    .codex_child_transcript(ctx, &p, &id, [1; 16], Some(&old))?
                    .reset
            );
            fs::remove_file(&path).unwrap();
            symlink(path.with_extension("old"), &path).unwrap();
            assert_ne!(
                sources
                    .codex_child_transcript(ctx, &p, &id, [1; 16], None)?
                    .status,
                "ok"
            );
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn usage_continues_and_parent_reopens_exact_metadata() {
        let home = Temporary::new();
        let (sources, parent, path, cwd) = setup(&home);
        run(move |ctx| {
            let p = SessionId::parse(P).unwrap();
            let id = Id::parse(C).unwrap();
            let (_, page) = sources.codex_children(ctx, &p, &cwd, CodexParentScan::default())?;
            let metadata = page.metadata.unwrap();
            assert!(sources.verify_codex_parent(ctx, &p, &cwd, metadata)?);
            assert!(!sources.verify_codex_parent(ctx, &p, Path::new("/wrong"), metadata)?);
            fs::write(
                &path,
                format!(
                    "{}\n{}\n{}",
                    child_header(P, 0),
                    token("a", 7),
                    token("b", 3)
                ),
            )
            .unwrap();
            let (scan, first) =
                sources.codex_child_usage(ctx, &p, &id, BIRTH, CodexChildUsageScan::default())?;
            assert_eq!(first.unwrap().tokens.unwrap().input, Some(7));
            let mut out = fs::OpenOptions::new().append(true).open(&path).unwrap();
            writeln!(out).unwrap();
            drop(out);
            let (scan, next) = sources.codex_child_usage(ctx, &p, &id, BIRTH, scan)?;
            assert_eq!(next.unwrap().tokens.unwrap().input, Some(10));
            fs::rename(&path, path.with_extension("old")).unwrap();
            fs::write(
                &path,
                format!("{}\n{}\n", child_header(P, 0), token("c", 4)),
            )
            .unwrap();
            let (scan, next) = sources.codex_child_usage(ctx, &p, &id, BIRTH, scan)?;
            assert!(scan.replaced());
            assert_eq!(next.unwrap().tokens.unwrap().input, Some(4));
            let (_, reset) = sources.codex_child_usage(ctx, &p, &id, BIRTH + 2000, scan)?;
            assert!(reset.is_none());
            let mut out = fs::OpenOptions::new().append(true).open(parent).unwrap();
            writeln!(out, "{{}}").unwrap();
            drop(out);
            assert!(!sources.verify_codex_parent(ctx, &p, &cwd, metadata)?);
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn rejects_long_header_wrong_relation_and_hardlink() {
        let home = Temporary::new();
        let (sources, _parent, path, _cwd) = setup(&home);
        run(move |ctx| {
            let p = SessionId::parse(P).unwrap();
            let id = Id::parse(C).unwrap();
            fs::write(&path, format!("{}\n", child_header(OTHER, 0))).unwrap();
            assert_ne!(
                sources
                    .codex_child_transcript(ctx, &p, &id, [1; 16], None)?
                    .status,
                "ok"
            );
            fs::write(&path, format!("{}\n", child_header(P, 256 * 1024))).unwrap();
            assert_ne!(
                sources
                    .codex_child_transcript(ctx, &p, &id, [1; 16], None)?
                    .status,
                "ok"
            );
            fs::write(&path, format!("{}\n", child_header(P, 0))).unwrap();
            fs::hard_link(&path, path.with_extension("link")).unwrap();
            assert_ne!(
                sources
                    .codex_child_transcript(ctx, &p, &id, [1; 16], None)?
                    .status,
                "ok"
            );
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn usage_skips_long_line_over_read_budget() {
        let home = Temporary::new();
        let (sources, _parent, path, _cwd) = setup(&home);
        run(move |ctx| {
            let p = SessionId::parse(P).unwrap();
            let id = Id::parse(C).unwrap();
            let mut out = fs::File::create(&path).unwrap();
            writeln!(out, "{}", child_header(P, 0)).unwrap();
            writeln!(out, "{}", token("a", 7)).unwrap();
            out.write_all(&vec![b'x'; READ_BYTES + 200]).unwrap();
            writeln!(out).unwrap();
            writeln!(out, "{}", token("b", 3)).unwrap();
            drop(out);
            let (scan, first) =
                sources.codex_child_usage(ctx, &p, &id, BIRTH, CodexChildUsageScan::default())?;
            let first = first.unwrap();
            assert!(first.scanning && first.partial);
            assert_eq!(first.tokens.unwrap().input, Some(7));
            let (_, next) = sources.codex_child_usage(ctx, &p, &id, BIRTH, scan)?;
            let next = next.unwrap();
            assert!(!next.scanning && next.partial);
            assert_eq!(next.tokens.unwrap().input, Some(10));
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn newest_same_id_controls_relation_and_parent_reverification() {
        let home = Temporary::new();
        let (sources, _parent, child, cwd) = setup(&home);
        run(move |ctx| {
            let p = SessionId::parse(P).unwrap();
            let id = Id::parse(C).unwrap();
            fs::write(
                &child,
                format!("{}\n{}\n", child_header(P, 0), text("user", "old secret")),
            )
            .unwrap();
            let (_, parent_page) =
                sources.codex_children(ctx, &p, &cwd, CodexParentScan::default())?;
            let old_metadata = parent_page.metadata.unwrap();
            let newer = child.parent().unwrap().parent().unwrap().join("02");
            fs::create_dir_all(&newer).unwrap();
            let newer_child = newer.join(format!("rollout-2026-01-02T00-00-00-{C}.jsonl"));
            fs::write(
                &newer_child,
                format!("{}\n{}\n", child_header(OTHER, 0), text("user", "wrong")),
            )
            .unwrap();
            assert_ne!(
                sources
                    .codex_child_transcript(ctx, &p, &id, [1; 16], None)?
                    .status,
                "ok"
            );
            let (_, usage) =
                sources.codex_child_usage(ctx, &p, &id, 0, CodexChildUsageScan::default())?;
            assert!(usage.is_none());
            let newer_parent = newer.join(format!("rollout-2026-01-02T00-00-00-{P}.jsonl"));
            fs::write(
                &newer_parent,
                format!(
                    "{}\n",
                    json!({"type":"session_meta","payload":{"id":P,"cwd":cwd}})
                ),
            )
            .unwrap();
            assert!(!sources.verify_codex_parent(ctx, &p, &cwd, old_metadata)?);
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn zero_birth_is_a_valid_epoch() {
        let home = Temporary::new();
        let (sources, _parent, path, _cwd) = setup(&home);
        run(move |ctx| {
            let p = SessionId::parse(P).unwrap();
            let id = Id::parse(C).unwrap();
            fs::write(
                &path,
                format!("{}\n{}\n", child_header(P, 0), token("a", 7)),
            )
            .unwrap();
            let (_, usage) =
                sources.codex_child_usage(ctx, &p, &id, 0, CodexChildUsageScan::default())?;
            assert_eq!(usage.unwrap().tokens.unwrap().input, Some(7));
            Ok(())
        })
        .await;
    }
    #[test]
    fn codex_projector_exposes_only_text_blocks() {
        let row = json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"ok"},{"type":"input_text","text":"also"},{"type":"tool_use","text":"SECRET"}]}});
        let entries = codex_items(&row);
        assert_eq!(entries.len(), 2);
        assert!(!format!("{entries:?}").contains("SECRET"));
    }
}
