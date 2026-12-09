use super::*;
use crate::runtime::http::AgentHttpFixture;
use serde_json::json;

#[test]
fn saved_settings_use_generation_normalization_and_validation() {
    let mut saved = sodashitsu_protocol::agent_summary::SavedSettings {
        kind: "codex".into(),
        model: "GPT-6".into(),
        effort: "high".into(),
        notification_summary: true,
        auto_update: false,
    };
    assert_eq!(Settings::from_saved(&saved).unwrap().model, "gpt-6");
    saved.effort = "invalid".into();
    assert!(Settings::from_saved(&saved).is_err());
    saved.effort.clear();
    saved.model = "../bad model".into();
    assert!(Settings::from_saved(&saved).is_err());
}

fn sample() -> Record {
    Record {
        key: SourceKey {
            engine: ReportedEngine::Core(Engine::Claude),
            session: SessionId::parse("summary-record").unwrap(),
        },
        settings: Settings {
            engine: Engine::Codex.into(),
            model: "test-model".to_owned(),
            effort: "medium".to_owned(),
        },
        text: "前回の要約".to_owned(),
        cursor: Cursor::new(50, "3".repeat(64)).unwrap(),
        observed_size: 59,
        history_incomplete: false,
        execution: None,
    }
}

#[test]
fn summary_cache_record_is_closed_and_bound_to_one_exact_source() {
    let original = sample();
    let encoded = original.encode().unwrap();
    assert_eq!(
        Record::parse(encoded.as_bytes(), &original.key).unwrap(),
        original
    );
    let other = SourceKey {
        engine: ReportedEngine::Core(Engine::Codex),
        session: original.key.session.clone(),
    };
    assert_ne!(original.key.filename(), other.filename());
    assert_eq!(
        Record::parse(encoded.as_bytes(), &other).unwrap_err(),
        Error::InvalidState
    );
    for (field, invalid) in [
        ("version", json!(1)),
        ("extra", json!(true)),
        ("observed_size", json!(49)),
        ("summary_kind", json!("unknown")),
        ("cursor", json!({"offset":50,"revision":"wrong"})),
    ] {
        let mut value: serde_json::Value = serde_json::from_str(&encoded).unwrap();
        value[field] = invalid;
        assert_eq!(
            Record::parse(&serde_json::to_vec(&value).unwrap(), &original.key).unwrap_err(),
            Error::InvalidState
        );
    }
}

#[test]
fn summary_cache_text_and_escaped_json_have_independent_limits() {
    let mut summary = sample();
    summary.replace_text("x".repeat(TEXT_LIMIT));
    assert!(summary.encode().is_ok() && !summary.history_incomplete);
    summary.replace_text("x".repeat(TEXT_LIMIT - 1) + "🌿");
    assert_eq!(summary.text.len(), TEXT_LIMIT - 1);
    assert!(summary.history_incomplete && summary.encode().is_ok());
    summary.replace_text("\0".repeat(FILE_LIMIT / 6));
    assert!(summary.text.len() < TEXT_LIMIT);
    assert_eq!(summary.encode().unwrap_err(), Error::InvalidInput);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn summary_cache_preserves_the_old_record_when_before_replace_io_or_admission_fails() {
    let fixture = AgentHttpFixture::new().await;
    let shared = &fixture.server.shared;
    let files = &shared.files;
    let original = sample();
    assert!(
        files
            .load_summary_record(original.key.clone())
            .await
            .unwrap()
            .is_none()
    );
    files
        .save_summary_record(&original, |_| Ok(()), |_| Ok(()))
        .await
        .unwrap();
    let file = fixture.root.join("state").join(original.key.filename());
    let before = std::fs::read(&file).unwrap();
    let mut candidate = original.clone();
    candidate.text = "新しい要約".to_owned();
    let not_there = fixture.root.join("missing-conversation.jsonl");
    assert_eq!(
        files
            .save_summary_record(
                &candidate,
                move |_| {
                    std::fs::read(&not_there).map_err(|_| Error::Persistence)?;
                    Ok(())
                },
                |_| Ok(()),
            )
            .await,
        Err(Error::Persistence)
    );
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(
        files
            .save_summary_record(&candidate, |_| Ok(()), |_| Err(Error::Unauthorized))
            .await,
        Err(Error::Unauthorized)
    );
    assert_eq!(
        files
            .load_summary_record(original.key.clone())
            .await
            .unwrap(),
        Some(original.clone())
    );

    files
        .save_summary_record(&candidate, |_| Ok(()), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(
        files
            .load_summary_record(original.key.clone())
            .await
            .unwrap(),
        Some(candidate)
    );
    assert_ne!(std::fs::read(&file).unwrap(), before);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn summary_cache_reports_unknown_when_the_replacement_already_happened() {
    let fixture = AgentHttpFixture::new().await;
    let files = &fixture.server.shared.files;
    let original = sample();
    files
        .save_summary_record(&original, |_| Ok(()), |_| Ok(()))
        .await
        .unwrap();
    let mut candidate = original.clone();
    candidate.text = "新しい確定済みの記録".to_owned();
    files.fail_next_summary_after_replace();
    assert_eq!(
        files
            .save_summary_record(&candidate, |_| Ok(()), |_| Ok(()))
            .await,
        Err(Error::OutcomeUnknown)
    );
    assert_eq!(
        files
            .load_summary_record(original.key.clone())
            .await
            .unwrap(),
        Some(candidate)
    );
    fixture.finish().await;
}

#[tokio::test]
async fn summary_cache_staging_io_failure_preserves_previous_bytes() {
    const CHILD: &str = "SODA_TEST_SUMMARY_FILE_SIZE_LIMIT";
    if std::env::var_os(CHILD).is_none() {
        // Keep the kernel's file-size limit confined to a separate test process.
        let name = concat!(
            module_path!(),
            "::summary_cache_staging_io_failure_preserves_previous_bytes"
        );
        let (_, name) = name.split_once("::").unwrap();
        let child = tokio::process::Command::new("/bin/sh")
            .args([
                "-c",
                "trap '' XFSZ && exec \"$@\"",
                "summary-file-size-fixture",
            ])
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", name, "--test-threads=1"])
            .env(CHILD, "1")
            .kill_on_drop(true)
            .output();
        let result = tokio::time::timeout(std::time::Duration::from_secs(15), child)
            .await
            .unwrap()
            .unwrap();
        let stdout = String::from_utf8_lossy(&result.stdout);
        assert!(
            result.status.success() && stdout.contains("1 passed"),
            "staging failure fixture: {stdout}"
        );
        return;
    }

    let fixture = AgentHttpFixture::new().await;
    let files = &fixture.server.shared.files;
    let original = sample();
    let admissions = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let admit = || {
        let admissions = admissions.clone();
        move |_: &sodashitsu_persist::operation::Context| {
            admissions.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(())
        }
    };
    files
        .save_summary_record(&original, |_| Ok(()), admit())
        .await
        .unwrap();
    let path = fixture.root.join("state").join(original.key.filename());
    let before = std::fs::read(&path).unwrap();
    let mut large = original.clone();
    large.replace_text("x".repeat(64 * 1024));
    assert!(large.encode().is_ok());
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    let original_limit = getrlimit(Resource::Fsize);
    setrlimit(
        Resource::Fsize,
        Rlimit {
            current: Some(2048),
            maximum: original_limit.maximum,
        },
    )
    .unwrap();
    let result = files.save_summary_record(&large, |_| Ok(()), admit()).await;
    setrlimit(Resource::Fsize, original_limit).unwrap();
    assert_eq!(result, Err(Error::Persistence));
    assert_eq!(admissions.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(
        files
            .load_summary_record(original.key.clone())
            .await
            .unwrap(),
        Some(original)
    );
    fixture.finish().await;
}

#[test]
fn source_cache_is_distinct_from_runner_identity_and_keeps_core_names() {
    let core = Key {
        engine: Engine::Claude,
        session: SessionId::parse("0452ef55-ed70-4f22-9fd7-0c2b457f8f2e").unwrap(),
    };
    let source = SourceKey::from(&core);
    let copilot = SourceKey {
        engine: ReportedEngine::Copilot,
        session: core.session.clone(),
    };
    assert!(source.matches_runner(&core));
    assert!(!copilot.matches_runner(&core));
    assert_ne!(source.filename(), copilot.filename());
    let expected = "summary-38d8fc62b36887ff06fa4cd65c59cb8aa014674c338038bc78005ba1919dbc9e.json";
    assert_eq!(source.filename(), expected);
    let mut record = sample();
    record.key = copilot.clone();
    let encoded = record.encode().unwrap();
    assert_eq!(Record::parse(encoded.as_bytes(), &copilot).unwrap(), record);
    assert!(Record::parse(encoded.as_bytes(), &source).is_err());
    record.key.session = SessionId::parse("non-uuid").unwrap();
    assert!(record.encode().is_err());
}

#[test]
fn oneshot_success_keeps_time_without_creating_a_dedicated_session() {
    let mut record = sample();
    record.settings.engine = RunnerKind::Muse;
    record.execution = Some(Execution {
        session: None,
        generation: None,
        created_at: 123,
    });
    let encoded = record.encode().unwrap();
    let raw: serde_json::Value = serde_json::from_str(&encoded).unwrap();
    assert!(raw["session_id"].is_null());
    assert!(raw["session_generation"].is_null());
    assert_eq!(raw["updated_at_ms"], 123);
    assert_eq!(
        Record::parse(encoded.as_bytes(), &record.key).unwrap(),
        record
    );
    let mut invalid = raw.clone();
    invalid["session_id"] = json!("dedicated-123");
    assert!(Record::parse(&serde_json::to_vec(&invalid).unwrap(), &record.key).is_err());
    invalid = raw;
    invalid["summary_kind"] = json!("codex");
    assert!(Record::parse(&serde_json::to_vec(&invalid).unwrap(), &record.key).is_err());
}
