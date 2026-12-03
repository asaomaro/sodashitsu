use super::*;
use std::{fs, path::Path};

#[tokio::test]
async fn a_request_deadline_reaps_the_owned_python_group() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fake_worker(dir, "in-flight");
    let mut worker = start_worker(dir).await;
    let (parent, inference) = worker_pids(dir);
    assert_eq!(worker.pid(), parent);
    assert!(is_alive(parent) && is_alive(inference));
    let deadline = Instant::now() + Duration::from_millis(500);
    assert_eq!(
        worker.synthesize_until(8, "test deadline", deadline).await,
        Err(Error::Timeout)
    );
    assert!(dir.join("requested").exists());
    assert!(!Path::new(&format!("/proc/{parent}")).exists());
    assert!(!is_alive(inference));
    assert_eq!(
        worker.synthesize(8, "next request").await,
        Err(Error::Closed)
    );
}

#[tokio::test]
async fn speakers_deadline_reaps_the_owned_python_group() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fake_worker(dir, "in-flight");
    let mut worker = start_worker(dir).await;
    let (parent, inference) = worker_pids(dir);
    assert!(is_alive(parent) && is_alive(inference));
    assert_eq!(worker.speakers().await, Err(Error::Timeout));
    assert!(dir.join("requested").exists());
    assert!(!Path::new(&format!("/proc/{parent}")).exists());
    assert!(!is_alive(inference));
    assert_eq!(worker.speakers().await, Err(Error::Closed));
}

async fn start_worker(dir: &Path) -> Worker {
    Worker::start(&Profile {
        python: "/usr/bin/python3".into(),
        python_path: None,
        assets_dir: dir.into(),
        runtime_dir: dir.into(),
        data_dir: dir.into(),
        version: "0.17.1".into(),
    })
    .await
    .unwrap()
}

fn fake_worker(dir: &Path, mode: &str) {
    fs::write(dir.join("mode"), mode).unwrap();
    fs::write(
        dir.join("resident.py"),
        include_bytes!("../../../tests/fixtures/voice_worker.py"),
    )
    .unwrap();
}

fn worker_pids(dir: &Path) -> (u32, u32) {
    let pids = fs::read_to_string(dir.join("pids")).unwrap();
    let mut pids = pids.split_ascii_whitespace();
    (
        pids.next().unwrap().parse().unwrap(),
        pids.next().unwrap().parse().unwrap(),
    )
}

#[tokio::test]
async fn dropping_a_request_closes_the_lease_with_worker_still_retained() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fake_worker(dir, "lease-only");
    let mut worker = start_worker(dir).await;
    let (parent, inference) = worker_pids(dir);
    let mut request = Box::pin(worker.synthesize(8, "cancel the active request"));
    tokio::select! {
        result = &mut request => panic!("request ended before cancellation: {result:?}"),
        () = async {
            timeout(Duration::from_secs(3), async {
                while !dir.join("requested").exists() {
                    sleep(Duration::from_millis(5)).await;
                }
            }).await.unwrap();
        } => {},
    }
    drop(request);
    timeout(Duration::from_secs(3), async {
        while Path::new(&format!("/proc/{parent}")).exists() {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert!(dir.join("lease-closed").exists());
    assert!(!is_alive(inference));
    assert_eq!(
        worker.synthesize(8, "next request").await,
        Err(Error::Closed)
    );
    worker.abort().await.unwrap();
}

#[tokio::test]
async fn dropping_speakers_closes_the_lease_and_reaps_the_group() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fake_worker(dir, "lease-only");
    let mut worker = start_worker(dir).await;
    let (parent, inference) = worker_pids(dir);
    let mut request = Box::pin(worker.speakers());
    tokio::select! {
        result = &mut request => panic!("request ended before cancellation: {result:?}"),
        () = async {
            timeout(Duration::from_secs(3), async {
                while !dir.join("requested").exists() {
                    sleep(Duration::from_millis(5)).await;
                }
            }).await.unwrap();
        } => {},
    }
    drop(request);
    timeout(Duration::from_secs(3), async {
        while Path::new(&format!("/proc/{parent}")).exists() {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert!(dir.join("lease-closed").exists());
    assert!(!is_alive(inference));
    assert_eq!(worker.speakers().await, Err(Error::Closed));
    worker.abort().await.unwrap();
}

fn is_alive(pid: u32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|text| {
            text.rsplit_once(')')
                .and_then(|(_, state)| state.trim_start().chars().next())
        })
        .is_some_and(|state| !matches!(state, 'Z' | 'X' | 'x'))
}
