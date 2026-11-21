use super::*;
use crate::source::tests::{Temporary, run};
use serde_json::json;
use std::{fs, os::unix::fs::symlink, path::PathBuf};

const SESSION: &str = "11111111-1111-4111-8111-111111111111";
const DIFFERENT: &str = "22222222-2222-4222-8222-222222222222";

fn request(engine: Engine) -> Start {
    Start::parse(json!({
        "workspace_id":DIFFERENT,"pane_id":DIFFERENT,"run_id":DIFFERENT,
        "kind":engine.as_str(),"session_id":SESSION,
    }))
    .unwrap()
}

fn real_record(home: &Temporary, engine: Engine) -> PathBuf {
    let path = match engine {
        Engine::Claude => home
            .0
            .join(format!(".claude/projects/selected/{SESSION}.jsonl")),
        Engine::Codex => home.0.join(format!(
            ".codex/sessions/2026/11/20/rollout-2026-11-20T00-00-00-{SESSION}.jsonl"
        )),
    };
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    path
}

fn claude() -> String {
    format!(
        "{}\n",
        json!({
            "type":"user","sessionId":SESSION,"cwd":"/source",
            "message":{"role":"user","content":"task"},
        })
    )
}

fn codex() -> String {
    format!(
        "{}\n{}\n",
        json!({"timestamp":"2026-10-19T00:00:00Z","type":"session_meta","payload":{
            "id":SESSION,"cwd":"/source","originator":"codex-tui","cli_version":"0.162.0",
            "source":"cli","model_provider":"openai",
        }}),
        json!({"timestamp":"2026-10-19T00:00:01Z","type":"response_item","payload":{
            "type":"message","role":"user","content":[{"type":"input_text","text":"remote task"}],
        }}),
    )
}

#[tokio::test]
async fn exports_complete_real_claude_and_codex_records_and_only_local_memories() {
    let home = Temporary::new();
    let claude_path = real_record(&home, Engine::Claude);
    let codex_path = real_record(&home, Engine::Codex);
    let claude = claude();
    let codex = codex();
    fs::write(&claude_path, format!(r#"{claude}{{"unfinished":"#)).unwrap();
    fs::write(&codex_path, &codex).unwrap();
    let memory = claude_path.parent().unwrap().join("memory");
    fs::create_dir(&memory).unwrap();
    fs::write(memory.join("MEMORY.md"), "\u{feff}keep tests focused").unwrap();
    fs::write(memory.join("memory.md"), "lowercase duplicate").unwrap();
    fs::write(memory.join("SODASHITSU-HANDOFF.md"), "previous handoff").unwrap();
    fs::write(memory.join("LPT0.md"), "reserved path").unwrap();
    fs::write(memory.join("BAD.md"), b"nul\0").unwrap();
    fs::write(
        memory.join("TOO-LARGE.md"),
        vec![b'x'; MEMORY_FILE_BYTES as usize + 1],
    )
    .unwrap();
    let unrelated = home.0.join("secret");
    fs::write(&unrelated, "private").unwrap();
    symlink(&unrelated, memory.join("linked.md")).unwrap();
    let global = home.0.join(".codex/memories").join("SECRET.md");
    fs::create_dir_all(global.parent().unwrap()).unwrap();
    fs::write(global, "unrelated project").unwrap();

    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        for (engine, expected) in [(Engine::Claude, claude), (Engine::Codex, codex)] {
            let mut data = Vec::new();
            let manifest = sources
                .export(context, &request(engine), &mut data)?
                .unwrap();
            let (record, memories) = data.split_at(manifest.bytes as usize);
            assert_eq!(record, expected.as_bytes());
            assert_eq!(manifest.sha256.as_slice(), &Sha256::digest(expected)[..]);
            if engine == Engine::Claude {
                assert_eq!(memories, b"keep tests focused");
                assert_eq!(manifest.memories.len(), 1);
                assert_eq!(manifest.memories[0].name.as_str(), "MEMORY.md");
                assert_eq!(manifest.memories[0].bytes, 18);
                assert!(manifest.warnings.contains(&Warning::IncompleteTail));
                assert!(manifest.warnings.contains(&Warning::MemoryUnreadable));
                assert!(manifest.warnings.contains(&Warning::MemoryLimit));
            } else {
                assert!(memories.is_empty());
                assert!(manifest.memories.is_empty());
                assert!(
                    manifest
                        .warnings
                        .contains(&Warning::CodexGlobalMemoryExcluded)
                );
            }
        }
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn enforces_the_physical_32_mib_limit_and_keeps_the_original_digest() {
    let home = Temporary::new();
    let record = real_record(&home, Engine::Claude);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    let first = claude();
    let expected_size = TRANSCRIPT_BYTES as usize;
    let mut file = fs::File::create(&record).unwrap();
    file.write_all(first.as_bytes()).unwrap();
    let mut part = [b' '; CHUNK_BYTES];
    part[CHUNK_BYTES - 1] = b'\n';
    let mut hash = Sha256::new();
    hash.update(first.as_bytes());
    let mut remaining = expected_size - first.len();
    while remaining > 0 {
        let written = remaining.min(CHUNK_BYTES);
        let bytes = &part[CHUNK_BYTES - written..];
        hash.update(bytes);
        file.write_all(bytes).unwrap();
        remaining -= written;
    }
    drop(file);
    run(move |context| {
        let manifest = sources
            .export(context, &request(Engine::Claude), &mut io::sink())?
            .unwrap();
        assert_eq!(manifest.bytes, TRANSCRIPT_BYTES);
        let expected: [u8; 32] = hash.finalize().into();
        assert_eq!(manifest.sha256, expected);
        fs::OpenOptions::new()
            .append(true)
            .open(record)
            .unwrap()
            .write_all(b"x")
            .unwrap();
        let result = sources.export(context, &request(Engine::Claude), &mut io::sink());
        assert!(matches!(result, Err(error) if error.kind == Kind::TooLarge));
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn requires_complete_jsonl_from_the_reported_session() {
    let home = Temporary::new();
    let claude_path = real_record(&home, Engine::Claude);
    let codex_path = real_record(&home, Engine::Codex);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let mut data = Vec::new();
        for content in [
            b"{\"sessionId\":null}\n{\"sessionId\":42}\n".to_vec(),
            format!("{}{{\"sessionId\":\"{DIFFERENT}\"}}\n", claude()).into_bytes(),
            format!("{}bad-json\n", claude()).into_bytes(),
            format!("{}\n{{}}\n", claude()).into_bytes(),
            format!("{claude}[42]\n", claude = claude()).into_bytes(),
            [claude().as_bytes(), b"{\"unknown\":\"\xff\"}\n"].concat(),
            claude().trim_end().as_bytes().to_vec(),
        ] {
            fs::write(&claude_path, content).unwrap();
            let response = sources.export(context, &request(Engine::Claude), &mut data);
            assert!(
                matches!(response, Err(error) if error.kind == Kind::Io(io::ErrorKind::InvalidData))
            );
            data.clear();
        }
        let mixed = format!("{{\"sessionId\":null}}\n{{\"sessionId\":42}}\n{}", claude());
        fs::write(&claude_path, &mixed).unwrap();
        assert!(
            sources
                .export(context, &request(Engine::Claude), &mut data)?
                .is_some()
        );
        assert_eq!(data, mixed.as_bytes());

        let second = json!({"type":"session_meta","payload":{"id":DIFFERENT}});
        fs::write(&codex_path, format!("{}{second}\n", codex())).unwrap();
        let response = sources.export(context, &request(Engine::Codex), &mut io::sink());
        assert!(
            matches!(response, Err(error) if error.kind == Kind::Io(io::ErrorKind::InvalidData))
        );

        fs::rename(&claude_path, claude_path.with_extension("saved")).unwrap();
        symlink(claude_path.with_extension("saved"), &claude_path).unwrap();
        assert!(
            sources
                .export(context, &request(Engine::Claude), &mut io::sink())?
                .is_none()
        );
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn source_replacement_during_copy_cannot_form_a_publishable_snapshot() {
    struct Replace(PathBuf);
    impl Write for Replace {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            fs::rename(&self.0, self.0.with_extension("old"))?;
            fs::write(&self.0, claude())?;
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let home = Temporary::new();
    let path = real_record(&home, Engine::Claude);
    fs::write(&path, claude()).unwrap();
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let result = sources.export(context, &request(Engine::Claude), &mut Replace(path));
        assert!(matches!(result, Err(error) if error.kind == Kind::IdentityChanged));
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn claude_memory_caps_count_and_decoded_total_independently() {
    for size in [0, MEMORY_FILE_BYTES] {
        let home = Temporary::new();
        let path = real_record(&home, Engine::Claude);
        fs::write(&path, claude()).unwrap();
        let directory = path.parent().unwrap().join("memory");
        fs::create_dir(&directory).unwrap();
        let contents = vec![b'm'; size as usize];
        for index in 0..=MEMORY_FILES {
            fs::write(directory.join(format!("Note{index:02}.md")), &contents).unwrap();
        }
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |context| {
            let manifest = sources
                .export(context, &request(Engine::Claude), &mut io::sink())?
                .unwrap();
            let count = if size == 0 {
                MEMORY_FILES
            } else {
                (MEMORY_BYTES / size) as usize
            };
            assert_eq!(manifest.memories.len(), count);
            assert!(manifest.warnings.contains(&Warning::MemoryLimit));
            Ok(())
        })
        .await;
    }
}

#[tokio::test]
async fn final_javascript_whitespace_is_validated_without_rewriting_any_bytes() {
    let home = Temporary::new();
    let path = real_record(&home, Engine::Claude);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let mut output = Vec::new();
        let allowed = format!("{}\u{00a0}\n \u{feff}\n", claude().trim_end());
        fs::write(&path, &allowed).unwrap();
        let manifest = sources
            .export(context, &request(Engine::Claude), &mut output)?
            .unwrap();
        assert_eq!(output, allowed.as_bytes());
        assert_eq!(manifest.sha256.as_slice(), &Sha256::digest(allowed)[..]);

        for invalid in [
            format!("{}\u{0085}\n", claude()),
            format!("{}\u{00a0}\n{{}}\n", claude().trim_end()),
        ] {
            fs::write(&path, invalid).unwrap();
            let response = sources.export(context, &request(Engine::Claude), &mut io::sink());
            assert!(
                matches!(response, Err(error) if error.kind == Kind::Io(io::ErrorKind::InvalidData))
            );
        }
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn completed_multibyte_record_spans_windows_and_omits_a_long_incomplete_line() {
    let home = Temporary::new();
    let path = real_record(&home, Engine::Claude);
    let sources = Sources::new(Some(home.0.clone()), None, None);
    let beginning = format!(r#"{{"sessionId":"{SESSION}","unexpected_text":""#);
    let pad = "x".repeat(CHUNK_BYTES - beginning.len() - 1);
    let complete = format!("{beginning}{pad}動{}\"}}\n", "y".repeat(CHUNK_BYTES));
    assert_eq!(complete.as_bytes()[CHUNK_BYTES - 1], "動".as_bytes()[0]);
    let unterminated = format!("{{\"content\":\"{}", "中".repeat(CHUNK_BYTES));
    fs::write(&path, format!("{complete}{unterminated}")).unwrap();
    run(move |context| {
        let mut output = Vec::new();
        let manifest = sources
            .export(context, &request(Engine::Claude), &mut output)?
            .unwrap();
        assert_eq!(output, complete.as_bytes());
        assert_eq!(manifest.bytes, complete.len() as u64);
        assert_eq!(manifest.sha256.as_slice(), &Sha256::digest(complete)[..]);
        assert!(manifest.warnings.contains(&Warning::IncompleteTail));
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn oversized_codex_candidate_is_rejected_before_reading_an_invalid_header() {
    let home = Temporary::new();
    let newest = real_record(&home, Engine::Codex);
    let file = fs::File::create(&newest).unwrap();
    file.set_len(TRANSCRIPT_BYTES + 1).unwrap();
    drop(file);
    let older = newest.parent().unwrap().with_file_name("19");
    fs::create_dir(&older).unwrap();
    fs::write(
        older.join(format!("rollout-2026-11-19T00-00-00-{SESSION}.jsonl")),
        codex(),
    )
    .unwrap();
    let sources = Sources::new(Some(home.0.clone()), None, None);
    run(move |context| {
        let result = sources.export(context, &request(Engine::Codex), &mut io::sink());
        assert!(matches!(result, Err(error) if error.kind == Kind::TooLarge));
        Ok(())
    })
    .await;
}
