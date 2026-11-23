use super::*;
use crate::runtime::test_graph_pty::{recording_agent, recording_key_agent};
use sodashitsu_agent_observation::Evidence;
use std::path::{Path, PathBuf};

struct Target {
    pane: Uuid,
    received: PathBuf,
    mode: Option<PathBuf>,
}

async fn supervisor(fixture: &AgentHttpFixture, socket: &mut Socket, changeable: bool) -> Target {
    let folder = fixture.root.join("group-recipient");
    let (launcher, received, mode) = if changeable {
        let (launcher, received, mode) = recording_key_agent(&folder);
        (launcher, received, Some(mode))
    } else {
        let (launcher, received) = recording_agent(&folder);
        (launcher, received, None)
    };
    let (pane, _) = graph_web_start_pane(fixture, socket, launcher).await;
    Target {
        pane,
        received,
        mode,
    }
}

async fn save_group(socket: &mut Socket, revision: u64, operations: Vec<Value>) -> Vec<Value> {
    send(socket, edit(2, revision, operations)).await;
    let saved = reply(socket, 2).await;
    assert_eq!(saved["result"]["revision"], revision + 1, "{saved}");
    saved["result"]["links"].as_array().unwrap().clone()
}

async fn capture(path: &Path, offset: usize, suffix: &[u8]) -> Vec<u8> {
    timeout(WAIT * 2, async {
        loop {
            let bytes = std::fs::read(path).unwrap_or_default();
            if let Some(packet) = bytes.get(offset..)
                && packet.ends_with(suffix)
            {
                return packet.to_vec();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "expected a PTY packet ending with {suffix:?} at offset {offset}, saw {:?}",
            std::fs::read(path)
        )
    })
}

fn check_group(bytes: &[u8], members: &[Uuid], omitted: &[Uuid]) {
    assert!(bytes.starts_with(b"\x1b[200~"));
    let text = std::str::from_utf8(bytes).unwrap();
    assert!(text.contains("あなたは Sodashitsu の監督役です"));
    assert_eq!(text.matches("\x1b[200~").count(), 1);
    for pane in members {
        assert!(text.contains(&pane.to_string()), "{text}");
    }
    for pane in omitted {
        assert!(!text.contains(&pane.to_string()), "{text}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn supervision_waits_for_idle_and_retries_a_definite_zero_once() {
    let fixture = AgentHttpFixture::new().await;
    let (mut socket, _) = connected(&fixture).await;
    let target = supervisor(&fixture, &mut socket, true).await;
    let waiting = target.mode.as_ref().unwrap();
    std::fs::write(waiting, b"show").unwrap();
    let (child, run) = graph_web_start_pane(&fixture, &mut socket, PathBuf::from("/bin/cat")).await;
    let reporter = prompt_reporter(&fixture, child, run).await;
    reporter
        .send(Event::Start {
            engine: Engine::Claude,
            session: SessionId::parse("1c0100f1-ad0e-4e96-b960-62b43c591541").unwrap(),
            source: Source::Startup,
        })
        .await;
    let links = save_group(&mut socket, 0, vec![supervise(child, target.pane)]).await;
    let link = &links[0]["id"];
    graph_screen_ready(&fixture, target.pane, Evidence::ScreenBlocked).await;
    tokio::time::sleep(Duration::from_millis(2150)).await;
    assert!(std::fs::read(&target.received).unwrap().is_empty());
    assert!(history(&mut socket, 71, None).await.is_empty());

    let owner = fixture
        .server
        .shared
        .panes
        .graph_owner_for_test(target.pane)
        .await
        .unwrap();
    let (captured, release) = owner.pause_next_graph_receipt(true);
    std::fs::write(waiting.with_file_name("repaint"), b"idle").unwrap();
    timeout(WAIT, captured).await.unwrap().unwrap();
    release.send(()).unwrap();
    let failed = recorded_history(&mut socket, link).await;
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert_eq!(failed[0]["reason"], "unwritten");
    assert!(std::fs::read(&target.received).unwrap().is_empty());
    let sent = capture(&target.received, 0, b"\x1b[201~\r").await;
    check_group(&sent, &[child], &[]);
    assert!(
        std::str::from_utf8(&sent)
            .unwrap()
            .contains(&format!("{child}・claude・手元"))
    );
    let runs = timeout(WAIT, async {
        loop {
            let runs = history(&mut socket, 71, None).await;
            if runs.len() == 2 {
                break runs;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(runs[0]["result"], "sent");
    assert_eq!(runs[1]["reason"], "unwritten");
    assert_eq!(get(&mut socket, 3).await["result"]["revision"], 1);
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn supervision_pause_after_body_stops_the_physical_submit() {
    let fixture = AgentHttpFixture::new().await;
    let (mut socket, _) = connected(&fixture).await;
    let target = supervisor(&fixture, &mut socket, false).await;
    let child = other_pane(&fixture, &mut socket).await;
    let links = save_group(&mut socket, 0, vec![supervise(child, target.pane)]).await;
    let body = capture(&target.received, 0, b"\x1b[201~").await;
    check_group(&body, &[child], &[]);
    save_group(&mut socket, 1, global_pause()).await;
    let runs = recorded_history(&mut socket, &links[0]["id"]).await;
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0]["reason"], "partial");
    assert_eq!(std::fs::read(&target.received).unwrap(), body);
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn supervision_missing_receipt_is_not_replayed_on_the_real_pty() {
    let fixture = AgentHttpFixture::new().await;
    let (mut socket, _) = connected(&fixture).await;
    let target = supervisor(&fixture, &mut socket, false).await;
    let child = other_pane(&fixture, &mut socket).await;
    let links = save_group(&mut socket, 0, vec![supervise(child, target.pane)]).await;
    fixture
        .server
        .shared
        .panes
        .graph_owner_for_test(target.pane)
        .await
        .unwrap()
        .omit_next_graph_receipt();
    let sent = capture(&target.received, 0, b"\x1b[201~\r").await;
    check_group(&sent, &[child], &[]);
    let failed = recorded_history(&mut socket, &links[0]["id"]).await;
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert_eq!(failed[0]["reason"], "write_unknown");
    tokio::time::sleep(Duration::from_millis(6200)).await;
    assert_eq!(std::fs::read(&target.received).unwrap(), sent);
    assert_eq!(history(&mut socket, 71, None).await, failed);
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn supervision_front_process_replacement_does_not_rearm_the_same_group() {
    let fixture = AgentHttpFixture::new().await;
    let (mut socket, _) = connected(&fixture).await;
    let target = supervisor(&fixture, &mut socket, true).await;
    let child = other_pane(&fixture, &mut socket).await;
    let links = save_group(&mut socket, 0, vec![supervise(child, target.pane)]).await;
    let sent = capture(&target.received, 0, b"\x1b[201~\r").await;
    let runs = recorded_history(&mut socket, &links[0]["id"]).await;
    assert_eq!(runs[0]["result"], "sent");
    let status = fixture
        .client
        .get(format!(
            "{}/api/v1/panes/{}/status",
            fixture.server.url(),
            target.pane,
        ))
        .header("cookie", &fixture.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(status.status(), 200);
    let pid = status.json::<Value>().await.unwrap()["pid"]
        .as_u64()
        .unwrap();
    let process = PathBuf::from(format!("/proc/{pid}/exe"));
    let replacement = target.mode.unwrap().with_file_name("replacement");
    assert_ne!(
        std::fs::read_link(&process).unwrap(),
        replacement.join("codex")
    );
    std::fs::write(replacement.join("go"), b"replace").unwrap();
    timeout(WAIT, async {
        while std::fs::read_link(&process).ok() != Some(replacement.join("codex")) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(6100)).await;
    assert_eq!(std::fs::read(&target.received).unwrap(), sent);
    assert_eq!(history(&mut socket, 71, None).await, runs);
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn supervision_edit_after_body_records_only_surviving_old_links() {
    let fixture = AgentHttpFixture::new().await;
    let (mut socket, _) = connected(&fixture).await;
    let target = supervisor(&fixture, &mut socket, false).await;
    let first = other_pane(&fixture, &mut socket).await;
    let removed = other_pane(&fixture, &mut socket).await;
    let next = other_pane(&fixture, &mut socket).await;
    let links = save_group(
        &mut socket,
        0,
        vec![
            supervise(first, target.pane),
            supervise(removed, target.pane),
        ],
    )
    .await;
    let body = capture(&target.received, 0, b"\x1b[201~").await;
    check_group(&body, &[first, removed], &[next]);
    let next_links = save_group(
        &mut socket,
        1,
        vec![
            json!({"op":"remove","id":links[1]["id"]}),
            supervise(next, target.pane),
        ],
    )
    .await;
    let new_link = next_links
        .iter()
        .find(|link| link["from"] == json!(next))
        .unwrap();
    let history = recorded_history(&mut socket, &links[0]["id"]).await;
    assert_eq!(history[0]["reason"], "partial", "{history:?}");
    assert!(
        super::history(&mut socket, 71, Some(json!({"link_id":new_link["id"]})))
            .await
            .is_empty()
    );
    assert!(
        super::history(&mut socket, 71, Some(json!({"link_id":links[1]["id"]})))
            .await
            .is_empty()
    );
    assert_eq!(std::fs::read(&target.received).unwrap(), body);

    let sent = capture(&target.received, body.len(), b"\x1b[201~\r").await;
    check_group(&sent, &[first, next], &[removed]);
    let runs = recorded_history(&mut socket, &new_link["id"]).await;
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0]["result"], "sent");
    drop(socket);
    fixture.finish().await;
}
