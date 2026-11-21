use super::*;
use crate::runtime::{http::AgentHttpFixture, work_transfer::tests as shared};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::MetadataExt};

const WAIT: Duration = Duration::from_secs(4);
const SESSION: &str = "11111111-1111-4111-8111-111111111111";
const RECORD: &[u8] =
    b"{\"type\":\"user\",\"sessionId\":\"11111111-1111-4111-8111-111111111111\",\"message\":{\"content\":\"task\"}}\n";

fn start(f: &AgentHttpFixture, memories: Value) -> ImportStart {
    ImportStart::parse(json!({
        "workspace_id": f.workspace,
        "expected_folder": f.root.join("project"),
        "meta": {
            "kind": "claude",
            "session_id": SESSION,
            "source_pane_id": f.pane,
            "bytes": RECORD.len(),
            "sha256": sodashitsu_workspace_files::Version::of(RECORD),
            "memories": memories,
            "warnings": []
        }
    }))
    .unwrap()
}

fn chunk(id: Uuid, offset: u64, name: Option<&str>, bytes: &[u8]) -> ImportChunk {
    let mut value = json!({"id":id,"offset":offset,"data":STANDARD.encode(bytes)});
    if let Some(name) = name {
        value["memory"] = json!(name);
    }
    ImportChunk::parse(value).unwrap()
}

async fn begin(f: &AgentHttpFixture, owner: &Owner, memories: Value) -> (Uuid, String) {
    let broker = &f.server.shared.work_transfer;
    let source = f.server.shared.panes.source();
    let deadline = Instant::now() + START_TIME;
    let prepared = broker
        .prepare_upload(owner, source.clone(), start(f, memories), deadline)
        .await
        .unwrap();
    assert_eq!(prepared.incoming.file.metadata().unwrap().nlink(), 0);
    let wire: Value = serde_json::from_str(&prepared.encode(1)).unwrap();
    let id = prepared.id;
    let directory = wire["result"]["directory"].as_str().unwrap().to_owned();
    assert_eq!(wire["result"]["id"], id.to_string());
    let watch = broker
        .register_upload(owner, &source, &prepared, deadline, || Ok(()))
        .unwrap();
    broker.watch_upload(owner, prepared, watch);
    (id, directory)
}

async fn send(
    broker: &Broker,
    owner: &Owner,
    chunk: ImportChunk,
    reject_reply: bool,
) -> Result<u64> {
    let deadline = Instant::now() + READ_TIME;
    let part = broker.upload_part(owner, chunk, deadline).await?;
    let wire: Value = serde_json::from_str(&part.encode(1)).unwrap();
    broker.publish_upload_part(owner, &part, deadline, || {
        if reject_reply {
            Err(Failure::Transport)
        } else {
            Ok(())
        }
    })?;
    Ok(wire["result"]["offset"].as_u64().unwrap())
}

#[tokio::test]
async fn upload_rejects_wrong_owner_and_position_then_continues_at_the_same_offset() {
    let f = AgentHttpFixture::with_nested_project().await;
    let broker = &f.server.shared.work_transfer;
    let source = f.server.shared.panes.source();
    let (owner_lease, owner) = shared::owner(&f);
    let (other_lease, other) = shared::owner(&f);
    let (id, directory) = begin(
        &f,
        &owner,
        json!([
            {"name":"empty.md","bytes":0},
            {"name":"MEMORY.md","bytes":5},
            {"name":"final-empty.md","bytes":0}
        ]),
    )
    .await;
    shared::failed(
        send(broker, &other, chunk(id, 0, None, RECORD), false).await,
        agents::Failure::NotFound.into(),
    );
    shared::failed(
        send(
            broker,
            &owner,
            chunk(id, 0, Some("MEMORY.md"), b"hello"),
            false,
        )
        .await,
        agents::Failure::Invalid.into(),
    );
    assert_eq!(
        send(broker, &owner, chunk(id, 0, None, &RECORD[..4]), false)
            .await
            .unwrap(),
        4
    );
    shared::failed(
        send(broker, &owner, chunk(id, 0, None, &RECORD[..4]), false).await,
        agents::Failure::Invalid.into(),
    );
    shared::failed(
        broker
            .finish_upload(&owner, source.clone(), id, Instant::now() + FINISH_TIME)
            .await,
        agents::Failure::Invalid.into(),
    );
    assert_eq!(
        send(broker, &owner, chunk(id, 4, None, &RECORD[4..]), false)
            .await
            .unwrap(),
        RECORD.len() as u64
    );
    assert_eq!(
        send(
            broker,
            &owner,
            chunk(id, 0, Some("MEMORY.md"), b"hello"),
            false
        )
        .await
        .unwrap(),
        5
    );
    assert_eq!(
        broker
            .finish_upload(&owner, source.clone(), id, Instant::now() + FINISH_TIME)
            .await
            .unwrap()
            .directory(),
        directory
    );
    shared::failed(
        broker
            .finish_upload(&owner, source, id, Instant::now() + FINISH_TIME)
            .await,
        agents::Failure::NotFound.into(),
    );
    let target = f.root.join("project").join(directory);
    assert_eq!(fs::read(target.join("transcript.jsonl")).unwrap(), RECORD);
    assert_eq!(fs::read(target.join("MEMORY.md")).unwrap(), b"hello");
    assert!(fs::read(target.join("empty.md")).unwrap().is_empty());
    assert!(fs::read(target.join("final-empty.md")).unwrap().is_empty());
    drop((owner_lease, other_lease));
    f.finish().await;
}

#[tokio::test]
async fn a_failed_partial_write_or_reply_discards_the_receipt_and_file() {
    let f = AgentHttpFixture::with_nested_project().await;
    let broker = &f.server.shared.work_transfer;
    let (lease, owner) = shared::owner(&f);
    for write_fails in [false, true] {
        let (id, directory) = begin(&f, &owner, json!([])).await;
        if write_fails {
            broker
                .fail_upload_write
                .store(true, std::sync::atomic::Ordering::Release);
        }
        shared::failed(
            send(broker, &owner, chunk(id, 0, None, RECORD), !write_fails).await,
            if write_fails {
                agents::Failure::Internal.into()
            } else {
                Failure::Transport
            },
        );
        shared::failed(
            send(broker, &owner, chunk(id, 0, None, RECORD), false).await,
            agents::Failure::NotFound.into(),
        );
        shared::slots(broker, CAPACITY as usize).await;
        assert!(!f.root.join("project").join(directory).exists());
    }
    drop(lease);
    f.finish().await;
}

#[tokio::test]
async fn upload_and_export_share_capacity_until_the_lost_upload_physically_returns() {
    let f = AgentHttpFixture::with_nested_project().await;
    let broker = &f.server.shared.work_transfer;
    let (lease, owner) = shared::owner(&f);
    let (lost_lease, lost) = shared::owner(&f);
    let _ = shared::register(broker, &owner).await;
    let _ = shared::register(broker, &owner).await;
    let _ = begin(&f, &owner, json!([])).await;
    let (id, _) = begin(&f, &lost, json!([])).await;
    let (pause, entered, release) = shared::pause();
    *broker.pause_upload_part.lock().unwrap() = Some(pause);
    let pending = tokio::spawn({
        let broker = broker.clone();
        async move {
            broker
                .upload_part(
                    &lost,
                    chunk(id, 0, None, RECORD),
                    Instant::now() + READ_TIME,
                )
                .await
        }
    });
    time::timeout(WAIT, entered).await.unwrap().unwrap();
    drop(lost_lease);
    shared::failed(
        time::timeout(WAIT, pending).await.unwrap().unwrap(),
        agents::Failure::Unauthorized.into(),
    );
    shared::failed(
        broker
            .prepare_upload(
                &owner,
                f.server.shared.panes.source(),
                start(&f, json!([])),
                Instant::now() + START_TIME,
            )
            .await,
        agents::Failure::Busy.into(),
    );
    assert_eq!(broker.slots.available_permits(), 0);
    release.send(()).unwrap();
    shared::slots(broker, 1).await;
    let _ = begin(&f, &owner, json!([])).await;
    drop(lease);
    f.finish().await;
}

#[tokio::test]
async fn transport_deadlines_distinguish_requests_from_the_receipt_lifetime() {
    let f = AgentHttpFixture::with_nested_project().await;
    let broker = &f.server.shared.work_transfer;
    let (lease, owner) = shared::owner(&f);
    time::pause();
    let (pause, entered, release) = shared::pause();
    *broker.pause_upload_start.lock().unwrap() = Some(pause);
    let pending = tokio::spawn({
        let broker = broker.clone();
        let owner = owner.clone();
        let source = f.server.shared.panes.source();
        let start = start(&f, json!([]));
        async move {
            broker
                .prepare_upload(&owner, source, start, Instant::now() + START_TIME)
                .await
        }
    });
    entered.await.unwrap();
    time::advance(START_TIME + Duration::from_secs(1)).await;
    shared::failed(pending.await.unwrap(), Failure::TimedOut);
    assert_eq!(broker.slots.available_permits(), CAPACITY as usize - 1);
    release.send(()).unwrap();
    shared::slots(broker, CAPACITY as usize).await;

    for finish in [false, true] {
        for expiration_first in [false, true] {
            let (id, directory) = begin(&f, &owner, json!([])).await;
            if finish {
                send(broker, &owner, chunk(id, 0, None, RECORD), false)
                    .await
                    .unwrap();
            }
            let deadline = if finish { FINISH_TIME } else { READ_TIME };
            if expiration_first {
                time::advance(LIFETIME - Duration::from_secs(2)).await;
            }
            let (pause, entered, release) = shared::pause();
            if finish {
                *broker.pause_upload_finish.lock().unwrap() = Some(pause);
            } else {
                *broker.pause_upload_part.lock().unwrap() = Some(pause);
            }
            let pending = tokio::spawn({
                let broker = broker.clone();
                let owner = owner.clone();
                let source = f.server.shared.panes.source();
                async move {
                    if finish {
                        broker
                            .finish_upload(&owner, source, id, Instant::now() + deadline)
                            .await
                            .map(|_| ())
                    } else {
                        broker
                            .upload_part(
                                &owner,
                                chunk(id, 0, None, RECORD),
                                Instant::now() + deadline,
                            )
                            .await
                            .map(|_| ())
                    }
                }
            });
            entered.await.unwrap();
            time::advance(if expiration_first {
                Duration::from_secs(3)
            } else {
                deadline + Duration::from_secs(1)
            })
            .await;
            let expected = if expiration_first {
                agents::Failure::NotFound.into()
            } else {
                Failure::TimedOut
            };
            shared::failed(pending.await.unwrap(), expected);
            assert_eq!(broker.slots.available_permits(), CAPACITY as usize - 1);
            release.send(()).unwrap();
            shared::slots(broker, CAPACITY as usize).await;
            assert!(!f.root.join("project").join(directory).exists());
        }
    }
    time::resume();
    drop(lease);
    f.finish().await;
}

#[tokio::test]
async fn a_deadline_after_acceptance_leaves_one_durable_result_to_observe() {
    let f = AgentHttpFixture::with_nested_project().await;
    let broker = &f.server.shared.work_transfer;
    let (lease, owner) = shared::owner(&f);
    let (id, directory) = begin(&f, &owner, json!([])).await;
    send(broker, &owner, chunk(id, 0, None, RECORD), false)
        .await
        .unwrap();
    time::pause();
    let (pause, entered, release) = shared::pause();
    *broker.pause_upload_after_claim.lock().unwrap() = Some(pause);
    let pending = tokio::spawn({
        let broker = broker.clone();
        let source = f.server.shared.panes.source();
        let owner = owner.clone();
        async move {
            broker
                .finish_upload(&owner, source, id, Instant::now() + FINISH_TIME)
                .await
        }
    });
    entered.await.unwrap();
    time::advance(FINISH_TIME + Duration::from_secs(1)).await;
    shared::failed(pending.await.unwrap(), Failure::ResultUnknown);
    assert_eq!(broker.slots.available_permits(), CAPACITY as usize - 1);
    let target = f.root.join("project").join(directory);
    assert!(!target.exists());
    release.send(()).unwrap();
    shared::slots(broker, CAPACITY as usize).await;
    assert_eq!(fs::read(target.join("transcript.jsonl")).unwrap(), RECORD);
    assert!(target.join("SODASHITSU-HANDOFF.md").exists());
    assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 1);
    time::resume();
    drop(lease);
    f.finish().await;
}

#[tokio::test]
async fn a_full_physical_pool_preserves_the_same_upload_position_for_retry() {
    let f = AgentHttpFixture::with_nested_project().await;
    let broker = &f.server.shared.work_transfer;
    let source = f.server.shared.panes.source();
    let (lease, owner) = shared::owner(&f);
    let (id, directory) = begin(&f, &owner, json!([])).await;

    for finish in [false, true] {
        let mut blocked = Vec::new();
        for _ in 0..CAPACITY {
            let (pause, entered, release) = shared::pause();
            let operation = broker
                .pool
                .start(START_TIME, move |_| {
                    pause.block();
                    Ok(())
                })
                .unwrap();
            time::timeout(WAIT, entered).await.unwrap().unwrap();
            blocked.push((operation, release));
        }
        if finish {
            shared::failed(
                broker
                    .finish_upload(&owner, source.clone(), id, Instant::now() + FINISH_TIME)
                    .await,
                agents::Failure::Busy.into(),
            );
        } else {
            shared::failed(
                send(broker, &owner, chunk(id, 0, None, RECORD), false).await,
                agents::Failure::Busy.into(),
            );
        }
        assert_eq!(broker.slots.available_permits(), CAPACITY as usize - 1);
        for (operation, release) in blocked {
            release.send(()).unwrap();
            assert!(matches!(operation.wait().await, Outcome::Finished(Ok(()))));
        }
        if finish {
            assert_eq!(
                broker
                    .finish_upload(&owner, source.clone(), id, Instant::now() + FINISH_TIME)
                    .await
                    .unwrap()
                    .directory(),
                directory
            );
        } else {
            assert_eq!(
                send(broker, &owner, chunk(id, 0, None, RECORD), false)
                    .await
                    .unwrap(),
                RECORD.len() as u64
            );
        }
    }
    drop(lease);
    f.finish().await;
}

#[tokio::test]
async fn upload_lifetime_starts_after_the_registration_wait() {
    let f = AgentHttpFixture::with_nested_project().await;
    let broker = &f.server.shared.work_transfer;
    let source = f.server.shared.panes.source();
    let (lease, owner) = shared::owner(&f);
    let deadline = Instant::now() + START_TIME;
    let prepared = broker
        .prepare_upload(&owner, source.clone(), start(&f, json!([])), deadline)
        .await
        .unwrap();
    let id = prepared.id;
    let (pause, entered, release) = shared::pause();
    *broker.pause_upload_registration.lock().unwrap() = Some(pause);
    let registered = tokio::task::spawn_blocking({
        let broker = broker.clone();
        let owner = owner.clone();
        move || {
            let watch = broker
                .register_upload(&owner, &source, &prepared, deadline, || Ok(()))
                .unwrap();
            (prepared, watch)
        }
    });
    time::timeout(WAIT, entered).await.unwrap().unwrap();
    time::sleep(Duration::from_millis(25)).await;
    let before_registration = Instant::now();
    release.send(()).unwrap();
    let (prepared, watch) = registered.await.unwrap();
    assert!(watch.expires >= before_registration + LIFETIME);
    time::pause();
    let remaining = watch.expires.duration_since(Instant::now());
    broker.watch_upload(&owner, prepared, watch);
    time::advance(remaining - Duration::from_millis(1)).await;
    assert!(broker.uploads.lock().unwrap().contains_key(&id));
    time::advance(Duration::from_millis(2)).await;
    shared::slots(broker, CAPACITY as usize).await;
    assert!(!broker.uploads.lock().unwrap().contains_key(&id));
    time::resume();
    drop(lease);
    f.finish().await;
}
