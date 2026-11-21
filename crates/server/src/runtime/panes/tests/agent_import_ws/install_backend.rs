use crate::runtime::{Config, Server, ServerHandle, work_transfer::WireStage};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::{sleep, timeout};

const WAIT: Duration = Duration::from_secs(5);

async fn reached(path: &Path) {
    timeout(Duration::from_secs(45), async {
        while !path.is_file() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("waiting for isolated OpenSSH controller");
}

async fn ready_server(root: &Path, state_dir: PathBuf) -> ServerHandle {
    let mut server = Server::start(Config {
        state_dir,
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    })
    .await
    .unwrap();
    let token = server.take_initial_token().unwrap();
    let ready = json!({"url": server.url(), "token": token.expose()});
    fs::write(root.join("ready.tmp"), ready.to_string()).unwrap();
    fs::rename(root.join("ready.tmp"), root.join("ready")).unwrap();
    server
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "started by the isolated OpenSSH smoke"]
async fn install_openssh_fixture_backend() {
    let root = PathBuf::from(std::env::var_os("SODA_INSTALL_FIXTURE").expect("smoke directory"));
    let server = ready_server(&root, root.join("B")).await;

    reached(&root.join("arm")).await;
    let case = fs::read_to_string(root.join("install-case")).unwrap();
    let broker = &server.shared.work_transfer;
    let (entered, release) = broker.pause_install_for_test(case == "disconnect-after");
    let observer = broker.observe_install_peer_for_test();
    fs::write(root.join("armed"), []).unwrap();
    timeout(WAIT, entered).await.unwrap().unwrap();
    let peer = timeout(WAIT, observer).await.unwrap().unwrap();
    assert!(peer.current());
    assert_eq!(broker.available_for_test(), 3);
    fs::write(root.join("validated"), []).unwrap();

    if case != "change-project" {
        timeout(Duration::from_secs(12), peer.ended())
            .await
            .unwrap();
        assert_eq!(broker.available_for_test(), 3);
        fs::write(root.join("physical-ended"), []).unwrap();
    }
    reached(&root.join("release")).await;
    release.send(()).unwrap();
    timeout(WAIT, async {
        while broker.available_for_test() != 4 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    fs::write(root.join("settled"), []).unwrap();
    reached(&root.join("stop")).await;
    assert!(server.shutdown().await.unwrap().complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "started by the isolated OpenSSH smoke"]
async fn handoff_openssh_fixture_backend() {
    let root = PathBuf::from(std::env::var_os("SODA_HANDOFF_FIXTURE").expect("smoke directory"));
    let server = ready_server(&root, root.join("B")).await;
    reached(&root.join("arm")).await;
    let case = fs::read_to_string(root.join("handoff-case")).unwrap();
    let broker = &server.shared.work_transfer;
    let (entered, release, observer) = match case.as_str() {
        "source-change" | "source-run" | "connection-change" => {
            let (entered, release) = broker.pause_import_part_for_test();
            (entered, release, None)
        }
        "install-reply" => {
            let (entered, release) = broker.pause_install_for_test(true);
            (
                entered,
                release,
                Some(broker.observe_install_peer_for_test()),
            )
        }
        "disconnect-before" | "archive-reply" | "project-change" | "project-instance-change" => {
            let (entered, release) = broker.pause_import_finish_for_test();
            (
                entered,
                release,
                Some(broker.observe_import_peer_for_test()),
            )
        }
        _ => panic!("invalid isolated handoff fixture"),
    };
    fs::write(root.join("armed"), []).unwrap();
    timeout(WAIT, entered).await.unwrap().unwrap();
    let peer = if let Some(observer) = observer {
        let peer = timeout(WAIT, observer).await.unwrap().unwrap();
        assert!(peer.current());
        Some(peer)
    } else {
        None
    };
    let release = if matches!(case.as_str(), "archive-reply" | "project-instance-change") {
        let (wired, later) = broker.pause_wire_for_test(WireStage::Acceptance);
        release.send(()).unwrap();
        timeout(WAIT, wired).await.unwrap().unwrap();
        later
    } else {
        release
    };
    fs::write(root.join("validated"), []).unwrap();
    if case == "disconnect-before" {
        let peer = peer.as_ref().unwrap();
        timeout(Duration::from_secs(12), peer.ended())
            .await
            .unwrap();
        fs::write(root.join("physical-ended"), []).unwrap();
    }
    reached(&root.join("release")).await;
    let lose_reply = matches!(case.as_str(), "archive-reply" | "install-reply");
    if lose_reply {
        broker.lose_reply_for_test();
    }
    release.send(()).unwrap();
    timeout(WAIT, async {
        while broker.available_for_test() != 4 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    if lose_reply {
        assert!(peer.unwrap().current());
    }
    fs::write(root.join("settled"), []).unwrap();
    reached(&root.join("stop")).await;
    assert!(server.shutdown().await.unwrap().complete);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "started by the isolated OpenSSH smoke"]
async fn handoff_source_openssh_fixture_backend() {
    let root =
        PathBuf::from(std::env::var_os("SODA_HANDOFF_SOURCE_FIXTURE").expect("smoke directory"));
    let state = root.parent().unwrap().join("A");
    let server = ready_server(&root, state).await;
    reached(&root.join("arm")).await;
    let (entered, release) = server
        .shared
        .work_transfer
        .pause_wire_for_test(WireStage::Acceptance);
    fs::write(root.join("armed"), []).unwrap();
    timeout(WAIT, entered).await.unwrap().unwrap();
    fs::write(root.join("validated"), []).unwrap();
    reached(&root.join("release")).await;
    release.send(()).unwrap();
    reached(&root.join("stop")).await;
    assert!(server.shutdown().await.unwrap().complete);
}
