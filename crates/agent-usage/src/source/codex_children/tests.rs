use super::*;
use crate::source::tests::{Temporary, run};
use serde_json::json;
use std::{fs, io::Write};

const PARENT: &str = "11111111-1111-4111-8111-111111111111";
const CHILD: &str = "22222222-2222-4222-8222-222222222222";
fn event(id: &str, kind: &str) -> String {
    format!(
        "{}\n",
        json!({"type":"event_msg","timestamp":"2026-01-01T00:00:01Z","payload":{"type":"item_completed","thread_id":PARENT,"item":{"type":"SubAgentActivity","id":id,"agent_thread_id":CHILD,"kind":kind,"reasoning_effort":"high"}}})
    )
}
fn setup(home: &Temporary) -> (Sources, PathBuf, PathBuf) {
    let root = home.0.join(".codex/sessions/2026/01/01");
    fs::create_dir_all(&root).unwrap();
    let cwd = home.0.join("project");
    fs::create_dir_all(&cwd).unwrap();
    let path = root.join(format!("rollout-2026-01-01T00-00-00-{PARENT}.jsonl"));
    let header = json!({"type":"session_meta","payload":{"id":PARENT,"cwd":cwd.to_str().unwrap()}});
    fs::write(&path, format!("{header}\n{}", event("start", "started"))).unwrap();
    (Sources::new(Some(home.0.clone()), None, None), path, cwd)
}

#[tokio::test]
async fn append_and_unfinished_line_never_expose_an_old_prefix() {
    let home = Temporary::new();
    let (sources, path, cwd) = setup(&home);
    run(move |ctx| {
        let session = SessionId::parse(PARENT).unwrap();
        let (scan, first) =
            sources.codex_children(ctx, &session, &cwd, CodexParentScan::default())?;
        assert_eq!(first.status, "ok");
        let first_namespace = first.namespace.unwrap();
        let child = &first.snapshot.unwrap().items[0];
        assert_eq!(child.id, CHILD);
        assert_eq!(child.state, Some("unknown"));
        assert!(child.reasoning_effort.is_none());
        let end = event("end", "completed");
        let mut f = fs::OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all(&end.as_bytes()[..end.len() - 1]).unwrap();
        drop(f);
        let (scan, pending) = sources.codex_children(ctx, &session, &cwd, scan)?;
        assert_eq!(pending.status, "pending");
        assert!(pending.snapshot.is_none());
        assert!(pending.terminals.is_empty());
        let mut f = fs::OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all(b"\n").unwrap();
        drop(f);
        let (_, done) = sources.codex_children(ctx, &session, &cwd, scan)?;
        assert_eq!(done.status, "ok");
        assert_eq!(done.namespace.as_deref(), Some(first_namespace.as_str()));
        assert_eq!(done.snapshot.unwrap().count, 0);
        assert_eq!(done.terminals.len(), 1);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn replacement_resets_namespace_and_parent_cwd_is_required() {
    let home = Temporary::new();
    let (sources, path, cwd) = setup(&home);
    run(move |ctx| {
        let session = SessionId::parse(PARENT).unwrap();
        let (scan, first) =
            sources.codex_children(ctx, &session, &cwd, CodexParentScan::default())?;
        let namespace = first.namespace.unwrap();
        fs::rename(&path, path.with_extension("old")).unwrap();
        let header =
            json!({"type":"session_meta","payload":{"id":PARENT,"cwd":cwd.to_str().unwrap()}});
        fs::write(&path, format!("{header}\n{}", event("second", "started"))).unwrap();
        let (scan, second) = sources.codex_children(ctx, &session, &cwd, scan)?;
        assert_eq!(second.status, "ok");
        assert_ne!(second.namespace.unwrap(), namespace);
        assert_eq!(second.snapshot.unwrap().count, 1);
        let (_, wrong) = sources.codex_children(ctx, &session, Path::new("/wrong"), scan)?;
        assert_eq!(wrong.status, "unavailable");
        assert!(wrong.snapshot.is_none());
        assert!(wrong.terminals.is_empty());
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn bounded_scan_continues_through_a_large_irrelevant_record() {
    let home = Temporary::new();
    let (sources, path, cwd) = setup(&home);
    run(move |ctx| {
        let mut f = fs::OpenOptions::new().append(true).open(path).unwrap();
        f.write_all(b"{\"type\":\"response_item\",\"payload\":{\"text\":\"")
            .unwrap();
        f.write_all(&vec![b'x'; READ_BYTES + 1024]).unwrap();
        f.write_all(b"\"}}\n").unwrap();
        drop(f);
        let session = SessionId::parse(PARENT).unwrap();
        let (scan, first) =
            sources.codex_children(ctx, &session, &cwd, CodexParentScan::default())?;
        assert_eq!(first.status, "pending");
        assert!(first.snapshot.is_none());
        let (_, second) = sources.codex_children(ctx, &session, &cwd, scan)?;
        assert_eq!(second.status, "ok");
        assert_eq!(second.snapshot.unwrap().count, 1);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn same_length_rewrite_and_missing_source_retire_previous_facts() {
    let home = Temporary::new();
    let (sources, path, cwd) = setup(&home);
    run(move |ctx| {
        let session = SessionId::parse(PARENT).unwrap();
        let (scan, first) =
            sources.codex_children(ctx, &session, &cwd, CodexParentScan::default())?;
        let old = first.namespace.unwrap();
        let bytes = fs::read_to_string(&path)
            .unwrap()
            .replace("\"started\"", "\"unknown\"");
        fs::write(&path, bytes).unwrap();
        let (scan, changed) = sources.codex_children(ctx, &session, &cwd, scan)?;
        assert_ne!(changed.namespace.as_deref(), Some(old.as_str()));
        assert!(changed.snapshot.is_none());
        fs::remove_file(&path).unwrap();
        let (_, missing) = sources.codex_children(ctx, &session, &cwd, scan)?;
        assert_eq!(missing.status, "unavailable");
        assert!(missing.snapshot.is_none());
        Ok(())
    })
    .await;
}
