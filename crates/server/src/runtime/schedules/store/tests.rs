use super::*;
use crate::runtime::lifecycle::{Clients, Status};
use sodashitsu_schedules::{Action, Draft, Id, ResultKind, RunState, StartMode, Trigger};
use std::{fs, path::PathBuf};
use uuid::Uuid;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!(
            "soda-schedule-store-{}",
            sodashitsu_domain::new_id().unwrap()
        )))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn id(number: u128) -> Id {
    Id::new(Uuid::from_u128((number << 64) | 0x4000_8000_0000_0000)).unwrap()
}

fn at(ms: u64) -> UtcMillis {
    UtcMillis::new(ms).unwrap()
}

fn job(document: &Document) -> Document {
    let draft = Draft::new(
        "check".to_owned(),
        true,
        Trigger::Once { at_ms: at(150) },
        Action::Command {
            workspace_id: id(20),
            command: "true".into(),
        },
        10,
    )
    .unwrap();
    document.insert(id(1), draft, at(100)).unwrap()
}

#[tokio::test]
async fn schedule_store_persists_then_publishes_and_recovers_the_same_run() {
    let fixture = Fixture::new();
    let clients = Clients::new();
    let (files, _) = StateFiles::open(fixture.0.clone(), clients).await.unwrap();
    let path = fixture.0.join("schedules.json");
    let mut store = Store::load(files.clone(), at(100)).await.unwrap();
    let mut changes = store.subscribe();
    assert!(!path.exists());

    let (claimed, run) = job(&changes.borrow())
        .start(id(1), id(2), StartMode::Scheduled, at(150))
        .unwrap()
        .unwrap()
        .into_parts();
    store.publish(claimed).await.unwrap();
    changes.changed().await.unwrap();
    assert_eq!(
        changes.borrow().revision(),
        Document::parse(&fs::read(&path).unwrap())
            .unwrap()
            .revision()
    );
    drop((store, changes, files));

    let (files, _) = StateFiles::open(fixture.0.clone(), Clients::new())
        .await
        .unwrap();
    let recovered = Store::load(files, at(200)).await.unwrap().subscribe();
    let recovered = recovered.borrow();
    let actual = recovered.runs().next().unwrap();
    assert_eq!(actual.id(), run.id());
    assert!(matches!(
        actual.state(),
        RunState::Finished {
            kind: ResultKind::Interrupted,
            ..
        }
    ));
    assert!(recovered.due(at(200)).is_empty());
    assert_eq!(recovered.to_json().unwrap(), fs::read(path).unwrap());
}

#[tokio::test]
async fn schedule_failed_replacement_keeps_the_last_published_revision() {
    let fixture = Fixture::new();
    let clients = Clients::new();
    let live = fixture.0.join("live");
    fs::create_dir(&fixture.0).unwrap();
    let (files, _) = StateFiles::open(live.clone(), clients.clone())
        .await
        .unwrap();
    let mut store = Store::load(files, at(100)).await.unwrap();
    store.publish(job(&Document::default())).await.unwrap();
    let observed = store.subscribe();
    let prior = observed.borrow().to_json().unwrap();
    let pending = observed.borrow().remove(id(1)).unwrap();

    let moved = fixture.0.join("moved");
    fs::rename(&live, &moved).unwrap();
    fs::create_dir(&live).unwrap();

    assert_eq!(store.publish(pending).await, Err(Error::InvalidState));
    assert_eq!(clients.status(), Status::Fault);
    assert!(!observed.has_changed().unwrap());
    assert_eq!(observed.borrow().to_json().unwrap(), prior);
    assert_eq!(fs::read(moved.join("schedules.json")).unwrap(), prior);
    assert!(!live.join("schedules.json").exists());
}

#[tokio::test]
async fn schedule_store_rejects_an_invalid_current_file_and_preserves_it() {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};

    let fixture = Fixture::new();
    let clients = Clients::new();
    let (files, _) = StateFiles::open(fixture.0.clone(), clients.clone())
        .await
        .unwrap();
    let path = fixture.0.join("schedules.json");
    let raw = b"{\"schema_version\":1,\"revision\":4,\"jobs\":[null],\"runs\":[]}";
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .unwrap()
        .write_all(raw)
        .unwrap();

    assert!(matches!(
        Store::load(files, at(100)).await,
        Err(Error::InvalidState)
    ));
    assert_eq!(clients.status(), Status::Fault);
    assert_eq!(fs::read(path).unwrap(), raw);
}
