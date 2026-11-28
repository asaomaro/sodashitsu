use super::*;
use crate::runtime::lifecycle::Clients;
use sodashitsu_persist::TargetEffect;
use sodashitsu_persist::operation::{OperationPool, Outcome};
use std::{
    fs::{self, FileTimes, OpenOptions},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, symlink},
    sync::Arc,
};
use tempfile::TempDir;
use tokio::sync::mpsc;
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(12);

struct Fixture {
    _temp: TempDir,
    state: Arc<StateFiles>,
    root: PathBuf,
}

impl Fixture {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let state_path = temp.path().join("state");
        let (state, _) = StateFiles::open(state_path.clone(), Clients::new())
            .await
            .unwrap();
        let root = state_path.join(DIRECTORY);
        private_dir(&root);
        Self {
            _temp: temp,
            state,
            root,
        }
    }

    async fn write(&self, data: Vec<Part>, length: u64, deny_rename: bool) -> Result<String> {
        let state = self.state.clone();
        let (send, receive) = mpsc::channel(2);
        let pool = OperationPool::new();
        let operation = pool
            .start(WAIT, move |context| {
                let name = FileName::from_record("文書.txt").unwrap();
                save(
                    context,
                    &state,
                    name,
                    length,
                    receive,
                    |effect| effect(),
                    |effect| {
                        if deny_rename {
                            return Err(error(Kind::ConditionChanged, Stage::Commit));
                        }
                        effect()
                    },
                )
            })
            .unwrap();
        for part in data {
            if send.send(part).await.is_err() {
                break;
            }
        }
        drop(send);
        match operation.wait().await {
            Outcome::Finished(result) => result,
            Outcome::CommitInProgress(remaining) => remaining.wait().await,
            other => panic!("unexpected file worker outcome {other:?}"),
        }
    }

    async fn recover(&self) {
        let state = self.state.clone();
        let pool = OperationPool::new();
        let operation = pool
            .start(WAIT, move |context| startup(context, &state))
            .unwrap();
        match operation.wait().await {
            Outcome::Finished(result) => result.unwrap(),
            other => panic!("unexpected retention outcome {other:?}"),
        }
    }
}

fn private_dir(path: &Path) {
    fs::DirBuilder::new().mode(0o700).create(path).unwrap();
}

fn file(path: &Path, bytes: &[u8], length: u64, mtime: SystemTime) {
    let mut opened = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap();
    opened.write_all(bytes).unwrap();
    opened.set_len(length).unwrap();
    opened
        .set_times(FileTimes::new().set_modified(mtime))
        .unwrap();
}

fn completed(root: &Path, id: u128, length: u64, mtime: SystemTime) -> PathBuf {
    let directory = root.join(DropDirectory::new(Uuid::from_u128(id)).unwrap().name());
    private_dir(&directory);
    file(&directory.join(RECORD), b"data.txt", 8, mtime);
    file(&directory.join("data.txt"), b"", length, mtime);
    directory
}

fn staged(root: &Path, id: usize) -> PathBuf {
    let directory = root.join(format!(".soda-tmp-{id:032x}"));
    private_dir(&directory);
    directory
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn streamed_file_is_complete_private_and_guarded_at_the_actual_rename() {
    let f = Fixture::new().await;
    let bytes = Bytes::from(vec![0xa3; CHUNK_BYTES]);
    let got = f
        .write(
            vec![
                Part::Bytes(bytes.clone()),
                Part::Bytes(Bytes::from_static(b"tail")),
                Part::Complete,
            ],
            CHUNK_BYTES as u64 + 4,
            false,
        )
        .await
        .unwrap();
    assert!(got.ends_with("/文書.txt"));
    let path = Path::new(&got);
    let data = fs::read(path).unwrap();
    assert_eq!(&data[..CHUNK_BYTES], bytes.as_ref());
    assert_eq!(&data[CHUNK_BYTES..], b"tail");
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(path.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert_eq!(
        fs::read(path.parent().unwrap().join(RECORD)).unwrap(),
        "文書.txt".as_bytes()
    );

    assert!(f.write(vec![Part::Complete], 0, true).await.is_err());
    assert!(
        f.write(
            vec![Part::Bytes(Bytes::from_static(b"x")), Part::Complete],
            2,
            false
        )
        .await
        .is_err()
    );
    assert!(
        f.write(vec![Part::Bytes(Bytes::from_static(b"x"))], 1, false)
            .await
            .is_err()
    );
    assert_eq!(fs::read_dir(&f.root).unwrap().count(), 1);
    let empty = f.write(vec![Part::Complete], 0, false).await.unwrap();
    assert_ne!(empty, got);
    assert_eq!(fs::metadata(empty).unwrap().len(), 0);
}

#[tokio::test]
async fn warm_recovery_only_removes_exact_owned_staging_shapes_and_expired_files() {
    let f = Fixture::new().await;
    let now = SystemTime::now();
    let old = now - Duration::from_secs(RETENTION_SECONDS as u64 + 10);
    let expired = completed(&f.root, 1, 0, old);
    let current = completed(&f.root, 2, 1, now);
    let empty = staged(&f.root, 3);
    let partial = staged(&f.root, 4);
    file(&partial.join(RECORD), b"dam", 3, now);
    let recovering = staged(&f.root, 5);
    file(&recovering.join(RECORD), b"partial.dat", 11, now);
    file(&recovering.join("partial.dat"), b"x", 1, now);
    let lookalike = staged(&f.root, 6);
    symlink(current.join("data.txt"), lookalike.join(RECORD)).unwrap();
    let foreign = staged(&f.root, 7);
    file(&foreign.join(RECORD), b"owned", 5, now);
    file(&foreign.join("unrelated"), b"stay", 4, now);

    f.recover().await;
    for removed in [empty, partial, recovering, expired] {
        assert!(!removed.exists());
    }
    assert!(current.join("data.txt").is_file());
    assert!(
        fs::symlink_metadata(lookalike.join(RECORD))
            .unwrap()
            .is_symlink()
    );
    assert_eq!(fs::read(foreign.join("unrelated")).unwrap(), b"stay");
}

#[tokio::test]
async fn retention_preserves_old_valid_files_until_success_and_caps_both_resources() {
    let f = Fixture::new().await;
    let old = SystemTime::now() - Duration::from_secs(10);
    let oldest = completed(&f.root, 1, MAX_BYTES, old);
    for index in 2..=8 {
        completed(&f.root, index, MAX_BYTES, old);
    }
    for index in 9..=200 {
        completed(&f.root, index, 0, old);
    }

    assert!(f.write(vec![Part::Complete], 0, true).await.is_err());
    assert_eq!(fs::read_dir(&f.root).unwrap().count(), 200);
    assert!(oldest.exists());
    let saved = f
        .write(
            vec![Part::Bytes(Bytes::from_static(b"1")), Part::Complete],
            1,
            false,
        )
        .await
        .unwrap();
    assert_eq!(fs::read_dir(&f.root).unwrap().count(), 200);
    assert!(!oldest.exists());
    assert_eq!(fs::read(saved).unwrap(), b"1");
}

#[tokio::test]
async fn cancelled_storage_wait_with_an_open_producer_releases_private_state() {
    let f = Fixture::new().await;
    let (_send, receive) = mpsc::channel(2);
    let state = f.state.clone();
    let pool = OperationPool::new();
    let operation = pool
        .start(Duration::from_millis(80), move |context| {
            save(
                context,
                &state,
                FileName::from_record("a.bin").unwrap(),
                4,
                receive,
                |step| step(),
                |step| step(),
            )
        })
        .unwrap();
    let control = operation.cancellation();
    let _ = operation.wait().await;
    assert_eq!(control.settled().await.effect, TargetEffect::None);
    assert_eq!(fs::read_dir(&f.root).unwrap().count(), 0);
}
