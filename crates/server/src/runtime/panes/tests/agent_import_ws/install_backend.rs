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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "started by the isolated OpenSSH smoke"]
async fn install_openssh_fixture_backend() {
    let root = PathBuf::from(std::env::var_os("SODA_INSTALL_FIXTURE").expect("smoke directory"));
    let mut server = crate::runtime::Server::start(crate::runtime::Config {
        state_dir: root.join("B"),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    })
    .await
    .unwrap();
    let token = server.take_initial_token().unwrap();
    let ready = json!({"url": server.url(), "token": token.expose()});
    fs::write(root.join("ready.tmp"), ready.to_string()).unwrap();
    fs::rename(root.join("ready.tmp"), root.join("ready")).unwrap();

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
