use super::*;
use crate::runtime::{http::AgentHttpFixture, lifecycle::ClientLease};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    agent_report::Engine,
    agent_transfer::{Memory, MemoryName},
};
use std::{io::Write, os::unix::fs::MetadataExt};
use tokio::sync::oneshot;

pub(super) struct Pause {
    entered: oneshot::Sender<()>,
    release: oneshot::Receiver<()>,
}
impl Pause {
    pub(super) fn block(self) {
        let _ = self.entered.send(());
        let _ = self.release.blocking_recv();
    }
}

pub(super) fn pause() -> (Pause, oneshot::Receiver<()>, oneshot::Sender<()>) {
    let (entered, arrived) = oneshot::channel();
    let (send, release) = oneshot::channel();
    (Pause { entered, release }, arrived, send)
}

const FIXTURE_ID: &str = "11111111-1111-4111-8111-111111111111";
const RECORD: &[u8] = b"fixed transcript";
const MEMORY: &[u8] = b"selected note";
const TEST_WAIT: Duration = Duration::from_secs(4);

pub(super) fn owner(fixture: &AgentHttpFixture) -> (ClientLease, Owner) {
    let shared = &fixture.server.shared;
    let lease = shared
        .clients
        .register(&shared.auth, fixture.secret())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    (lease, Owner::new(grant, None))
}

fn capture(_: &Context, file: &mut File) -> sodashitsu_persist::Result<Option<Manifest>> {
    assert_eq!(file.metadata().unwrap().nlink(), 0);
    file.write_all(RECORD).unwrap();
    file.write_all(MEMORY).unwrap();
    let id = Uuid::parse_str(FIXTURE_ID).unwrap();
    Ok(Some(Manifest {
        engine: Engine::Claude,
        session_id: id,
        source_pane_id: id,
        bytes: RECORD.len() as u64,
        sha256: [0; 32],
        memories: vec![Memory {
            name: MemoryName::parse("MEMORY.md".to_owned()).unwrap(),
            bytes: MEMORY.len() as u64,
        }],
        warnings: Default::default(),
    }))
}

pub(super) async fn register(broker: &Arc<Broker>, owner: &Owner) -> Uuid {
    let deadline = Instant::now() + START_TIME;
    let prepared = broker.create(owner, None, deadline, capture).await.unwrap();
    let reply: Value = serde_json::from_str(&prepared.encode(1).unwrap()).unwrap();
    let id = prepared.id;
    assert_eq!(reply["result"]["id"], id.to_string());
    let expiry = owner
        .publish(|| broker.register(owner.id(), &prepared, deadline, || Ok(())))
        .unwrap();
    broker.watch(owner, expiry);
    id
}

fn read(id: Uuid, offset: u64, name: Option<&str>) -> Read {
    let value = if let Some(name) = name {
        json!({"id":id,"offset":offset,"memory":name})
    } else {
        json!({"id":id,"offset":offset})
    };
    Read::parse(value).unwrap()
}

pub(super) fn failed<T>(result: Result<T>, expected: Failure) {
    assert_eq!(result.err(), Some(expected));
}

pub(super) async fn slots(broker: &Broker, expected: usize) {
    time::timeout(TEST_WAIT, async {
        while broker.slots.available_permits() != expected {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn transfer_file_is_anonymous_and_visible_to_its_only_connection() {
    let f = AgentHttpFixture::new().await;
    let broker = &f.server.shared.work_transfer;
    let (lease, source) = owner(&f);
    let (other_lease, other) = owner(&f);
    let id = register(broker, &source).await;
    let deadline = Instant::now() + READ_TIME;
    let request = read(id, 0, None);
    failed(
        broker.read(&other, &request, deadline).await,
        agents::Failure::NotFound.into(),
    );
    let part = broker.read(&source, &request, deadline).await.unwrap();
    assert_eq!(part.bytes, RECORD);
    assert!(part.encode(1, &request).unwrap().contains("\"done\":true"));
    source
        .publish(|| broker.publish_part(source.id(), &part, deadline, || Ok(())))
        .unwrap();
    let memory = read(id, 0, Some("MEMORY.md"));
    assert_eq!(
        broker.read(&source, &memory, deadline).await.unwrap().bytes,
        MEMORY
    );
    let wrong_name = read(id, 0, Some("memory.md"));
    failed(
        broker.read(&source, &wrong_name, deadline).await,
        agents::Failure::NotFound.into(),
    );

    let new = broker
        .create(&source, None, deadline, capture)
        .await
        .unwrap();
    failed(
        other.publish(|| broker.register(other.id(), &new, deadline, || Ok(()))),
        agents::Failure::NotFound.into(),
    );
    failed(
        other.publish(|| broker.publish_part(other.id(), &part, deadline, || Ok(()))),
        agents::Failure::NotFound.into(),
    );
    failed(
        source.publish(|| {
            broker.register(source.id(), &new, deadline, || {
                Err(agents::Failure::Internal.into())
            })
        }),
        agents::Failure::Internal.into(),
    );
    assert!(!broker.transfers.lock().unwrap().contains_key(&new.id));
    assert!(broker.transfers.lock().unwrap().contains_key(&id));
    drop(new);
    broker.owner_left(source.id());
    failed(
        source.publish(|| broker.publish_part(source.id(), &part, deadline, || Ok(()))),
        agents::Failure::NotFound.into(),
    );
    assert_eq!(broker.slots.available_permits(), CAPACITY as usize - 1);
    drop(part);
    assert_eq!(broker.slots.available_permits(), CAPACITY as usize);
    drop(lease);
    drop(other_lease);
    f.finish().await;
}

#[tokio::test]
async fn transfer_capacity_retains_disconnected_real_capture_until_physical_settlement() {
    let f = AgentHttpFixture::new().await;
    let broker = &f.server.shared.work_transfer;
    let (active_lease, active) = owner(&f);
    let (gone_lease, gone) = owner(&f);
    let mut ids = Vec::new();
    for _ in 0..CAPACITY - 1 {
        ids.push(register(broker, &active).await);
    }
    let (hold, entered, release) = pause();
    let pending = tokio::spawn({
        let broker = broker.clone();
        async move {
            broker
                .create(
                    &gone,
                    None,
                    Instant::now() + START_TIME,
                    move |ctx, file| {
                        file.write_all(b"real work begun").unwrap();
                        hold.block();
                        capture(ctx, file)
                    },
                )
                .await
        }
    });
    time::timeout(TEST_WAIT, entered).await.unwrap().unwrap();
    drop(gone_lease);
    failed(
        broker
            .create(&active, None, Instant::now() + START_TIME, capture)
            .await,
        agents::Failure::Busy.into(),
    );
    let request = read(ids[0], 0, None);
    assert_eq!(
        broker
            .read(&active, &request, Instant::now() + READ_TIME)
            .await
            .unwrap()
            .bytes,
        RECORD
    );
    failed(
        time::timeout(TEST_WAIT, pending).await.unwrap().unwrap(),
        agents::Failure::Unauthorized.into(),
    );
    assert_eq!(broker.slots.available_permits(), 0);
    release.send(()).unwrap();
    slots(broker, 1).await;
    let next = register(broker, &active).await;
    assert_ne!(next, ids[0]);
    drop(active_lease);
    f.finish().await;
}

#[tokio::test]
async fn transfer_deadlines_keep_real_read_ownership_and_prioritize_session_expiry() {
    for expiry_first in [false, true] {
        let f = AgentHttpFixture::new().await;
        let broker = &f.server.shared.work_transfer;
        let (lease, active) = owner(&f);
        let id = register(broker, &active).await;
        time::pause();
        if expiry_first {
            time::advance(LIFETIME - Duration::from_secs(2)).await;
        }
        let (hold, entered, release) = pause();
        *broker.pause_read.lock().unwrap() = Some(hold);
        let pending = tokio::spawn({
            let broker = broker.clone();
            let active = active.clone();
            async move {
                broker
                    .read(&active, &read(id, 0, None), Instant::now() + READ_TIME)
                    .await
            }
        });
        entered.await.unwrap();
        time::advance(Duration::from_secs(5)).await;
        let code = if expiry_first {
            agents::Failure::NotFound.into()
        } else {
            Failure::TimedOut
        };
        failed(
            time::timeout(TEST_WAIT, pending).await.unwrap().unwrap(),
            code,
        );
        assert_eq!(broker.pool.in_flight(), 1);
        assert_eq!(broker.slots.available_permits(), CAPACITY as usize - 1);
        release.send(()).unwrap();
        if expiry_first {
            slots(broker, CAPACITY as usize).await;
        }
        time::resume();
        drop(lease);
        f.finish().await;
    }
}

#[tokio::test]
async fn transfer_start_deadline_discards_unregistered_snapshot_after_physical_capture() {
    let f = AgentHttpFixture::new().await;
    let broker = &f.server.shared.work_transfer;
    let (lease, active) = owner(&f);
    time::pause();
    let (hold, entered, release) = pause();
    let pending = tokio::spawn({
        let broker = broker.clone();
        let active = active.clone();
        async move {
            broker
                .create(
                    &active,
                    None,
                    Instant::now() + START_TIME,
                    move |ctx, file| {
                        hold.block();
                        capture(ctx, file)
                    },
                )
                .await
        }
    });
    entered.await.unwrap();
    time::advance(Duration::from_secs(11)).await;
    assert_eq!(broker.slots.available_permits(), CAPACITY as usize - 1);
    assert!(broker.transfers.lock().unwrap().is_empty());
    failed(
        time::timeout(TEST_WAIT, pending).await.unwrap().unwrap(),
        Failure::TimedOut,
    );
    assert_eq!(broker.slots.available_permits(), CAPACITY as usize - 1);
    release.send(()).unwrap();
    slots(broker, CAPACITY as usize).await;
    assert!(broker.transfers.lock().unwrap().is_empty());
    time::resume();
    assert!(!register(broker, &active).await.is_nil());
    drop(lease);
    f.finish().await;
}

#[tokio::test]
async fn transfer_timer_and_real_connection_drop_remove_idle_spool() {
    let f = AgentHttpFixture::new().await;
    let broker = &f.server.shared.work_transfer;
    let (lease, active) = owner(&f);
    let id = register(broker, &active).await;
    time::pause();
    time::advance(LIFETIME + Duration::from_secs(1)).await;
    tokio::task::yield_now().await;
    assert!(!broker.transfers.lock().unwrap().contains_key(&id));
    assert_eq!(broker.slots.available_permits(), CAPACITY as usize);
    failed(
        broker
            .read(&active, &read(id, 0, None), Instant::now() + READ_TIME)
            .await,
        agents::Failure::NotFound.into(),
    );
    time::resume();
    let another = register(broker, &active).await;
    drop(lease);
    time::timeout(TEST_WAIT, async {
        while broker.transfers.lock().unwrap().contains_key(&another) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(broker.slots.available_permits(), CAPACITY as usize);
    f.finish().await;
}
