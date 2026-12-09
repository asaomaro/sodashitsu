//! Current-turn metadata from one independently verified child rollout.
use super::{Search, Sources, codex_child, conversation};
use crate::{READ_BYTES, codex_children::envelope::Envelope, timestamp};
use sodashitsu_persist::{Error, Kind, Result, Stage, file::Metadata, operation::Context};
use sodashitsu_protocol::{agent_report::SessionId, subagent_report::Id};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

const LIMIT: u64 = 512 * 1024 * 1024;
const TAIL: u64 = 256 * 1024;
const HEADER: u64 = 256 * 1024;

pub(super) fn safe_model(value: &str) -> bool {
    if value.is_empty()
        || value.encode_utf16().count() > 64
        || !value.as_bytes()[0].is_ascii_alphanumeric()
    {
        return false;
    }
    let (base, suffix) = match value.split_once('[') {
        Some((base, suffix)) => (base, Some(suffix)),
        None => (value, None),
    };
    if !base
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
    {
        return false;
    }
    match suffix {
        None => true,
        Some(suffix) => suffix.strip_suffix(']').is_some_and(|s| {
            (1..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
        }),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodexChildTurnObservation {
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
    pub has_transcript: bool,
}
#[derive(Clone)]
struct Stream {
    offset: u64,
    envelope: Envelope,
    line_bytes: usize,
    skip: bool,
    invalid: bool,
    seen_turn: bool,
    last_turn_end: u64,
    value: CodexChildTurnObservation,
}
impl Stream {
    fn new(offset: u64, skip: bool) -> Self {
        Self {
            offset,
            envelope: Envelope::for_turn(),
            line_bytes: 0,
            skip,
            invalid: false,
            seen_turn: false,
            last_turn_end: 0,
            value: CodexChildTurnObservation::default(),
        }
    }
    fn partial(&self) -> bool {
        self.line_bytes != 0 || self.skip
    }
    fn consume(&mut self, bytes: &[u8], birth: u64) {
        for piece in bytes.split_inclusive(|b| *b == b'\n') {
            if self.invalid {
                break;
            }
            let complete = piece.ends_with(b"\n");
            let line = if complete {
                &piece[..piece.len() - 1]
            } else {
                piece
            };
            self.offset += piece.len() as u64;
            self.line_bytes += line.len();
            if !self.skip && !self.envelope.feed(line) {
                self.invalid = true;
                break;
            }
            if !complete {
                continue;
            }
            if self.skip {
                self.skip = false;
            } else if self.line_bytes != 0 {
                if !self.envelope.finish_syntax() {
                    self.invalid = true;
                    break;
                }
                match self.envelope.record_type() {
                    Some("turn_context") => {
                        self.seen_turn = true;
                        self.last_turn_end = self.offset;
                        self.value = CodexChildTurnObservation::default();
                        let (at, model, effort) = self.envelope.turn_metadata();
                        let at = at
                            .and_then(|s| timestamp(&serde_json::Value::String(s.to_owned())))
                            .and_then(|ms| u64::try_from(ms).ok());
                        if at.is_some_and(|ms| ms >= birth) {
                            self.value.model = model.filter(|v| safe_model(v)).map(str::to_owned);
                            self.value.reasoning_effort = effort
                                .filter(|v| {
                                    matches!(
                                        *v,
                                        "none"
                                            | "minimal"
                                            | "low"
                                            | "medium"
                                            | "high"
                                            | "xhigh"
                                            | "max"
                                            | "ultra"
                                    )
                                })
                                .map(str::to_owned);
                        }
                    }
                    Some(
                        "session_meta"
                        | "dynamic_tools_updated"
                        | "response_item"
                        | "inter_agent_communication"
                        | "inter_agent_communication_metadata"
                        | "compacted"
                        | "token_usage_record"
                        | "world_state"
                        | "retained_context"
                        | "security_risk_score"
                        | "event_msg"
                        | "realtime_item",
                    ) => {}
                    _ => {
                        self.invalid = true;
                        break;
                    }
                }
            }
            self.envelope = Envelope::for_turn();
            self.line_bytes = 0;
        }
    }
}
fn consume_chunks(context: &Context, stream: &mut Stream, bytes: &[u8], birth: u64) -> Result<()> {
    for chunk in bytes.chunks(512 * 1024) {
        context.ensure_live()?;
        stream.consume(chunk, birth);
        if stream.invalid {
            break;
        }
    }
    Ok(())
}
#[derive(Clone, Default)]
pub struct CodexChildTurnScan {
    parent: Option<String>,
    child: Option<String>,
    birth: u64,
    metadata: Option<Metadata>,
    locator: Option<Locator>,
    primary: Option<Stream>,
    suffix: Option<Stream>,
    primary_checkpoint: Option<String>,
    suffix_checkpoint: Option<String>,
    fast_probed: bool,
}
#[derive(Clone)]
struct Locator {
    configured: PathBuf,
    root: PathBuf,
    year: OsString,
    month: OsString,
    day: OsString,
    name: OsString,
}
impl Locator {
    fn new(configured: &Path, parent: &Path, name: &Path) -> Option<Self> {
        let day = parent.file_name()?.to_os_string();
        let month_path = parent.parent()?;
        let month = month_path.file_name()?.to_os_string();
        let year_path = month_path.parent()?;
        let year = year_path.file_name()?.to_os_string();
        Some(Self {
            configured: configured.to_owned(),
            root: year_path.parent()?.to_owned(),
            year,
            month,
            day,
            name: name.file_name()?.to_os_string(),
        })
    }
}
impl CodexChildTurnScan {
    /// True only while a verified rollout still has bounded work to advance.
    pub fn needs_progress(&self) -> bool {
        let Some(metadata) = self.metadata else {
            return false;
        };
        let Some(primary) = &self.primary else {
            return false;
        };
        if primary.invalid || self.suffix.as_ref().is_some_and(|stream| stream.invalid) {
            return false;
        }
        !self.fast_probed || primary.offset < metadata.len || primary.partial()
    }
}

impl Sources {
    /// Recheck the previously verified source without reading its header or body.
    pub fn probe_codex_child_turn(
        &self,
        context: &Context,
        scan: &CodexChildTurnScan,
    ) -> Result<bool> {
        context.ensure_live()?;
        let (Some(locator), Some(expected)) = (&scan.locator, scan.metadata) else {
            return Ok(false);
        };
        if self.invalid_codex_root || self.codex.as_deref() != Some(locator.configured.as_path()) {
            return Ok(false);
        }
        let mut search = Search::default();
        let Some(root) = search.root(context, &locator.configured)? else {
            return Ok(false);
        };
        if root.path() != locator.root {
            return Ok(false);
        }
        let Some(year) = search.child(context, &root, Path::new(&locator.year))? else {
            return Ok(false);
        };
        let Some(month) = search.child(context, &year, Path::new(&locator.month))? else {
            return Ok(false);
        };
        let Some(day) = search.child(context, &month, Path::new(&locator.day))? else {
            return Ok(false);
        };
        let name = Path::new(&locator.name);
        let Some(actual) =
            super::record_metadata_with_limit(context, &mut search, &day, name, LIMIT)?
        else {
            return Ok(false);
        };
        if actual != expected {
            return Ok(false);
        }
        let Some(record) = super::Record::open_with_limit(
            context,
            &mut search,
            &day,
            name,
            actual,
            LIMIT as usize,
        )?
        else {
            return Ok(false);
        };
        if !record.still_named(context, &mut search)? {
            return Ok(false);
        }
        for directory in [&day, &month, &year, &root] {
            if search
                .available(directory.verify_current(context))?
                .is_none()
            {
                return Ok(false);
            }
        }
        context.ensure_live()?;
        Ok(!search.partial && !search.changed)
    }

    pub fn codex_child_turn(
        &self,
        context: &Context,
        parent: &SessionId,
        id: &Id,
        birth: u64,
        scan: CodexChildTurnScan,
    ) -> Result<(CodexChildTurnScan, CodexChildTurnObservation)> {
        context.ensure_live()?;
        let mut search = Search::default();
        let mut pending = Some(scan);
        let found = codex_child::visit(
            self,
            context,
            &mut search,
            parent,
            id,
            LIMIT,
            |search, record| {
                let mut scan = pending
                    .take()
                    .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Read))?;
                let metadata = record.file.metadata();
                let size = metadata.len;
                let same = scan.parent.as_deref() == Some(parent.as_str())
                    && scan.child.as_deref() == Some(id.as_str())
                    && scan.birth == birth
                    && scan.metadata.is_some_and(|old| {
                        old.identity == metadata.identity
                            && old.len <= size
                            && (old.len != size || old == metadata)
                    });
                let check =
                    |stream: &Option<Stream>, checkpoint: &Option<String>| -> Result<bool> {
                        match (stream, checkpoint) {
                            (Some(stream), Some(expected)) if stream.offset <= size => Ok(
                                conversation::revision(context, &record.file, stream.offset)?
                                    == *expected,
                            ),
                            (None, None) => Ok(true),
                            _ => Ok(false),
                        }
                    };
                if !same
                    || !check(&scan.primary, &scan.primary_checkpoint)?
                    || !check(&scan.suffix, &scan.suffix_checkpoint)?
                {
                    scan = CodexChildTurnScan {
                        parent: Some(parent.as_str().to_owned()),
                        child: Some(id.as_str().to_owned()),
                        birth,
                        metadata: None,
                        primary: Some(Stream::new(0, false)),
                        ..Default::default()
                    };
                }
                // The existing opener reads the header twice. Up to four revisions are
                // checked/written per query, each reading at most 4096-byte head + tail.
                let mut budget = READ_BYTES
                    .saturating_sub(search.bytes)
                    .saturating_sub(size.min(HEADER) as usize)
                    .saturating_sub(4 * 8192);
                if !scan.fast_probed {
                    let start = size.saturating_sub(TAIL);
                    let count = (size - start) as usize;
                    let count = count.min(budget);
                    let start = size - count as u64;
                    let tail = record.file.read_window_stable(context, start, count)?;
                    budget -= count;
                    let mut fast = Stream::new(start, start > 0);
                    consume_chunks(context, &mut fast, &tail, birth)?;
                    scan.fast_probed = true;
                    if fast.seen_turn && !fast.invalid && !fast.partial() {
                        let mut seeded = Stream::new(size, false);
                        seeded.seen_turn = true;
                        seeded.last_turn_end = fast.last_turn_end;
                        seeded.value = fast.value;
                        scan.primary = Some(seeded);
                        scan.suffix = None;
                    } else {
                        scan.suffix =
                            Some(Stream::new(size, tail.last().is_some_and(|b| *b != b'\n')));
                    }
                }
                // Reserve half for prefix so a continuously appending suffix cannot starve it.
                if let Some(suffix) = &mut scan.suffix {
                    if !suffix.invalid && suffix.offset < size {
                        let count = ((size - suffix.offset) as usize).min(budget / 2);
                        let bytes =
                            record
                                .file
                                .read_window_stable(context, suffix.offset, count)?;
                        budget -= count;
                        consume_chunks(context, suffix, &bytes, birth)?;
                    }
                }
                if let Some(primary) = &mut scan.primary {
                    if !primary.invalid && primary.offset < size {
                        let count = ((size - primary.offset) as usize).min(budget);
                        let bytes =
                            record
                                .file
                                .read_window_stable(context, primary.offset, count)?;
                        consume_chunks(context, primary, &bytes, birth)?;
                    }
                }
                if scan
                    .primary
                    .as_ref()
                    .is_some_and(|s| !s.invalid && !s.partial() && s.offset == size)
                {
                    scan.suffix = None;
                }
                scan.primary_checkpoint = scan
                    .primary
                    .as_ref()
                    .map(|s| conversation::revision(context, &record.file, s.offset))
                    .transpose()?;
                scan.suffix_checkpoint = scan
                    .suffix
                    .as_ref()
                    .map(|s| conversation::revision(context, &record.file, s.offset))
                    .transpose()?;
                if !record.still_named(context, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                scan.metadata = Some(metadata);
                scan.locator = self
                    .codex
                    .as_deref()
                    .and_then(|root| Locator::new(root, record.parent.path(), record.name));
                if scan.locator.is_none() {
                    return Ok(None);
                }
                let primary = scan.primary.as_ref().expect("initialized");
                let chosen = if primary.invalid || scan.suffix.as_ref().is_some_and(|s| s.invalid) {
                    None
                } else if !primary.partial() && primary.offset == size {
                    Some(primary)
                } else {
                    scan.suffix.as_ref().filter(|s| {
                        s.seen_turn
                            && !s.partial()
                            && s.offset == size
                            && s.last_turn_end > primary.last_turn_end
                    })
                };
                let mut observation = chosen.map(|s| s.value.clone()).unwrap_or_default();
                observation.has_transcript = true;
                Ok(Some((scan, observation)))
            },
        )?;
        context.ensure_live()?;
        if search.partial || search.changed {
            return Ok((
                CodexChildTurnScan::default(),
                CodexChildTurnObservation::default(),
            ));
        }
        Ok(found.unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::tests::{Temporary, run};
    use serde_json::json;
    use std::{fs, io::Write};
    const P: &str = "11111111-1111-4111-8111-111111111111";
    const C: &str = "22222222-2222-4222-8222-222222222222";
    const BIRTH: u64 = 1_767_225_600_000;
    fn turn(at: &str, model: &str, effort: &str) -> String {
        json!({"type":"turn_context","timestamp":at,"payload":{"model":model,"effort":effort}})
            .to_string()
    }
    #[test]
    fn stream_resets_latest_invalid_metadata_and_rejects_bad_envelopes() {
        let mut stream = Stream::new(0, false);
        let first = turn("2026-01-01T00:00:01Z", "gpt-test", "high");
        let second = turn("bad-time", "gpt-other", "medium");
        stream.consume(format!("{first}\n{second}\n").as_bytes(), BIRTH);
        assert!(stream.seen_turn && !stream.invalid && !stream.partial());
        assert_eq!(stream.value.model, None);
        assert_eq!(stream.value.reasoning_effort, None);
        stream.consume(b"{\"type\":\"unknown\"}\n", BIRTH);
        assert!(stream.invalid);
        let mut broken = Stream::new(0, false);
        broken.consume(b"{\"type\":\"event_msg\",\"payload\":{\"x\":1,}}\n", 0);
        assert!(broken.invalid);
    }
    #[test]
    fn huge_known_record_streams_without_capturing_body_and_incomplete_is_partial() {
        let mut stream = Stream::new(0, false);
        stream.consume(
            b"{\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"text\":\"",
            0,
        );
        for _ in 0..20 {
            stream.consume(&vec![b'x'; 65536], 0);
        }
        stream.consume(b"\"}}\n", 0);
        assert!(!stream.invalid && !stream.partial());
        stream.consume(
            turn("2026-01-01T00:00:01Z", "gpt-test", "high").as_bytes(),
            BIRTH,
        );
        assert!(stream.partial());
        assert!(!stream.seen_turn);
        stream.consume(b"\n", BIRTH);
        assert!(!stream.partial());
        assert_eq!(stream.value.model.as_deref(), Some("gpt-test"));
    }
    #[test]
    fn payload_precedes_type_and_large_instructions_do_not_hide_metadata() {
        let mut stream = Stream::new(0, false);
        let preordered = b"{\"payload\":{\"model\":\"gpt-real[1]\",\"effort\":\"xhigh\"},\"timestamp\":\"2026-01-01T00:00:01Z\",\"type\":\"turn_context\"}\n";
        stream.consume(preordered, BIRTH);
        assert_eq!(stream.value.model.as_deref(), Some("gpt-real[1]"));
        let line = format!(
            "{{\"type\":\"turn_context\",\"timestamp\":\"2026-01-01T00:00:01Z\",\"payload\":{{\"nested\":{{\"model\":\"fake\"}},\"instructions\":\"{}\",\"model\":\"gpt-real[1]\",\"effort\":\"xhigh\"}}}}\n",
            "x".repeat(300_000)
        );
        stream.consume(line.as_bytes(), BIRTH);
        assert!(!stream.invalid);
        assert_eq!(stream.value.model.as_deref(), Some("gpt-real[1]"));
        assert_eq!(stream.value.reasoning_effort.as_deref(), Some("xhigh"));
        let mut duplicate = Stream::new(0, false);
        duplicate.consume(
            b"{\"type\":\"turn_context\",\"payload\":{\"model\":\"a\",\"model\":\"b\"}}\n",
            0,
        );
        assert!(duplicate.invalid);
        let mut duplicate_type = Stream::new(0, false);
        duplicate_type.consume(b"{\"type\":\"event_msg\",\"type\":\"turn_context\"}\n", 0);
        assert!(duplicate_type.invalid);
        let mut bad_utf8 = Stream::new(0, false);
        bad_utf8.consume(b"{\"type\":\"event_msg\",\"x\":\"\xff\"}\n", 0);
        assert!(bad_utf8.invalid);
        let mut before = Stream::new(0, false);
        before.consume(
            format!("{}\n", turn("2025-01-01T00:00:00Z", "gpt-test", "high")).as_bytes(),
            BIRTH,
        );
        assert!(before.seen_turn);
        assert!(before.value.model.is_none());
        let mut world = Stream::new(0, false);
        world.consume(
            format!(
                "{{\"type\":\"world_state\",\"payload\":{{\"model\":\"{}\"}}}}\n",
                "x".repeat(1000)
            )
            .as_bytes(),
            0,
        );
        assert!(!world.invalid);
    }
    #[test]
    fn model_format_and_parent_envelope_are_preserved() {
        assert!(safe_model("gpt:6[test8]"));
        assert!(!safe_model(&"x".repeat(65)));
        assert!(!safe_model("a[123456789]"));
        assert!(!safe_model("gpt/name"));
        let mut parent = Envelope::default();
        assert!(parent.feed(b"{\"type\":\"response_item\",\"payload\":{\"type\":\"message\"}}"));
        assert!(parent.finish());
        let mut not_irrelevant = Envelope::default();
        assert!(not_irrelevant.feed(b"{\"type\":\"turn_context\"}"));
        assert!(!not_irrelevant.finish());
    }
    #[test]
    fn codex_home_uses_configured_root_and_rejects_relative_override() {
        let explicit = Sources::new(
            None,
            None,
            Some(std::path::PathBuf::from("/tmp/codex-config")),
        );
        assert_eq!(
            explicit.codex_home(),
            Some(std::path::Path::new("/tmp/codex-config"))
        );
        let invalid = Sources::new(
            Some(std::path::PathBuf::from("/tmp/home")),
            None,
            Some(std::path::PathBuf::from("relative")),
        );
        assert_eq!(invalid.codex_home(), None);
    }
    #[tokio::test]
    async fn probe_rejects_append_replacement_missing_and_other_source() {
        let home = Temporary::new();
        let dir = home.0.join(".codex/sessions/2026/01/01");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("rollout-2026-01-01T00-00-00-{C}.jsonl"));
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let p=SessionId::parse(P).unwrap(); let id=Id::parse(C).unwrap();
            let header=json!({"type":"session_meta","payload":{"id":C,"source":{"subagent":{"thread_spawn":{"parent_thread_id":P}}}}});
            fs::write(&path,format!("{header}\n{}\n",turn("2026-01-01T00:00:01Z","first","high"))).unwrap();
            let (scan,_)=sources.codex_child_turn(ctx,&p,&id,BIRTH,CodexChildTurnScan::default())?;
            assert!(sources.probe_codex_child_turn(ctx,&scan)?);
            let other=Sources::new(None,None,Some(std::path::PathBuf::from("/tmp/unrelated-codex")));
            assert!(!other.probe_codex_child_turn(ctx,&scan)?);
            let mut f=fs::OpenOptions::new().append(true).open(&path).unwrap(); writeln!(f,"{{}}").unwrap(); drop(f);
            assert!(!sources.probe_codex_child_turn(ctx,&scan)?);
            let (scan,_)=sources.codex_child_turn(ctx,&p,&id,BIRTH,scan)?;
            assert!(sources.probe_codex_child_turn(ctx,&scan)?);
            fs::rename(&path,path.with_extension("old")).unwrap();
            fs::write(&path,format!("{header}\n")).unwrap();
            assert!(!sources.probe_codex_child_turn(ctx,&scan)?);
            let (replacement,_)=sources.codex_child_turn(ctx,&p,&id,BIRTH,scan)?;
            assert!(sources.probe_codex_child_turn(ctx,&replacement)?);
            fs::remove_file(&path).unwrap();
            assert!(!sources.probe_codex_child_turn(ctx,&replacement)?);
            Ok(())
        }).await;
    }
    #[tokio::test]
    async fn suffix_observes_new_turn_before_prefix_finishes_and_birth_change_resets() {
        let home = Temporary::new();
        let dir = home.0.join(".codex/sessions/2026/01/01");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("rollout-2026-01-01T00-00-00-{C}.jsonl"));
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let p=SessionId::parse(P).unwrap(); let id=Id::parse(C).unwrap();
            let header=json!({"type":"session_meta","payload":{"id":C,"source":{"subagent":{"thread_spawn":{"parent_thread_id":P}}}}});
            let row=format!("{{\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"text\":\"{}\"}}}}", "x".repeat(65536));
            let mut f=fs::File::create(&path).unwrap(); writeln!(f,"{header}").unwrap();
            writeln!(f,"{}",turn("2026-01-01T00:00:01Z","old","high")).unwrap();
            for _ in 0..96 { writeln!(f,"{row}").unwrap(); } drop(f);
            let (mut scan,first)=sources.codex_child_turn(ctx,&p,&id,BIRTH,CodexChildTurnScan::default())?;
            assert!(first.has_transcript && first.model.is_none());
            let mut f=fs::OpenOptions::new().append(true).open(&path).unwrap();
            for _ in 0..64 { writeln!(f,"{row}").unwrap(); }
            writeln!(f,"{}",turn("2026-01-01T00:00:02Z","new","low")).unwrap(); drop(f);
            let size=fs::metadata(&path).unwrap().len(); let mut observed_early=false;
            for _ in 0..10 {
                let (next,value)=sources.codex_child_turn(ctx,&p,&id,BIRTH,scan)?; scan=next;
                if value.model.as_deref()==Some("new") && scan.primary.as_ref().unwrap().offset < size { observed_early=true; break; }
            }
            assert!(observed_early);
            for _ in 0..10 {
                if scan.primary.as_ref().unwrap().offset == size { break; }
                let (next,_)=sources.codex_child_turn(ctx,&p,&id,BIRTH,scan)?; scan=next;
            }
            assert_eq!(scan.primary.as_ref().unwrap().offset,size);
            let (_,reset)=sources.codex_child_turn(ctx,&p,&id,BIRTH+3000,scan)?;
            assert!(reset.has_transcript && reset.model.is_none() && reset.reasoning_effort.is_none());
            Ok(())
        }).await;
    }
    #[tokio::test]
    async fn tail_fast_path_append_reset_and_exact_relation() {
        let home = Temporary::new();
        let dir = home.0.join(".codex/sessions/2026/01/01");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("rollout-2026-01-01T00-00-00-{C}.jsonl"));
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let p=SessionId::parse(P).unwrap(); let id=Id::parse(C).unwrap();
            let header=json!({"type":"session_meta","payload":{"id":C,"source":{"subagent":{"thread_spawn":{"parent_thread_id":P}}}}});
            let mut f=fs::File::create(&path).unwrap(); writeln!(f,"{header}").unwrap();
            let row=format!("{{\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"text\":\"{}\"}}}}", "x".repeat(65536));
            for _ in 0..90 { writeln!(f,"{row}").unwrap(); }
            writeln!(f,"{}",turn("2026-01-01T00:00:01Z","gpt-test","high")).unwrap(); drop(f);
            let (scan,first)=sources.codex_child_turn(ctx,&p,&id,BIRTH,CodexChildTurnScan::default())?;
            assert!(first.has_transcript); assert_eq!(first.model.as_deref(),Some("gpt-test"));
            let mut f=fs::OpenOptions::new().append(true).open(&path).unwrap(); write!(f,"{}",turn("2026-01-01T00:00:02Z","gpt-other","low")).unwrap(); drop(f);
            let (scan,partial)=sources.codex_child_turn(ctx,&p,&id,BIRTH,scan)?; assert!(partial.has_transcript); assert!(partial.model.is_none());
            let mut f=fs::OpenOptions::new().append(true).open(&path).unwrap(); writeln!(f).unwrap(); drop(f);
            let (scan,next)=sources.codex_child_turn(ctx,&p,&id,BIRTH,scan)?; assert_eq!(next.model.as_deref(),Some("gpt-other"));
            fs::rename(&path,path.with_extension("old")).unwrap(); fs::write(&path,format!("{header}\n{}\n",turn("2026-01-01T00:00:03Z","replacement","medium"))).unwrap();
            let (_,replacement)=sources.codex_child_turn(ctx,&p,&id,BIRTH,scan)?; assert_eq!(replacement.model.as_deref(),Some("replacement"));
            let wrong=SessionId::parse("33333333-3333-4333-8333-333333333333").unwrap();
            let (_,denied)=sources.codex_child_turn(ctx,&wrong,&id,BIRTH,CodexChildTurnScan::default())?; assert!(!denied.has_transcript);
            Ok(())
        }).await;
    }
}
