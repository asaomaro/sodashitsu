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

fn received_manifest(engine: Engine, bytes: &[u8], memories: Vec<Memory>) -> Manifest {
    let start = request(engine);
    Manifest {
        engine,
        session_id: start.session_id,
        source_pane_id: start.pane_id,
        bytes: bytes.len() as u64,
        sha256: Sha256::digest(bytes).into(),
        memories,
        warnings: BTreeSet::new(),
    }
}

fn received_memory(name: &str, bytes: &[u8]) -> Memory {
    Memory {
        name: MemoryName::parse(name.to_owned()).unwrap(),
        bytes: bytes.len() as u64,
    }
}

#[tokio::test]
async fn verifies_the_received_window_boundary_and_does_not_mix_record_and_memories() {
    let home = Temporary::new();
    run(move |context| {
        for (engine, base) in [(Engine::Claude, claude()), (Engine::Codex, codex())] {
            let mut record = base;
            let line = format!("{{\"type\":\"message\",\"text\":\"");
            let prefix = record.len() + line.len();
            record.push_str(&line);
            record.push_str(&"a".repeat(CHUNK_BYTES - prefix - 1));
            record.push_str("操舵室\"}\n");
            assert!(std::str::from_utf8(&record.as_bytes()[..CHUNK_BYTES]).is_err());
            let note: &[u8] = if engine == Engine::Claude {
                b"keep tests focused"
            } else {
                b""
            };
            let memories = if engine == Engine::Claude {
                vec![
                    received_memory("MEMORY.md", note),
                    received_memory("empty.md", b""),
                ]
            } else {
                Vec::new()
            };
            let mut manifest = received_manifest(engine, record.as_bytes(), memories);
            let path = home.0.join(engine.as_str());
            let mut file = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(path)
                .unwrap();
            file.write_all(record.as_bytes()).unwrap();
            file.write_all(note).unwrap();
            verify_transfer(context, &file, &manifest)?;
            manifest.sha256[0] ^= 1;
            assert_eq!(
                verify_transfer(context, &file, &manifest).unwrap_err().kind,
                invalid_record().kind,
            );
        }
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn rejects_incomplete_jsonl_wrong_engine_and_session_and_invalid_memory() {
    let home = Temporary::new();
    run(move |context| {
        let malformed = [
            (Engine::Claude, b"{}\n".to_vec()),
            (
                Engine::Claude,
                format!("{}{{\"incomplete\":", claude()).into_bytes(),
            ),
            (
                Engine::Claude,
                format!("{}{{bad}}\n", claude()).into_bytes(),
            ),
            (
                Engine::Claude,
                [claude().as_bytes(), b"{\"text\":\"\xff\"}\n"].concat(),
            ),
            (
                Engine::Claude,
                claude().replace(SESSION, DIFFERENT).into_bytes(),
            ),
            (
                Engine::Codex,
                codex().replace(SESSION, DIFFERENT).into_bytes(),
            ),
            (Engine::Codex, claude().into_bytes()),
        ];
        for (index, (engine, record)) in malformed.into_iter().enumerate() {
            let manifest = received_manifest(engine, &record, Vec::new());
            let path = home.0.join(index.to_string());
            fs::write(&path, record).unwrap();
            let file = File::open(path).unwrap();
            assert_eq!(
                verify_transfer(context, &file, &manifest).unwrap_err().kind,
                invalid_record().kind,
                "{index}",
            );
        }
        let record = claude();
        let path = home.0.join("memory-cases");
        for (memory, declared) in [
            (&b"bad\0memo"[..], &b"bad memo"[..]),
            (&b"\xff"[..], &b"x"[..]),
            (&b"extra data"[..], &b""[..]),
        ] {
            let manifest = received_manifest(
                Engine::Claude,
                record.as_bytes(),
                vec![received_memory("MEMORY.md", declared)],
            );
            fs::write(&path, [record.as_bytes(), memory].concat()).unwrap();
            assert_eq!(
                verify_transfer(context, &File::open(&path).unwrap(), &manifest)
                    .unwrap_err()
                    .kind,
                invalid_record().kind,
            );
        }
        Ok(())
    })
    .await;
}

fn rewrite_fixture(
    context: &Context,
    root: &Temporary,
    record: &[u8],
    manifest: &Manifest,
    folder: &str,
    output: &mut impl Write,
) -> Result<()> {
    let path = root.0.join("native-rewrite.jsonl");
    fs::write(&path, record).unwrap();
    let file = BoundedFile::open(
        context,
        &path,
        ReadPolicy::private(TRANSCRIPT_BYTES as usize)?,
    )?;
    let result = rewrite_verified_transfer(context, &file, manifest, folder, output);
    assert_eq!(fs::read(path).unwrap(), record);
    result
}

#[tokio::test]
async fn rehomes_only_the_fixed_claude_and_codex_fields_and_keeps_raw_values() {
    let home = Temporary::new();
    run(move |ctx| {
        let folder = "/agent/work space 作業";
        let shared = format!(
            "{{\"cwd\":null,\"content\":\"unchanged\",\"marker\":900719925474099312345}}\n"
        );
        let claude_input = format!("\u{feff}{}{shared}\u{00a0}\n", claude());
        let first_codex = codex();
        let context_row = json!({"type":"turn_context","payload":{"cwd":"/old","model":"keep"}});
        let codex_other = json!({"type":"other","payload":{"cwd":"/unrelated"}});
        let codex_input = format!("{first_codex}{context_row}\n{codex_other}\n");

        for (engine, input) in [(Engine::Claude, claude_input), (Engine::Codex, codex_input)] {
            let manifest = received_manifest(engine, input.as_bytes(), Vec::new());
            let mut result = Vec::new();
            rewrite_fixture(ctx, &home, input.as_bytes(), &manifest, folder, &mut result)?;
            let text = std::str::from_utf8(&result).unwrap();
            let lines: Vec<serde_json::Value> = text
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            if engine == Engine::Claude {
                assert_eq!(lines.len(), 2);
                assert_eq!(lines[0]["cwd"], folder);
                assert_eq!(lines[0]["message"]["content"], "task");
                assert!(lines[1]["cwd"].is_null());
                assert_eq!(lines[1]["content"], "unchanged");
                assert!(text.contains("900719925474099312345"));
            } else {
                assert_eq!(lines.len(), 4);
                assert_eq!(lines[0]["payload"]["id"], SESSION);
                assert_eq!(lines[0]["payload"]["cwd"], folder);
                assert_eq!(lines[1]["payload"]["content"][0]["text"], "remote task");
                assert_eq!(lines[2]["payload"]["cwd"], folder);
                assert_eq!(lines[2]["payload"]["model"], "keep");
                assert_eq!(lines[3]["payload"]["cwd"], "/unrelated");
            }
        }
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn rewrite_checks_original_bytes_and_complete_utf8_across_window_boundaries() {
    let home = Temporary::new();
    run(move |ctx| {
        let mut raw =
            format!("{{\"sessionId\":\"{SESSION}\",\"cwd\":\"/old\",\"message\":{{\"content\":\"");
        raw.push_str(&"x".repeat(CHUNK_BYTES - raw.len() - 1));
        raw.push_str("動作\"}}\n");
        assert!(std::str::from_utf8(&raw.as_bytes()[..CHUNK_BYTES]).is_err());

        let mut manifest = received_manifest(Engine::Claude, raw.as_bytes(), Vec::new());
        let mut output = Vec::new();
        rewrite_fixture(
            ctx,
            &home,
            raw.as_bytes(),
            &manifest,
            "/current",
            &mut output,
        )?;
        let record: serde_json::Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(record["cwd"], "/current");
        assert!(
            record["message"]["content"]
                .as_str()
                .unwrap()
                .ends_with("動作")
        );

        manifest.sha256[0] ^= 1;
        assert_eq!(
            rewrite_fixture(
                ctx,
                &home,
                raw.as_bytes(),
                &manifest,
                "/current",
                &mut io::sink()
            )
            .unwrap_err()
            .kind,
            invalid_record().kind,
        );
        manifest.sha256[0] ^= 1;
        manifest.bytes -= 1;
        assert_eq!(
            rewrite_fixture(
                ctx,
                &home,
                raw.as_bytes(),
                &manifest,
                "/current",
                &mut io::sink()
            )
            .unwrap_err()
            .kind,
            invalid_record().kind,
        );
        for (engine, damaged) in [
            (
                Engine::Claude,
                raw.trim_end_matches('\n').to_owned().into_bytes(),
            ),
            (Engine::Claude, raw.replace(SESSION, DIFFERENT).into_bytes()),
            (Engine::Codex, raw.as_bytes().to_vec()),
            (
                Engine::Claude,
                [raw.as_bytes(), b"{\"content\":\"\xff\"}\n"].concat(),
            ),
        ] {
            let manifest = received_manifest(engine, &damaged, Vec::new());
            assert_eq!(
                rewrite_fixture(ctx, &home, &damaged, &manifest, "/current", &mut io::sink())
                    .unwrap_err()
                    .kind,
                invalid_record().kind,
            );
        }
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn a_small_valid_transcript_cannot_expand_past_the_native_output_limit() {
    struct Counter(usize);

    impl Write for Counter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let home = Temporary::new();
    run(move |ctx| {
        const LIMIT: usize = 64 * 1024 * 1024;
        let one = format!("{{\"sessionId\":\"{SESSION}\",\"cwd\":\"/old\"}}\n");
        let folder = format!("/{}", "a".repeat(4000));
        let output_size = one.len() + folder.len() - "/old".len();
        let rows = LIMIT / output_size - 1;
        let tail_size = LIMIT - rows * output_size;
        let overhead = b"{\"text\":\"\"}\n".len();
        for excess in [0, 1] {
            let filler = "z".repeat(tail_size - overhead + excess);
            let mut input = one.repeat(rows);
            input.push_str(&format!("{{\"text\":\"{filler}\"}}\n"));
            assert!(input.len() < TRANSCRIPT_BYTES as usize);
            let manifest = received_manifest(Engine::Claude, input.as_bytes(), Vec::new());
            let mut counter = Counter(0);
            let result = rewrite_fixture(
                ctx,
                &home,
                input.as_bytes(),
                &manifest,
                &folder,
                &mut counter,
            );
            if excess == 0 {
                result?;
                assert_eq!(counter.0, LIMIT);
            } else {
                assert_eq!(result.unwrap_err().kind, Kind::TooLarge);
                assert!(counter.0 <= LIMIT);
            }
        }
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn rewritten_codex_header_must_fit_the_existing_history_reader_window() {
    let home = Temporary::new();
    run(move |ctx| {
        let window = super::super::codex::HEADER_BYTES as usize;
        let base = format!(
            "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{SESSION}\",\"cwd\":\"/a\",\"extra\":\"\"}}}}\n"
        );
        let filler = "x".repeat(window - base.len());
        let record = base.replace("\"extra\":\"\"", &format!("\"extra\":\"{filler}\""));
        assert_eq!(record.len(), window);
        assert!(crate::codex_session_matches(record.as_bytes(), SESSION));
        let manifest = received_manifest(Engine::Codex, record.as_bytes(), Vec::new());
        let mut rewritten = Vec::new();
        rewrite_fixture(ctx, &home, record.as_bytes(), &manifest, "/b", &mut rewritten)?;
        assert_eq!(rewritten.len(), window);
        assert!(crate::codex_session_matches(&rewritten, SESSION));
        let mut enlarged = Vec::new();
        let error = rewrite_fixture(ctx, &home, record.as_bytes(), &manifest, "/bc", &mut enlarged)
            .expect_err("a rewritten header past 64 KiB cannot be registered");
        assert_eq!(error.kind, Kind::Unsupported);
        assert!(enlarged.is_empty());
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn rewrite_preserves_repeated_members_in_claude_rows_and_codex_payloads() {
    let home = Temporary::new();
    run(move |ctx| {
        let claude = format!(
            "{{\"sessionId\":\"{SESSION}\",\"cwd\":\"/old\",\"marker\":1,\"marker\":2}}\n"
        );
        let codex = format!(
            "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{SESSION}\"}}}}\n{{\"type\":\"turn_context\",\"payload\":{{\"marker\":1,\"marker\":2}}}}\n"
        );
        for (engine, raw) in [(Engine::Claude, claude), (Engine::Codex, codex)] {
            let manifest = received_manifest(engine, raw.as_bytes(), Vec::new());
            let mut output = Vec::new();
            rewrite_fixture(ctx, &home, raw.as_bytes(), &manifest, "/moved", &mut output)?;
            let output = String::from_utf8(output).unwrap();
            assert!(output.contains("\"marker\":1,\"marker\":2"), "{engine:?}: {output}");
        }
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn rewrite_streams_a_record_with_many_members_without_coalescing_them() {
    let home = Temporary::new();
    run(move |ctx| {
        let mut raw = format!("{{\"sessionId\":\"{SESSION}\",\"cwd\":\"/old\",");
        for _ in 0..40_000 {
            raw.push_str("\"other\":1,");
        }
        raw.push_str("\"end\":0}\n");
        let manifest = received_manifest(Engine::Claude, raw.as_bytes(), Vec::new());
        let mut output = Vec::new();
        rewrite_fixture(
            ctx,
            &home,
            raw.as_bytes(),
            &manifest,
            "/current",
            &mut output,
        )?;
        let output = std::str::from_utf8(&output).unwrap();
        assert_eq!(output.matches("\"other\":1,").count(), 40_000);
        assert_eq!(output, raw.replace("/old", "/current"));
        Ok(())
    })
    .await;
}
