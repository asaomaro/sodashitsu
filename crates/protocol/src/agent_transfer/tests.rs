use super::*;

const ID: &str = "11111111-1111-4111-8111-111111111111";
const OTHER: &str = "22222222-2222-4222-8222-222222222222";

fn id(value: &str) -> Uuid {
    parse_id(value).unwrap()
}

#[test]
fn a_handoff_offer_and_receipt_keep_the_selected_source_and_literal_location() {
    let value: Value =
        serde_json::from_str(&manifest().encode_start(1, id(OTHER)).unwrap()).unwrap();
    let exported = value["result"].clone();
    let source = Start {
        workspace_id: id(ID),
        pane_id: id(OTHER),
        run_id: id(OTHER),
        engine: Engine::Claude,
        session_id: id(ID),
    };
    let offered = ExportOffer::parse(exported.clone(), &source).unwrap();
    assert_eq!(offered.id, id(OTHER));
    assert_eq!(offered.meta, exported["meta"]);
    assert_eq!(offered.manifest.sha256, [1; 32]);
    for (field, invalid) in [
        ("kind", json!("codex")),
        ("source_pane_id", json!(ID)),
        ("session_id", json!(OTHER)),
    ] {
        let mut different = exported.clone();
        different["meta"][field] = invalid;
        assert!(ExportOffer::parse(different, &source).is_err());
    }
    let directory = archive_directory(id(OTHER), id(ID));
    let receipt = UploadReceipt::parse(json!({"id":ID,"directory":directory}), id(OTHER)).unwrap();
    assert_eq!(receipt.id, id(ID));
    assert!(
        receipt
            .verify_finish(json!({"directory":directory}))
            .is_ok()
    );
    assert!(
        receipt
            .verify_finish(json!({"directory":"../project"}))
            .is_err()
    );
    assert!(UploadReceipt::parse(json!({"id":OTHER,"directory":directory}), id(OTHER)).is_err());
    assert!(UploadReceipt::parse(json!({"id":ID,"directory":directory}), id(ID)).is_err());
}

#[test]
fn handoff_parts_match_the_actual_encoded_length_and_next_offset() {
    let total = CHUNK_BYTES as u64 + 2;
    let start = Read::parse(json!({"id":ID,"offset":0})).unwrap();
    let payload = vec![b'x'; CHUNK_BYTES];
    let first: Value =
        serde_json::from_str(&start.encode_reply(1, total, &payload).unwrap()).unwrap();
    assert_eq!(
        ReadPart::parse(first["result"].clone(), &start, total)
            .unwrap()
            .bytes,
        payload
    );
    let end = Read::parse(json!({"id":ID,"offset":CHUNK_BYTES})).unwrap();
    let data = json!({"data":"eXo=","done":true});
    let tail = ReadPart::parse(data.clone(), &end, total).unwrap();
    assert_eq!(tail.encoded, "eXo=");
    assert_eq!(tail.bytes, b"yz");
    assert!(ReadPart::parse(data, &end, total + 1).is_err());
    for bad in [
        json!({"data":"eXo=","done":false}),
        json!({"data":"eXp=","done":true}),
        json!({"data":"eXo","done":true}),
        json!({"data":"eQ==","done":true}),
        json!({"data":"eXo=","done":true,"extra":0}),
    ] {
        assert!(ReadPart::parse(bad, &end, total).is_err());
    }
    assert!(verify_chunk_ack(json!({"offset":total}), total).is_ok());
    assert!(verify_chunk_ack(json!({"offset":total - 1}), total).is_err());
    let zero = Read::parse(json!({"id":ID,"memory":"MEMORY.md","offset":0})).unwrap();
    let no_bytes = json!({"data":"","done":true});
    assert!(
        ReadPart::parse(no_bytes.clone(), &zero, 0)
            .unwrap()
            .bytes
            .is_empty()
    );
    assert!(ReadPart::parse(no_bytes, &zero, 1).is_err());
}

#[test]
fn handoff_install_results_match_the_exact_archive_and_argv() {
    let offered: Value =
        serde_json::from_str(&manifest().encode_start(2, id(OTHER)).unwrap()).unwrap();
    let request = Install::parse(json!({
        "workspace_id": ID, "expected_folder": "/tmp/project with spaces",
        "receipt_id": OTHER, "meta": offered["result"]["meta"],
    }))
    .unwrap();
    let installed = InstallResult::Installed {
        native_path: "/tmp/native history".into(),
    };
    let result = installed.value(&request).unwrap();
    assert!(matches!(
        InstallResult::parse(result.clone(), &request).unwrap(),
        InstallResult::Installed { .. }
    ));
    for tampered in [
        ("directory", json!("../project")),
        ("native_path", json!("relative/path")),
        (
            "resume_argv",
            json!(["claude", "--resume", OTHER, "other instructions"]),
        ),
    ] {
        let mut invalid = result.clone();
        invalid[tampered.0] = tampered.1;
        assert!(InstallResult::parse(invalid, &request).is_err());
    }
    for skipped in [InstallResult::Existing, InstallResult::Unavailable] {
        let mut value = skipped.value(&request).unwrap();
        assert!(InstallResult::parse(value.clone(), &request).is_ok());
        value["native_path"] = result["native_path"].clone();
        assert!(InstallResult::parse(value, &request).is_err());
    }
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

#[test]
fn import_accepts_the_export_manifest_and_returns_a_literal_archive_path() {
    let mut manifest = manifest();
    manifest.memories.extend([
        memory("MEMORY.md".to_owned(), 0),
        memory("decisions.md".to_owned(), MEMORY_FILE_BYTES),
    ]);
    let export: Value = serde_json::from_str(&manifest.encode_start(8, id(ID)).unwrap()).unwrap();
    let request = json!({
        "workspace_id": ID,
        "expected_folder": "/fixture/target project",
        "meta": export["result"]["meta"],
    });
    let start = ImportStart::parse(request.clone()).unwrap();
    assert_eq!(start.workspace_id, id(ID));
    assert_eq!(start.expected_folder, "/fixture/target project");
    assert_eq!(start.manifest.bytes, TRANSCRIPT_BYTES);
    assert_eq!(start.manifest.sha256, [0x01; 32]);
    assert_eq!(start.manifest.memories[0].name.as_str(), "MEMORY.md");
    assert_eq!(start.manifest.memories[0].bytes, 0);
    assert_eq!(start.manifest.memories[1].name.as_str(), "decisions.md");
    assert_eq!(start.manifest.warnings.len(), 2);
    assert_eq!(
        archive_directory(start.manifest.source_pane_id, id(ID)),
        format!(".soda/agent-memory/{OTHER}/handoff-{ID}")
    );

    for (field, value) in [
        ("kind", json!("codex")),
        ("source_pane_id", json!("../sensitive")),
        ("session_id", json!(Uuid::nil())),
        ("sha256", json!("AB".repeat(32))),
        ("sha256", json!("€".repeat(22))),
        ("sha256", json!("01".repeat(31))),
        ("bytes", json!(TRANSCRIPT_BYTES + 1)),
        (
            "memories",
            json!([{"name":"SODASHITSU-HANDOFF.md","bytes":5}]),
        ),
        (
            "memories",
            json!([{"name":"memory.md","bytes":10},{"name":"Memory.md","bytes":0}]),
        ),
        (
            "memories",
            json!([{"name":"extra.md","bytes":MEMORY_FILE_BYTES + 1}]),
        ),
        ("warnings", json!(["unexpected"])),
        ("warnings", json!(["incomplete_tail", "incomplete_tail"])),
        ("contents", json!([])),
    ] {
        let mut bad = request.clone();
        bad["meta"][field] = value;
        assert!(ImportStart::parse(bad).is_err(), "{field}");
    }
    let mut oversized = request.clone();
    oversized["meta"]["memories"] = json!(
        (0..9)
            .map(|i| json!({"name":format!("N{i}.md"),"bytes":MEMORY_FILE_BYTES}))
            .collect::<Vec<_>>()
    );
    assert!(matches!(
        ImportStart::parse(oversized),
        Err(wire::Error::InputLimit)
    ));
    for folder in [
        String::new(),
        "/tmp/a\0b".to_owned(),
        "x".repeat(MAX_FOLDER_BYTES + 1),
    ] {
        let mut bad = request.clone();
        bad["expected_folder"] = json!(folder);
        assert!(ImportStart::parse(bad).is_err());
    }
}

#[test]
fn import_chunk_checks_both_wire_and_decoded_bounds() {
    let bytes = vec![0xff; CHUNK_BYTES];
    let data = STANDARD.encode(&bytes);
    let request = json!({"id":ID,"offset":0,"data":data,"memory":"MEMORY.md"});
    let parsed = ImportChunk::parse(request.clone()).unwrap();
    assert_eq!(parsed.position.id, id(ID));
    assert_eq!(parsed.position.memory.unwrap().as_str(), "MEMORY.md");
    assert_eq!(parsed.bytes, bytes);
    let mut bad = request.clone();
    bad["data"] = json!(STANDARD.encode(vec![0xff; CHUNK_BYTES + 1]));
    assert!(matches!(
        ImportChunk::parse(bad),
        Err(wire::Error::InputLimit)
    ));
    let mut bad = request;
    bad["data"] = json!(STANDARD.encode(vec![0xff; CHUNK_BYTES + 3]));
    assert!(matches!(
        ImportChunk::parse(bad),
        Err(wire::Error::InputLimit)
    ));
    for data in ["", "/w", "_w==", "/x==", "/w==\n", "/w===="] {
        assert!(ImportChunk::parse(json!({"id":ID,"offset":0,"data":data})).is_err());
    }
    assert!(ImportChunk::parse(json!({"id":ID,"offset":0,"data":"/w==","memory":null})).is_err());
    assert!(ImportChunk::parse(json!({"id":ID,"offset":0,"data":"/w==","extra":true})).is_err());
    assert!(
        ImportChunk::parse(json!({"id":ID,"offset":TRANSCRIPT_BYTES + 1,"data":"/w=="})).is_err()
    );
    assert_eq!(ImportFinish::parse(json!({"id":ID})).unwrap().id, id(ID));
    assert!(ImportFinish::parse(json!({"id":ID,"path":"/tmp/x"})).is_err());
}

#[test]
fn import_chunk_cannot_cross_the_end_of_its_resource() {
    for (memory, maximum) in [
        (None, TRANSCRIPT_BYTES),
        (Some("MEMORY.md"), MEMORY_FILE_BYTES),
    ] {
        let mut value = json!({"id":ID,"offset":maximum - 1,"data":"/w=="});
        if let Some(memory) = memory {
            value["memory"] = json!(memory);
        }
        assert!(ImportChunk::parse(value.clone()).is_ok());
        value["offset"] = json!(maximum);
        assert!(matches!(
            ImportChunk::parse(value),
            Err(wire::Error::InputLimit)
        ));
    }
}

#[test]
fn install_uses_the_existing_export_manifest_and_receipt() {
    let raw: Value = serde_json::from_str(&manifest().encode_start(23, id(ID)).unwrap()).unwrap();
    let request = json!({
        "workspace_id":OTHER,
        "expected_folder":"/fixture/target project",
        "receipt_id":ID,
        "meta":raw["result"]["meta"],
    });
    let install = Install::parse(request.clone()).unwrap();
    assert_eq!(install.target.workspace_id, id(OTHER));
    assert_eq!(install.target.manifest.session_id, id(ID));
    assert_eq!(install.target.manifest.sha256, [1; 32]);
    assert_eq!(install.receipt_id, id(ID));
    assert_eq!(install.directory(), archive_directory(id(OTHER), id(ID)));

    for (field, value) in [
        ("receipt_id", json!(Uuid::nil())),
        ("receipt_id", json!("../target")),
        (
            "workspace_id",
            json!("ABCDEF12-2222-4222-8222-222222222222"),
        ),
        ("expected_folder", json!("/tmp/unexpected\nargument")),
        ("expected_folder", json!("fixture/project")),
        ("native_path", json!("/etc/secret")),
        ("resume_argv", json!(["arbitrary", "command"])),
    ] {
        let mut bad = request.clone();
        bad[field] = value;
        assert!(Install::parse(bad).is_err());
    }
    let mut bad = request;
    bad["meta"]["sha256"] = json!("AA".repeat(32));
    assert!(Install::parse(bad).is_err());
}

#[test]
fn install_replies_keep_instructions_and_project_names_in_fixed_argument_boundaries() {
    let project = "/fixture/target project";
    for engine in [Engine::Claude, Engine::Codex] {
        let mut original = manifest();
        original.engine = engine;
        let raw: Value = serde_json::from_str(&original.encode_start(2, id(ID)).unwrap()).unwrap();
        let request = Install::parse(json!({
            "workspace_id":OTHER, "expected_folder":project, "receipt_id":ID,
            "meta":raw["result"]["meta"]
        }))
        .unwrap();
        let pathname = "/fixture/engine history/session.jsonl";
        let result = InstallResult::Installed {
            native_path: pathname.to_owned(),
        };
        let frame: Value = serde_json::from_str(&result.encode(98, &request).unwrap()).unwrap();
        assert_eq!(frame["id"], 98);
        let result = &frame["result"];
        assert_eq!(result["status"], "installed");
        assert_eq!(result["directory"], request.directory());
        assert_eq!(result["native_path"], pathname);
        let args = result["resume_argv"].as_array().unwrap();
        let prefix = match engine {
            Engine::Claude => json!(["claude", "--resume", ID]),
            Engine::Codex => json!(["codex", "resume", ID, "-C", project]),
        };
        assert_eq!(
            &args[..args.len() - 1],
            prefix.as_array().unwrap().as_slice()
        );
        let prompt = args.last().unwrap().as_str().unwrap();
        assert!(prompt.contains(project));
        assert!(prompt.contains(&format!(
            "{project}/{}/SODASHITSU-HANDOFF.md",
            request.directory()
        )));
        for (status, reply) in [
            ("existing", InstallResult::Existing),
            ("unavailable", InstallResult::Unavailable),
        ] {
            let frame: Value = serde_json::from_str(&reply.encode(98, &request).unwrap()).unwrap();
            assert_eq!(
                frame["result"],
                json!({"directory":request.directory(),
                "status":status,"native_path":null,"resume_argv":null})
            );
        }
        for native_path in ["relative", "scheme://path", "/tmp/bad\0path"] {
            let bad = InstallResult::Installed {
                native_path: native_path.to_owned(),
            };
            assert!(bad.encode(98, &request).is_err());
        }
    }
}
