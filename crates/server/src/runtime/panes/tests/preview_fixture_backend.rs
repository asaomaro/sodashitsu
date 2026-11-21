use crate::runtime::{Config, Server, panes::PreviewTestPoint};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::{sleep, timeout};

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
#[ignore = "started by the isolated OpenSSH preview smoke"]
async fn preview_openssh_fixture_backend() {
    let root = PathBuf::from(std::env::var_os("SODA_PREVIEW_FIXTURE").expect("smoke directory"));
    let mut server = Server::start(Config {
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

    if let Some((stage, point)) = [
        ("http", PreviewTestPoint::BeforeHttpData),
        ("app-socket", PreviewTestPoint::BeforeAppSocketData),
    ]
    .into_iter()
    .find(|(stage, _)| root.join(format!("{stage}-fixture")).exists())
    {
        reached(&root.join(format!("arm-{stage}"))).await;
        let gate = server.shared.panes.preview_fixture(point);
        fs::write(root.join(format!("armed-{stage}")), []).unwrap();
        timeout(Duration::from_secs(3), gate.ready.notified())
            .await
            .unwrap();
        let actor = gate.actor.get().expect("the actual B preview helper");
        assert!(actor.current());
        let committed = gate
            .stream_data
            .get()
            .expect("the stream's data publication");
        fs::write(
            root.join(format!("committed-{stage}.tmp")),
            serde_json::to_vec(committed).unwrap(),
        )
        .unwrap();
        fs::rename(
            root.join(format!("committed-{stage}.tmp")),
            root.join(format!("committed-{stage}")),
        )
        .unwrap();

        let (physical, release) = server.shared.ws_output_test.pause_for(committed.connection);
        gate.resume.notify_one();
        timeout(Duration::from_secs(3), physical)
            .await
            .unwrap()
            .unwrap();
        fs::write(root.join(format!("ready-{stage}-wire")), []).unwrap();
        timeout(Duration::from_secs(3), actor.ended())
            .await
            .unwrap();
        release.send(()).unwrap();
        fs::write(root.join(format!("ended-{stage}-wire")), []).unwrap();
    } else if root.join("pane-open-fixture").exists() {
        reached(&root.join("arm-pane-open")).await;
        let gate = server
            .shared
            .panes
            .preview_fixture(PreviewTestPoint::BeforePaneOpenPublication);
        fs::write(root.join("armed-pane-open"), []).unwrap();
        timeout(Duration::from_secs(8), gate.ready.notified())
            .await
            .unwrap();
        let caller = gate.admission.get().expect("the live pane CLI socket");
        assert!(caller.while_open(|| ()).is_some());
        fs::write(root.join("ready-pane-open"), []).unwrap();
        timeout(Duration::from_secs(3), caller.ended())
            .await
            .unwrap();
        fs::write(root.join("ended-pane-open"), []).unwrap();
        gate.resume.notify_one();

        reached(&root.join("arm-active-close")).await;
        let gate = server
            .shared
            .panes
            .preview_fixture(PreviewTestPoint::BeforeActivePublication);
        timeout(Duration::from_secs(3), gate.ready.notified())
            .await
            .unwrap();
        let actor = gate.actor.get().expect("the live B helper actor");
        assert!(actor.current());
        let (id, active) = gate.active_offers.get().unwrap();
        fs::write(
            root.join("ready-active-close.tmp"),
            json!({"id":id, "active":active}).to_string(),
        )
        .unwrap();
        fs::rename(
            root.join("ready-active-close.tmp"),
            root.join("ready-active-close"),
        )
        .unwrap();
        timeout(
            Duration::from_secs(3),
            reached(&root.join("release-active-close")),
        )
        .await
        .unwrap();
        assert!(actor.current());
        gate.resume.notify_one();

        reached(&root.join("arm-app-close")).await;
        let gate = server
            .shared
            .panes
            .preview_fixture(PreviewTestPoint::BeforeAppSocketData);
        fs::write(root.join("armed-app-close"), []).unwrap();
        timeout(Duration::from_secs(3), gate.ready.notified())
            .await
            .unwrap();
        let actor = gate.actor.get().expect("the live B helper for app data");
        assert!(actor.current());
        let data = gate.stream_data.get().unwrap();
        fs::write(
            root.join("ready-app-close.tmp"),
            json!({"id":data.rpc_id,"stream_id":data.stream_id}).to_string(),
        )
        .unwrap();
        fs::rename(
            root.join("ready-app-close.tmp"),
            root.join("ready-app-close"),
        )
        .unwrap();
        timeout(
            Duration::from_secs(3),
            reached(&root.join("release-app-close")),
        )
        .await
        .unwrap();
        gate.resume.notify_one();
    } else if root.join("readiness-fixture").exists() {
        reached(&root.join("arm-readiness")).await;
        let gate = server
            .shared
            .panes
            .preview_fixture(PreviewTestPoint::BeforeReadinessPublication);
        fs::write(root.join("armed-readiness"), []).unwrap();
        timeout(Duration::from_secs(3), gate.ready.notified())
            .await
            .unwrap();
        let actor = gate.actor.get().expect("the real B preview viewer");
        assert!(actor.current());
        let connection = *gate.readiness_connection.get().unwrap();
        let (physical, release) = server.shared.ws_output_test.pause_for(connection);
        gate.resume.notify_one();
        timeout(Duration::from_secs(3), physical)
            .await
            .unwrap()
            .unwrap();
        fs::write(root.join("ready-readiness-wire"), []).unwrap();
        timeout(Duration::from_secs(3), actor.ended())
            .await
            .unwrap();
        release.send(()).unwrap();
        fs::write(root.join("ended-readiness-wire"), []).unwrap();
    } else if root.join("helper-fixture").exists() {
        reached(&root.join("arm-helper")).await;
        let gate = server
            .shared
            .panes
            .preview_fixture(PreviewTestPoint::BeforePublication);
        fs::write(root.join("armed-helper"), []).unwrap();
        timeout(Duration::from_secs(3), gate.ready.notified())
            .await
            .unwrap();
        let actor = gate
            .actor
            .get()
            .expect("the real helper TerminalClient actor");
        assert!(actor.current());
        let assigned = gate.helper_lease.get().expect("the committed helper lease");
        fs::write(
            root.join("assigned-helper.tmp"),
            serde_json::to_vec(assigned).unwrap(),
        )
        .unwrap();
        fs::rename(
            root.join("assigned-helper.tmp"),
            root.join("assigned-helper"),
        )
        .unwrap();
        reached(&root.join("arm-wire")).await;
        let (physical, release) = server.shared.ws_output_test.pause();
        gate.resume.notify_one();
        timeout(Duration::from_secs(3), physical)
            .await
            .unwrap()
            .unwrap();
        fs::write(root.join("ready-wire"), []).unwrap();
        timeout(Duration::from_secs(3), actor.ended())
            .await
            .unwrap();
        fs::write(root.join("ended-wire"), []).unwrap();
        release.send(()).unwrap();
    } else {
        for (stage, point) in [
            ("before", PreviewTestPoint::BeforeCommit),
            ("after", PreviewTestPoint::BeforePublication),
        ] {
            reached(&root.join(format!("arm-{stage}"))).await;
            let gate = server.shared.panes.preview_fixture(point);
            fs::write(root.join(format!("armed-{stage}")), []).unwrap();
            timeout(Duration::from_secs(3), gate.ready.notified())
                .await
                .unwrap();
            let actor = gate.actor.get().expect("the actual TerminalClient actor");
            assert!(actor.current());
            fs::write(root.join(format!("ready-{stage}")), []).unwrap();
            timeout(Duration::from_secs(3), actor.ended())
                .await
                .unwrap();
            fs::write(root.join(format!("ended-{stage}")), []).unwrap();
            reached(&root.join(format!("release-{stage}"))).await;
            gate.resume.notify_one();
        }
    }

    for (fixture, stage, point) in [
        (
            "preparations-fixture",
            "preparation",
            PreviewTestPoint::BeforePreparationPublication,
        ),
        (
            "offers-fixture",
            "offer",
            PreviewTestPoint::BeforeOfferPublication,
        ),
    ] {
        if !root.join(fixture).exists() {
            continue;
        }
        reached(&root.join(format!("arm-{stage}"))).await;
        let gate = server.shared.panes.preview_fixture(point);
        fs::write(root.join(format!("armed-{stage}")), []).unwrap();
        timeout(Duration::from_secs(3), gate.ready.notified())
            .await
            .unwrap();
        let actor = gate.actor.get().expect("the actual B request owner");
        assert!(actor.current());
        let committed = gate.preparation.get().expect("the committed B preparation");
        fs::write(
            root.join(format!("committed-{stage}.tmp")),
            serde_json::to_vec(committed).unwrap(),
        )
        .unwrap();
        fs::rename(
            root.join(format!("committed-{stage}.tmp")),
            root.join(format!("committed-{stage}")),
        )
        .unwrap();
        reached(&root.join(format!("arm-{stage}-wire"))).await;
        let (physical, release) = server.shared.ws_output_test.pause_for(committed.connection);
        gate.resume.notify_one();
        timeout(Duration::from_secs(3), physical)
            .await
            .unwrap()
            .unwrap();
        fs::write(root.join(format!("ready-{stage}-wire")), []).unwrap();
        timeout(Duration::from_secs(3), actor.ended())
            .await
            .unwrap();
        fs::write(root.join(format!("ended-{stage}-wire")), []).unwrap();
        release.send(()).unwrap();
    }

    reached(&root.join("stop")).await;
    assert!(server.shutdown().await.unwrap().complete);
}
