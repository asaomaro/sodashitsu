use super::*;

const ID: &str = "11111111-1111-4111-8111-111111111111";
const OTHER: &str = "22222222-2222-4222-8222-222222222222";

fn id(value: &str) -> Uuid {
    parse_id(value).unwrap()
}

#[test]
fn start_selects_one_report_with_canonical_ids_and_no_paths() {
    let value = json!({
        "workspace_id":ID,"pane_id":ID,"run_id":OTHER,"session_id":OTHER,"kind":"codex",
    });
    let start = Start::parse(value.clone()).unwrap();
    assert_eq!(start.workspace_id, id(ID));
    assert_eq!(start.pane_id, id(ID));
    assert_eq!(start.run_id, id(OTHER));
    assert_eq!(start.session_id, id(OTHER));
    assert_eq!(start.engine, Engine::Codex);
    for (field, rejected) in [
        ("kind", json!("other")),
        ("run_id", json!("0".repeat(32))),
        ("session_id", json!("ABCDEF12-2222-4222-8222-222222222222")),
        ("session_id", json!("--flag")),
        ("path", json!("/tmp/api-key")),
    ] {
        let mut bad = value.clone();
        bad[field] = rejected;
        assert!(Start::parse(bad).is_err());
    }
}

#[test]
fn read_uses_exact_bounded_positions_and_safe_memory_names() {
    let read = |offset| Read::parse(json!({"id":ID,"offset":offset})).unwrap();
    let request = read(0);
    assert_eq!(request.id, id(ID));
    assert!(request.memory.is_none());
    assert_eq!(request.length(TRANSCRIPT_BYTES), Some(CHUNK_BYTES));
    assert_eq!(request.length(TRANSCRIPT_BYTES + 1), None);
    assert_eq!(
        read(CHUNK_BYTES as u64).length(CHUNK_BYTES as u64 + 1),
        Some(1)
    );
    assert_eq!(read(TRANSCRIPT_BYTES).length(TRANSCRIPT_BYTES), Some(0));
    assert_eq!(read(TRANSCRIPT_BYTES).length(TRANSCRIPT_BYTES - 1), None);
    assert!(matches!(
        Read::parse(json!({"id":ID,"offset":TRANSCRIPT_BYTES + 1})),
        Err(wire::Error::InputLimit),
    ));
    let memory =
        Read::parse(json!({"id":ID,"offset":MEMORY_FILE_BYTES,"memory":"MEMORY.md"})).unwrap();
    assert_eq!(memory.memory.unwrap().as_str(), "MEMORY.md");
    assert!(
        Read::parse(json!({"id":ID,"offset":MEMORY_FILE_BYTES+1,"memory":"MEMORY.md"})).is_err()
    );
    for name in [
        json!(null),
        json!(""),
        json!("../MEMORY.md"),
        json!("CON.md"),
        json!("com0.project.md"),
        json!("Lpt0.md"),
        json!("sOdAsHiTsU-handoff.md"),
        json!("TRANSCRIPT.JSONL"),
        json!(format!("{}.md", "a".repeat(102))),
    ] {
        assert!(Read::parse(json!({"id":ID,"offset":0,"memory":name})).is_err());
    }
    let max_name = format!("{}.md", "a".repeat(101));
    assert!(Read::parse(json!({"id":ID,"offset":0,"memory":max_name})).is_ok());
}

#[test]
fn chunk_replies_use_standard_base64_and_the_exact_last_byte() {
    let total = CHUNK_BYTES as u64 + 1;
    let read = |offset| Read::parse(json!({"id":ID,"offset":offset})).unwrap();
    let full = vec![0xff; CHUNK_BYTES];
    let first = read(0).encode_reply(9, total, &full).unwrap();
    assert!(first.len() < CHUNK_REPLY_BYTES);
    let first: Value = serde_json::from_str(&first).unwrap();
    let data = first["result"]["data"].as_str().unwrap();
    assert_eq!(data.len(), 87_384);
    assert!(data.starts_with("////") && data.ends_with("=="));
    assert_eq!(STANDARD.decode(data).unwrap(), full);
    assert_eq!(first["result"]["done"], false);

    let last = read(CHUNK_BYTES as u64)
        .encode_reply(10, total, &[0xff])
        .unwrap();
    let last: Value = serde_json::from_str(&last).unwrap();
    assert_eq!(last, json!({"id":10,"result":{"data":"/w==","done":true}}));
    let empty = read(total).encode_reply(11, total, &[]).unwrap();
    let empty: Value = serde_json::from_str(&empty).unwrap();
    assert_eq!(empty, json!({"id":11,"result":{"data":"","done":true}}));
    assert!(read(total + 1).encode_reply(11, total, &[]).is_err());
    assert!(
        read(0)
            .encode_reply(9, total, &full[..CHUNK_BYTES - 1])
            .is_err()
    );
}

fn manifest() -> Manifest {
    Manifest {
        engine: Engine::Claude,
        session_id: id(ID),
        source_pane_id: id(OTHER),
        bytes: TRANSCRIPT_BYTES,
        sha256: [0x01; 32],
        memories: Vec::new(),
        warnings: BTreeSet::from([Warning::IncompleteTail, Warning::MemoryUnreadable]),
    }
}

fn memory(name: String, bytes: u64) -> Memory {
    Memory {
        name: MemoryName::parse(name).unwrap(),
        bytes,
    }
}

#[test]
fn metadata_has_no_payload_and_its_size_is_independent_of_file_lengths() {
    let mut manifest = manifest();
    let share = MEMORY_BYTES / MEMORY_FILES as u64;
    manifest.memories.extend(
        (0..MEMORY_FILES).map(|index| memory(format!("{}-{index:02}.md", "a".repeat(98)), share)),
    );
    let reply = manifest.encode_start(8, id(ID)).unwrap();
    assert!(reply.len() < START_REPLY_BYTES);
    let value: Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(value["id"], 8u32);
    assert_eq!(value["result"]["id"], ID);
    let meta = &value["result"]["meta"];
    assert_eq!(meta["bytes"], TRANSCRIPT_BYTES);
    assert_eq!(meta["sha256"], "01".repeat(32));
    assert_eq!(
        meta["warnings"],
        json!(["incomplete_tail", "memory_unreadable"])
    );
    let rows = meta["memories"].as_array().unwrap();
    assert_eq!(rows.len(), MEMORY_FILES);
    assert!(rows.iter().all(|row| row.as_object().unwrap().len() == 2));

    manifest.memories[0].bytes += 1;
    assert_eq!(
        manifest.encode_start(8, id(ID)),
        Err(wire::Error::OutputLimit)
    );
    manifest.memories[0].bytes = share;
    manifest.memories.push(memory("extra.md".to_owned(), 0));
    assert!(manifest.encode_start(8, id(ID)).is_err());
}

#[test]
fn metadata_rejects_duplicate_names_excessive_files_and_codex_memories() {
    let mut manifest = manifest();
    manifest
        .memories
        .push(memory("Notes.md".to_owned(), MEMORY_FILE_BYTES));
    assert!(manifest.encode_start(8, id(ID)).is_ok());
    manifest.memories[0].bytes += 1;
    assert!(manifest.encode_start(8, id(ID)).is_err());
    manifest.memories[0].bytes = 0;
    manifest.memories.push(memory("notes.md".to_owned(), 0));
    assert!(manifest.encode_start(8, id(ID)).is_err());
    manifest.memories.pop();
    manifest.engine = Engine::Codex;
    assert!(manifest.encode_start(8, id(ID)).is_err());
    manifest.memories.clear();
    assert!(manifest.encode_start(8, id(ID)).is_ok());

    for bytes in [0, TRANSCRIPT_BYTES + 1] {
        manifest.bytes = bytes;
        assert!(manifest.encode_start(8, id(ID)).is_err());
    }
}
