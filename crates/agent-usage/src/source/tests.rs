use super::*;
use serde_json::json;
use sodashitsu_persist::operation::{OperationPool, Outcome};
use sodashitsu_protocol::agent_usage::{ContextTokens, Usage};
use std::{
    fs::{self, FileTimes},
    io::Write,
    os::unix::fs::{DirBuilderExt, symlink},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, UNIX_EPOCH},
};

pub(super) struct Temporary(pub(super) PathBuf);

impl Temporary {
    pub(super) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = env::temp_dir().join(format!(
            "soda-agent-usage-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) async fn run<T: Send + 'static>(
    f: impl FnOnce(&Context) -> Result<T> + Send + 'static,
) -> T {
    let operation = OperationPool::new()
        .start(Duration::from_secs(5), f)
        .unwrap();
    match operation.wait().await {
        Outcome::Finished(Ok(value)) => value,
        Outcome::Finished(Err(error)) => panic!("{error:?}"),
        _ => panic!("the fixture did not finish"),
    }
}

fn event(id: &str, count: u64) -> String {
    format!(
        "{}\n",
        json!({"type":"assistant","message":{
            "id":id,"model":"claude-test","usage":{"input_tokens":count,"output_tokens":1},
            "content":"hidden text",
        }})
    )
}

#[tokio::test]
async fn source_chooses_newest_claude_record_and_limits_children_to_its_physical_directory() {
    let home = Temporary::new();
    let old_project = home.0.join(".claude/projects/old");
    let override_root = home.0.join("configuration");
    let current_project = override_root.join("projects/current");
    let branches = current_project.join("conversation/subagents");
    fs::create_dir_all(&branches).unwrap();
    fs::create_dir_all(&old_project).unwrap();
    let old = old_project.join("conversation.jsonl");
    let parent = current_project.join("conversation.jsonl");
    fs::write(&old, event("old", 90)).unwrap();
    fs::File::open(&old)
        .unwrap()
        .set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(10)))
        .unwrap();
    let original = event("parent", 4);
    fs::write(&parent, &original).unwrap();
    fs::write(branches.join("agent-own.jsonl"), event("child", 8)).unwrap();
    let unrelated = home.0.join("unrelated.jsonl");
    fs::write(&unrelated, event("unrelated", 100)).unwrap();
    symlink(&unrelated, branches.join("agent-file-link.jsonl")).unwrap();
    fs::hard_link(&unrelated, branches.join("agent-hardlink.jsonl")).unwrap();
    symlink(&old_project, override_root.join("projects/other-directory")).unwrap();
    let roots = Sources::new(Some(home.0.clone()), Some(override_root), None);
    let result = run(move |context| {
        roots.read(
            context,
            Engine::Claude,
            &SessionId::parse("conversation").unwrap(),
        )
    })
    .await;
    let State::Recorded(Usage::Transcript {
        main,
        subagents,
        tokens,
        subagent_files,
        ..
    }) = result.state
    else {
        panic!("expected recorded Claude usage");
    };
    assert_eq!(main.total, 5);
    assert_eq!(subagents.total, 9);
    assert_eq!(tokens.total, 14);
    assert_eq!(subagent_files, Some(1));
    assert!(result.partial);
    assert_eq!(fs::read_to_string(parent).unwrap(), original);
}

#[tokio::test]
async fn source_verifies_codex_file_identity_and_reads_a_large_log_tail() {
    const ID: &str = "0452ef55-ed70-4f22-9fd7-0c2b457f8f2e";
    let home = Temporary::new();
    let sessions = home.0.join(".codex/sessions/2026/11");
    let newest = sessions.join("19");
    let verified = sessions.join("18");
    fs::create_dir_all(&newest).unwrap();
    fs::create_dir_all(&verified).unwrap();
    fs::write(
        newest.join(format!("rollout-2026-11-19-test-{ID}.jsonl")),
        b"{\"type\":\"session_meta\",\"payload\":{\"id\":\"different\"}}\n",
    )
    .unwrap();
    let selected = verified.join(format!("rollout-2026-11-18-test-{ID}.jsonl"));
    let mut log = fs::File::create(&selected).unwrap();
    writeln!(
        log,
        "{}",
        json!({"type":"session_meta","payload":{"id":ID,"other":"hidden text"}})
    )
    .unwrap();
    log.write_all(&vec![b'x'; 2 * 1024 * 1024 + 4096]).unwrap();
    writeln!(log).unwrap();
    writeln!(
        log,
        "{}",
        json!({"type":"turn_context","payload":{"model":"gpt-test"}})
    )
    .unwrap();
    writeln!(log, "{}", json!({"type":"event_msg","payload":{"type":"token_count","info":{
        "total_token_usage":{"input_tokens":110,"output_tokens":15,"total_tokens":125,"cached_input_tokens":20},
        "last_token_usage":{"total_tokens":35},"model_context_window":128,
    }}})).unwrap();
    write!(
        log,
        "{}",
        json!({"type":"event_msg","payload":{"type":"token_count","info":{
            "total_token_usage":{"input_tokens":100000,"output_tokens":1,"total_tokens":100001}
        }}})
    )
    .unwrap();
    drop(log);
    let before = fs::read(&selected).unwrap();
    let sources = Sources::new(Some(home.0.clone()), None, None);
    let result =
        run(move |context| sources.read(context, Engine::Codex, &SessionId::parse(ID).unwrap()))
            .await;
    let State::Recorded(Usage::Cumulative {
        model,
        tokens,
        context,
        ..
    }) = result.state
    else {
        panic!("expected recorded Codex usage");
    };
    assert!(result.partial);
    assert_eq!(tokens.total, 125);
    assert_eq!(tokens.input, 90);
    assert_eq!(
        context,
        Some(ContextTokens {
            tokens: 35,
            window: Some(128)
        })
    );
    assert_eq!(model.unwrap().as_str(), "gpt-test");
    assert_eq!(fs::read(selected).unwrap(), before);
}

#[tokio::test]
async fn source_finishes_with_known_limits_and_distinguishes_absent_records() {
    let home = Temporary::new();
    let parent = home.0.join(".claude/projects/project");
    let child = parent.join("conversation/subagents");
    fs::create_dir_all(&child).unwrap();
    fs::write(parent.join("conversation.jsonl"), event("parent", 1)).unwrap();
    for i in 0..=16 {
        fs::write(
            child.join(format!("agent-{i:02}.jsonl")),
            event(&format!("child_{i}"), 1),
        )
        .unwrap();
    }
    let sources = Sources::new(Some(home.0.clone()), None, None);
    let (result, missing) = run(move |context| {
        Ok((
            sources.read(
                context,
                Engine::Claude,
                &SessionId::parse("conversation").unwrap(),
            )?,
            sources.read(
                context,
                Engine::Claude,
                &SessionId::parse("missing").unwrap(),
            )?,
        ))
    })
    .await;
    let State::Recorded(Usage::Transcript {
        tokens,
        subagents,
        subagent_files,
        ..
    }) = result.state
    else {
        panic!("expected recorded Claude usage");
    };
    assert_eq!(subagents.total, 32);
    assert_eq!(subagent_files, Some(16));
    assert_eq!(tokens.total, 34);
    assert!(result.partial);
    assert_eq!(
        missing,
        Reading {
            state: State::Unavailable,
            partial: false
        }
    );
}

#[tokio::test]
async fn an_exact_window_preserves_the_descriptor_position_and_total_read_budget() {
    let home = Temporary::new();
    let path = home.0.join("record");
    fs::write(&path, b"prefix\nsuffix\n").unwrap();
    run(move |context| {
        let file = BoundedFile::open(context, &path, ReadPolicy::private(80)?)?;
        assert_eq!(file.read_window_stable(context, 7, 7)?, b"suffix\n");
        assert_eq!(file.read_window_stable(context, 0, 6)?, b"prefix");
        assert_eq!(
            file.read_window_stable(context, 13, 2).unwrap_err().kind,
            Kind::InvalidLimit
        );
        let mut search = Search {
            bytes: READ_BYTES - 2,
            ..Search::default()
        };
        assert!(search.window(context, &file, 0, 3)?.is_none());
        assert!(search.partial);
        assert_eq!(search.window(context, &file, 0, 2)?.unwrap(), b"pr");
        assert!(search.window(context, &file, 0, 1)?.is_none());
        assert_eq!(file.read_stable(context)?, b"prefix\nsuffix\n");
        Ok(())
    })
    .await;
}

#[test]
fn copilot_home_follows_selected_session_root_and_rejects_unsafe_paths() {
    let mut sources = Sources::new(Some(std::path::PathBuf::from("/private/home")), None, None);
    assert_eq!(
        sources.copilot_home(),
        Some(std::path::Path::new("/private/home/.copilot"))
    );
    // This is the same selected root set by from_environment for COPILOT_HOME.
    sources.copilot = Some(std::path::PathBuf::from("/private/custom/session-state"));
    assert_eq!(
        sources.copilot_home(),
        Some(std::path::Path::new("/private/custom"))
    );
    sources.copilot = Some(std::path::PathBuf::from("relative/session-state"));
    assert!(sources.copilot_home().is_none());
    sources.copilot = Some(std::path::PathBuf::from(
        "/private/../elsewhere/session-state",
    ));
    assert!(sources.copilot_home().is_none());
}
