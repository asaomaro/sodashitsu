use super::*;
use crate::source::tests::{Temporary, run};
use serde_json::json;
use sodashitsu_persist::operation::{OperationPool, Outcome};
use sodashitsu_protocol::agent_usage::State;
use std::{
    fs::{self, File, FileTimes, OpenOptions},
    io::{Seek, SeekFrom, Write},
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};

const ID: &str = "f273b50f-f048-4947-81e0-68c86d4f239d";
const OTHER: &str = "f273b50f-f048-4947-81e0-68c86d4f239e";

fn path(home: &Path, id: &str) -> PathBuf {
    let root = home.join(".copilot/session-state").join(id);
    fs::create_dir_all(&root).unwrap();
    root.join("events.jsonl")
}

fn header(id: &str) -> String {
    json!({"type":"session.start","data":{"sessionId":id}}).to_string() + "\n"
}

fn row(count: u64) -> String {
    json!({"type":"session.usage_record","data":{"usage":{"inputTokens":count,"outputTokens":0}}})
        .to_string()
        + "\n"
}

fn session(id: &str) -> SessionId {
    ReportedEngine::Copilot.parse_session(id).unwrap()
}

fn read(sources: &Sources, context: &Context) -> Result<Reading> {
    sources.read_copilot(context, &session(ID))
}

fn verify(reading: Reading, count: u64, scanning: bool, stopped: bool) {
    let State::Copilot {
        usage: Some(usage),
        scanning: actual,
        updates_stopped,
    } = reading.state
    else {
        panic!("missing usage: {reading:?}");
    };
    assert_eq!(usage.tokens.total, count);
    assert_eq!(actual, scanning);
    assert_eq!(updates_stopped, stopped);
    assert_eq!(reading.partial, stopped);
}

#[tokio::test]
async fn copilot_usage_window_keeps_short_crossing_rows_and_never_repeats_an_append() {
    let home = Temporary::new();
    let file = path(&home.0, ID);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    let mut bytes = (header(ID) + &row(121)).into_bytes();
    bytes.resize(READ_BYTES - 15, b'x');
    bytes.push(b'\n');
    bytes.extend_from_slice(" ".repeat(280).as_bytes());
    bytes.extend_from_slice(row(59).as_bytes());
    bytes.extend_from_slice(row(63).trim_end().as_bytes());
    fs::write(&file, bytes).unwrap();

    run(move |context| {
        verify(read(&sources, context)?, 121, true, false);
        verify(read(&sources, context)?, 180, false, false);
        verify(read(&sources, context)?, 180, false, false);
        let mut append = OpenOptions::new().append(true).open(&file).unwrap();
        append.write_all(b"\n").unwrap();
        verify(read(&sources, context)?, 243, false, false);
        verify(read(&sources, context)?, 243, false, false);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn copilot_usage_accepts_the_final_exact_row_and_rejects_a_cut_row() {
    let home = Temporary::new();
    let file = path(&home.0, ID);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        for crosses_by_one in [false, true] {
            let last = row(17);
            let mut data = File::create(&file).unwrap();
            data.write_all(header(ID).as_bytes()).unwrap();
            data.seek(SeekFrom::Start(
                SCAN_BYTES - last.len() as u64 - 1 + u64::from(crosses_by_one),
            ))
            .unwrap();
            data.write_all(b"\n").unwrap();
            data.write_all(last.as_bytes()).unwrap();
            data.write_all(row(19).as_bytes()).unwrap();
            // A sparse fixture also establishes that the log's physical size can
            // exceed the conversation page ceiling without expanding our read.
            data.set_len(3 * 1024 * 1024 * 1024).unwrap();
            let key = CopilotSessionId::parse(ID).unwrap();
            let claim = sources.copilot_usage.claim(key)?;
            let (primed, _) = sources.with_conversation_record(
                context,
                ReportedEngine::Copilot,
                &session(ID),
                MAX_RECORD_BYTES,
                |_search, record| {
                    let mut first = Copilot::default();
                    first.line(row(11).trim_end().as_bytes());
                    let offset = SCAN_BYTES - 8192;
                    Ok(Scan {
                        totals: first,
                        metadata: Some(record.file.metadata()),
                        revision: revision(context, &record.file, offset)?,
                        offset,
                        skipping: true,
                        scanning: true,
                        ..Scan::default()
                    })
                },
            )?;
            claim.commit(context, primed.unwrap())?;
            drop(claim);
            let expected = if crosses_by_one { 11 } else { 28 };
            verify(read(&sources, context)?, expected, false, true);
            verify(read(&sources, context)?, expected, false, true);
        }
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn copilot_usage_resets_on_replacement_rewrite_shrink_and_changed_checkpoint() {
    let home = Temporary::new();
    let file = path(&home.0, ID);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    fs::write(&file, header(ID) + &row(27)).unwrap();
    run(move |context| {
        verify(read(&sources, context)?, 27, false, false);
        // Unchanged length on the same inode.
        fs::write(&file, header(ID) + &row(29)).unwrap();
        verify(read(&sources, context)?, 29, false, false);
        // An apparent append that also rewrites previously committed bytes.
        fs::write(&file, header(ID) + &row(23) + &row(41)).unwrap();
        verify(read(&sources, context)?, 64, false, false);
        let replacement = home.0.join("new.jsonl");
        fs::write(&replacement, header(ID) + &row(17) + &" ".repeat(512)).unwrap();
        let replaced = file.clone();
        sources.after_conversation_open_for_test(move |_| {
            fs::rename(&replacement, &replaced).unwrap();
        });
        assert_eq!(
            read(&sources, context).err().unwrap().kind,
            Kind::IdentityChanged
        );
        verify(read(&sources, context)?, 17, false, false);
        fs::write(&file, header(ID) + &row(11)).unwrap();
        verify(read(&sources, context)?, 11, false, false);
        fs::write(&file, header(OTHER) + &row(99)).unwrap();
        assert_eq!(read(&sources, context)?.state, State::Unavailable);
        fs::rename(&file, home.0.join("outside.jsonl")).unwrap();
        fs::write(home.0.join("outside.jsonl"), header(ID) + &row(99)).unwrap();
        symlink(home.0.join("outside.jsonl"), &file).unwrap();
        assert_eq!(read(&sources, context)?.state, State::Unavailable);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn copilot_usage_cache_holds_claimed_entries_and_rereads_evicted_sessions() {
    let home = Temporary::new();
    fs::write(path(&home.0, ID), header(ID) + &row(11)).unwrap();
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        verify(read(&sources, context)?, 11, false, false);
        let id = CopilotSessionId::parse(ID).unwrap();
        let held = sources.copilot_usage.claim(id.clone())?;
        assert_eq!(read(&sources, context).err().unwrap().kind, Kind::PoolFull);
        for i in 1..=CACHED_SESSIONS + 1 {
            let other = format!("00000000-0000-4000-8000-{i:012x}");
            fs::write(path(&home.0, &other), header(&other) + &row(17)).unwrap();
            verify(
                sources.read_copilot(context, &session(&other))?,
                17,
                false,
                false,
            );
        }
        {
            let cache = sources.copilot_usage.0.lock().unwrap();
            assert_eq!(cache.len(), CACHED_SESSIONS);
            assert!(cache.iter().any(|entry| entry.session == id && entry.busy));
        }
        drop(held);
        let other = format!("00000000-0000-4000-8000-{:012x}", CACHED_SESSIONS + 2);
        fs::write(path(&home.0, &other), header(&other) + &row(17)).unwrap();
        verify(
            sources.read_copilot(context, &session(&other))?,
            17,
            false,
            false,
        );
        assert!(
            !sources
                .copilot_usage
                .0
                .lock()
                .unwrap()
                .iter()
                .any(|entry| entry.session == id)
        );
        verify(read(&sources, context)?, 11, false, false);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn copilot_usage_cancellation_retains_the_last_committed_scan() {
    let home = Temporary::new();
    let file = path(&home.0, ID);
    let sources = Arc::new(Sources::new(Some(home.0.clone()), None, None));
    fs::write(&file, header(ID) + &row(11)).unwrap();
    let setup = sources.clone();
    run(move |context| {
        verify(read(&setup, context)?, 11, false, false);
        Ok(())
    })
    .await;
    let id = CopilotSessionId::parse(ID).unwrap();
    let original = sources.copilot_usage.claim(id.clone()).unwrap();
    let offset = original.previous.as_ref().unwrap().offset;
    drop(original);
    OpenOptions::new()
        .append(true)
        .open(&file)
        .unwrap()
        .write_all(row(17).as_bytes())
        .unwrap();
    let (send, ready) = tokio::sync::oneshot::channel();
    let pending = sources.clone();
    let candidate_id = id.clone();
    let operation = OperationPool::new()
        .start(Duration::from_secs(4), move |context| {
            let claim = pending.copilot_usage.claim(candidate_id)?;
            let (candidate, _) = pending.with_conversation_record(
                context,
                ReportedEngine::Copilot,
                &session(ID),
                MAX_RECORD_BYTES,
                |_search, record| Scan::read(context, &record, claim.previous.clone()),
            )?;
            let candidate = candidate.unwrap();
            assert!(candidate.offset > offset);
            verify(candidate.totals.reading(0, false, false), 28, false, false);
            send.send(()).unwrap();
            assert_eq!(
                context.wait(Duration::from_secs(10)).unwrap_err().kind,
                Kind::Cancelled
            );
            assert_eq!(
                claim.commit(context, candidate).unwrap_err().kind,
                Kind::Cancelled
            );
            Ok(())
        })
        .unwrap();
    ready.await.unwrap();
    let token = operation.cancellation();
    token.cancel();
    assert!(matches!(operation.wait().await, Outcome::Cancelled(_)));
    token.settled().await;
    let retained = sources.copilot_usage.claim(id).unwrap();
    let scan = retained.previous.as_ref().unwrap();
    assert_eq!(scan.offset, offset);
    verify(
        scan.totals.reading(0, scan.scanning, scan.stopped),
        11,
        false,
        false,
    );
    drop(retained);
    run(move |context| {
        verify(read(&sources, context)?, 28, false, false);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn copilot_usage_respects_the_row_limit_and_skips_a_full_window_of_a_long_row() {
    let home = Temporary::new();
    let file = path(&home.0, ID);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    let exact = row(11);
    let oversized = row(99);
    let mut bytes = header(ID).into_bytes();
    bytes.extend_from_slice(" ".repeat(MAX_LINE_BYTES - exact.len() + 1).as_bytes());
    bytes.extend_from_slice(exact.as_bytes());
    bytes.extend_from_slice(" ".repeat(MAX_LINE_BYTES - oversized.len() + 2).as_bytes());
    bytes.extend_from_slice(oversized.as_bytes());
    bytes.resize(READ_BYTES * 2, b'x');
    bytes.push(b'\n');
    bytes.extend_from_slice(row(17).as_bytes());
    fs::write(file, bytes).unwrap();
    run(move |context| {
        verify(read(&sources, context)?, 11, true, false);
        verify(read(&sources, context)?, 11, true, false);
        verify(read(&sources, context)?, 28, false, false);
        verify(read(&sources, context)?, 28, false, false);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn copilot_usage_checks_append_checkpoints_and_rebuilds_on_observed_rewrites() {
    let home = Temporary::new();
    let file = path(&home.0, ID);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    let padding = " ".repeat(5000) + "\n";
    let head = header(ID) + &padding;
    let initial = head.clone() + &row(11) + &padding;
    let appended = head + &row(13) + &padding + &row(17);
    fs::write(&file, &initial).unwrap();
    run(move |context| {
        verify(read(&sources, context)?, 11, false, false);
        // The Copilot writer appends immutable events. A manual replacement
        // of middle bytes combined with growth can preserve both checkpoints.
        assert_eq!(&initial[..4096], &appended[..4096]);
        assert_eq!(
            &initial[initial.len() - 4096..],
            &appended[initial.len() - 4096..initial.len()]
        );
        fs::write(&file, &appended).unwrap();
        verify(read(&sources, context)?, 28, false, false);

        let same_size = appended.replace("\"inputTokens\":13", "\"inputTokens\":19");
        assert_ne!(appended, same_size);
        assert_eq!(appended.len(), same_size.len());
        let previous = fs::metadata(&file).unwrap().modified().unwrap();
        fs::write(&file, &same_size).unwrap();
        // A same-tick write can keep both timestamps and neither checkpoint
        // covers this middle row. Give the rewritten version an observable stamp.
        File::open(&file)
            .unwrap()
            .set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(37)))
            .unwrap();
        assert_ne!(fs::metadata(&file).unwrap().modified().unwrap(), previous);
        verify(read(&sources, context)?, 36, false, false);
        Ok(())
    })
    .await;
}
