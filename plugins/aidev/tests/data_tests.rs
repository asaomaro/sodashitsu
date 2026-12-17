use soda_plugin_aidev::data::{
    self, BoxFuture, CliRunner, StatusCache, WaitMode, data_signature, find_cli, load_doc,
    load_overview, load_work_detail, parse_events, parse_state, parse_tasks,
};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tempfile::TempDir;

const SAMPLE_TSV: &str = "\
work\t20261001-active-a\t#12\tautonomous\tcoding\ttest\tactive\t未deliver: 20260901-done-b
work\t20260901-done-b\t-\tstandard\tdeliver\t-\tdone\tok
";

fn put(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, content).unwrap();
}

fn sample_project(root: &Path) {
    put(root, ".aidev/current", "20261001-active-a\n");
    put(
        root,
        ".aidev/works/20261001-active-a/state.yml",
        "current: coding\nmode: autonomous\nprofile: full\napproved: [requirements, design, tasks]\ndependsOn: [20260901-done-b]\n",
    );
    put(
        root,
        ".aidev/works/20261001-active-a/tasks.md",
        "- [x] T1\n- [ ] T2\n  - [ ] nested\n- [ ] T3\n",
    );
    put(
        root,
        ".aidev/works/20261001-active-a/requirements.md",
        "# 要件\n本文\n",
    );
    put(root, ".aidev/works/20261001-active-a/design.md", "# 設計\n");
    let mut events = String::from("events:\n");
    for i in 0..40 {
        events.push_str(&format!(
            "  - {{ ts: 2026-10-01T00:{i:02}:00Z, phase: coding, event: task_done, task: T{i} }}\n"
        ));
    }
    put(root, ".aidev/works/20261001-active-a/metrics.yml", &events);
    put(
        root,
        ".aidev/works/20260901-done-b/state.yml",
        "current: deliver\napproved: [requirements, design, tasks, coding, test, review, deliver]\n",
    );
    put(
        root,
        ".aidev/works/20260801-abandoned-c/state.yml",
        "status: abandoned\ncurrent: design\n",
    );
    std::fs::create_dir_all(root.join(".aidev/works/20260701-broken-d")).unwrap();
    put(
        root,
        ".aidev/works/20260601-weird-e/state.yml",
        "not a yaml line\ncurrent: tasks # comment\n  nested: ignored\n",
    );
    put(
        root,
        ".aidev/backlog/roadmap.md",
        "- [ ] item 1\n- [x] done 1\n- [ ] item 2\n",
    );
}

struct MockCli {
    calls: AtomicUsize,
    output: Option<String>,
}

impl CliRunner for MockCli {
    fn run_status<'a>(&'a self, _cli: &'a Path, _root: &'a Path) -> BoxFuture<'a, Option<String>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let out = self.output.clone();
        Box::pin(async move { out })
    }
}

#[tokio::test]
async fn overview_distinguishes_active_done_abandoned_broken_and_weird() {
    let dir = TempDir::new().unwrap();
    sample_project(dir.path());
    let cache = StatusCache::new(
        Arc::new(MockCli {
            calls: AtomicUsize::new(0),
            output: None,
        }),
        Some(PathBuf::from("/nonexistent-aidev-home")),
    );
    let o = load_overview(dir.path(), &cache, WaitMode::NoWait, None).await;
    assert!(o.available);
    assert_eq!(o.total, 5);
    assert_eq!(o.current.as_deref(), Some("20261001-active-a"));
    let by_slug = |s: &str| o.works.iter().find(|w| w.slug == s).unwrap();
    let a = by_slug("20261001-active-a");
    assert_eq!(a.state, "active");
    assert_eq!(a.current, "coding");
    assert_eq!(a.approved, vec!["requirements", "design", "tasks"]);
    assert_eq!(a.depends_on, vec!["20260901-done-b"]);
    assert_eq!(a.tasks.done, 1);
    assert_eq!(a.tasks.total, 3);
    assert!(a.is_current);
    assert_eq!(by_slug("20260901-done-b").state, "done");
    assert_eq!(by_slug("20260801-abandoned-c").state, "abandoned");
    assert_eq!(by_slug("20260701-broken-d").state, "broken");
    assert!(by_slug("20260701-broken-d").broken);
    assert_eq!(by_slug("20260601-weird-e").state, "active");
    assert_eq!(by_slug("20260601-weird-e").current, "tasks");
    assert!(!o.cli);
}

#[tokio::test]
async fn cli_status_merges_next_and_deps_and_caches_by_signature() {
    let dir = TempDir::new().unwrap();
    sample_project(dir.path());
    put(
        dir.path(),
        ".claude/skills/aidev-docs/bin/aidev",
        "#!/bin/sh\n",
    );
    let runner = Arc::new(MockCli {
        calls: AtomicUsize::new(0),
        output: Some(SAMPLE_TSV.to_owned()),
    });
    let cache = StatusCache::new(runner.clone(), Some(PathBuf::from("/nonexistent-home")));
    let o = load_overview(dir.path(), &cache, WaitMode::Always, None).await;
    assert!(o.cli);
    assert_eq!(runner.calls.load(Ordering::SeqCst), 1);
    let a = o
        .works
        .iter()
        .find(|w| w.slug == "20261001-active-a")
        .unwrap();
    assert_eq!(a.next, "test");
    assert!(a.deps.contains("未deliver"));
    let _ = load_overview(dir.path(), &cache, WaitMode::Always, None).await;
    assert_eq!(runner.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn find_cli_prefers_project_claude_then_agents_then_home() {
    let dir = TempDir::new().unwrap();
    let home = dir.path().join("home");
    let proj = dir.path().join("proj");
    put(&home, ".claude/skills/aidev-docs/bin/aidev", "");
    assert_eq!(
        find_cli(&proj, Some(&home)).await,
        Some(home.join(".claude/skills/aidev-docs/bin/aidev"))
    );
    put(&proj, ".agents/skills/aidev-docs/bin/aidev", "");
    assert_eq!(
        find_cli(&proj, Some(&home)).await,
        Some(proj.join(".agents/skills/aidev-docs/bin/aidev"))
    );
    put(&proj, ".claude/skills/aidev-docs/bin/aidev", "");
    assert_eq!(
        find_cli(&proj, Some(&home)).await,
        Some(proj.join(".claude/skills/aidev-docs/bin/aidev"))
    );
}

#[tokio::test]
async fn work_detail_phases_docs_events_and_tasks() {
    let dir = TempDir::new().unwrap();
    sample_project(dir.path());
    let cache = StatusCache::new(
        Arc::new(MockCli {
            calls: AtomicUsize::new(0),
            output: None,
        }),
        None,
    );
    let d = load_work_detail(dir.path(), "20261001-active-a", &cache, WaitMode::NoWait)
        .await
        .unwrap();
    let phase = |name: &str| d.phases.iter().find(|p| p.phase == name).unwrap();
    assert_eq!(phase("requirements").status, "approved");
    assert_eq!(phase("coding").status, "current");
    assert_eq!(phase("test").status, "pending");
    assert!(phase("research").dim);
    assert!(!phase("design").dim);
    assert!(phase("requirements").has_doc);
    let doc_names: Vec<&str> = d.docs.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(doc_names, vec!["design.md", "requirements.md", "tasks.md"]);
    assert_eq!(d.events.len(), 30);
    assert!(d.events[0].note.contains("T39"));
    assert_eq!(
        d.tasks_list.iter().map(|t| t.done).collect::<Vec<_>>(),
        vec![true, false, false]
    );
}

#[tokio::test]
async fn load_doc_rejects_traversal_and_caps_512kib() {
    let dir = TempDir::new().unwrap();
    sample_project(dir.path());
    let slug = "20261001-active-a";
    let ok = load_doc(dir.path(), slug, "requirements.md").await.unwrap();
    assert!(ok.text.contains("要件"));
    for bad in [
        "../state.yml",
        "a/b.md",
        "..\\state.yml",
        "state.yml",
        ".md",
        "nope.md",
        "..md",
        "x\0.md",
    ] {
        assert!(load_doc(dir.path(), slug, bad).await.is_err(), "{bad}");
    }
    assert!(
        load_doc(dir.path(), "../etc", "requirements.md")
            .await
            .is_err()
    );
    assert!(
        load_doc(dir.path(), "no-such-work", "requirements.md")
            .await
            .is_err()
    );

    let big_content = "あ".repeat(300_000);
    put(
        dir.path(),
        ".aidev/works/20261001-active-a/big.md",
        &big_content,
    );
    let big = load_doc(dir.path(), slug, "big.md").await.unwrap();
    assert!(big.truncated);
    assert!(big.text.len() <= data::LIMIT_DOC_BYTES + 4);
}

#[cfg(unix)]
#[tokio::test]
async fn symlinks_escaping_project_are_rejected() {
    use std::os::unix::fs::symlink;

    let dir = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    sample_project(dir.path());
    put(outside.path(), "secret.md", "SECRET");
    symlink(
        outside.path().join("secret.md"),
        dir.path().join(".aidev/works/20261001-active-a/link.md"),
    )
    .unwrap();
    let cache = StatusCache::new(
        Arc::new(MockCli {
            calls: AtomicUsize::new(0),
            output: None,
        }),
        None,
    );
    let d = load_work_detail(dir.path(), "20261001-active-a", &cache, WaitMode::NoWait)
        .await
        .unwrap();
    assert!(!d.docs.iter().any(|x| x.name == "link.md"));
    assert!(
        load_doc(dir.path(), "20261001-active-a", "link.md")
            .await
            .is_err()
    );

    put(outside.path(), "work/state.yml", "current: coding\n");
    symlink(
        outside.path().join("work"),
        dir.path().join(".aidev/works/20260501-linked"),
    )
    .unwrap();
    let o = load_overview(dir.path(), &cache, WaitMode::NoWait, None).await;
    assert!(!o.works.iter().any(|w| w.slug == "20260501-linked"));

    let other = TempDir::new().unwrap();
    put(
        outside.path(),
        "aidev/works/x/state.yml",
        "current: coding\n",
    );
    symlink(outside.path().join("aidev"), other.path().join(".aidev")).unwrap();
    let e = load_overview(other.path(), &cache, WaitMode::NoWait, None).await;
    assert!(!e.available);

    std::fs::remove_dir_all(dir.path().join(".aidev/backlog")).unwrap();
    put(outside.path(), "secret-backlog.md", "- [ ] secret\n");
    symlink(outside.path(), dir.path().join(".aidev/backlog")).unwrap();
    let o2 = load_overview(dir.path(), &cache, WaitMode::NoWait, None).await;
    assert!(o2.backlog.is_empty());
}

#[tokio::test]
async fn backlog_and_signature_and_parsers() {
    let dir = TempDir::new().unwrap();
    sample_project(dir.path());
    let many: String = (0..80).map(|i| format!("- [ ] 項目 {i}\n")).collect();
    put(
        dir.path(),
        ".aidev/backlog/many.md",
        &(many + "- [x] 済み\n"),
    );
    let cache = StatusCache::new(
        Arc::new(MockCli {
            calls: AtomicUsize::new(0),
            output: None,
        }),
        None,
    );
    let o = load_overview(dir.path(), &cache, WaitMode::NoWait, None).await;
    let roadmap = o.backlog.iter().find(|b| b.file == "roadmap.md").unwrap();
    assert_eq!((roadmap.todo, roadmap.done), (2, 1));
    let m = o.backlog.iter().find(|b| b.file == "many.md").unwrap();
    assert_eq!((m.todo, m.items.len()), (80, 50));

    let sig1 = data_signature(dir.path()).await;
    assert_eq!(data_signature(dir.path()).await, sig1);
    put(
        dir.path(),
        ".aidev/works/20261001-active-a/tasks.md",
        "- [x] T1\n- [x] T2\n",
    );
    assert_ne!(data_signature(dir.path()).await, sig1);
    assert_eq!(data_signature(&dir.path().join("none")).await, "none");

    let s = parse_state(
        "a: [x, \"y z\", 'w']\nb: \"quoted # not comment\"\nc: v # comment\nc: second\n  nested: 1\n# c2: skip\n__proto__: [a]\nconstructor: x\nprototype: y\n",
    );
    assert_eq!(s.get("a").unwrap().as_list(), vec!["x", "y z", "w"]);
    assert_eq!(s.get("b").unwrap().as_str(), Some("quoted # not comment"));
    assert_eq!(s.get("c").unwrap().as_str(), Some("v"));
    assert!(!s.contains_key("nested"));
    assert!(!s.contains_key("__proto__"));
    assert!(!s.contains_key("constructor"));
    assert!(!s.contains_key("prototype"));

    let t = parse_tasks("- [X] a\n- [ ] b\n  - [ ] c\n");
    assert_eq!((t.done, t.total, t.items.len()), (1, 2, 2));

    let ev =
        parse_events("  - { ts: 2026-10-01T00:00:00Z, phase: coding, event: done, task: T1 }\n");
    assert_eq!(ev.len(), 1);
    assert_eq!(ev[0].note, "T1");
}
