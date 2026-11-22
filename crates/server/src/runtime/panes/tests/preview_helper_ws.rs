use super::{
    pane_question_ws::{Socket, another_cookie},
    *,
};
use crate::runtime::{
    lifecycle::{ClientLease, RunSendGate},
    panes::{ManagedPreviewViewer, PreviewHelperJob},
};
use sodashitsu_protocol::web_preview::helper::{ATTACH, RENEW};

#[path = "preview_managed_local.rs"]
mod managed;

fn watch(f: &AgentHttpFixture) -> Value {
    json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"view_id":Uuid::new_v4()})
}

fn rejected(reply: Value, code: &str) {
    assert_eq!(reply["error"], json!({"code":code}), "{reply}");
    assert!(reply.get("result").is_none());
}

async fn managed_attach(
    f: &AgentHttpFixture,
    viewer: Uuid,
    binding: ManagedPreviewViewer,
    lease: &ClientLease,
) -> crate::runtime::panes::preview::HelperResult {
    use sodashitsu_protocol::web_preview::helper::Request;
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

    let shared = &f.server.shared;
    shared
        .panes
        .preview_helper(PreviewHelperJob {
            request: Request::Attach { viewer_id: viewer },
            admission: Arc::new(RunSendGate::default()),
            connection: lease.grant(&shared.auth).unwrap(),
            attachment: None,
            deadline: Instant::now() + Duration::from_secs(2),
            managed_viewer: Some(binding),
        })
        .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_managed_local_resolves_only_its_live_viewer_before_attach() {
    use sodashitsu_protocol::web_preview::{Failure, helper::Attached};

    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let separate_cookie = another_cookie(&f).await;
    let separate_secret = shared.auth.cookies().parse(Some(&separate_cookie)).unwrap();
    let mut owner = Socket::open(&f, &f.cookie).await;
    let mut same_login = Socket::open(&f, &f.cookie).await;
    let separate_login = Socket::open(&f, &separate_cookie).await;
    let owner_grant = shared
        .clients
        .connection(&shared.auth, f.secret(), owner.id.parse().unwrap())
        .unwrap();
    let same_grant = shared
        .clients
        .connection(&shared.auth, f.secret(), same_login.id.parse().unwrap())
        .unwrap();
    let separate_grant = shared
        .clients
        .connection(
            &shared.auth,
            separate_secret.clone(),
            separate_login.id.parse().unwrap(),
        )
        .unwrap();
    let internal = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let other_internal = shared
        .clients
        .register(&shared.auth, separate_secret)
        .unwrap();
    let mut scope = watch(&f);
    let initial = owner.call("preview_watch", Some(scope.clone())).await;
    let viewer: Uuid = initial["result"]["viewer_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    scope["expected_viewer"] = json!(viewer);
    let independent = same_login.call("preview_watch", Some(watch(&f))).await;
    let independent: Uuid = independent["result"]["viewer_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();

    for denied in [same_grant.clone(), separate_grant] {
        assert!(matches!(
            shared.panes.managed_preview_viewer(viewer, denied).await,
            Err(agents::Failure::NotFound)
        ));
    }
    let binding = shared
        .panes
        .managed_preview_viewer(viewer, owner_grant.clone())
        .await
        .unwrap();
    assert!(matches!(
        managed_attach(&f, independent, binding.clone(), &internal).await,
        Ok(Err(Failure::NotFound))
    ));
    assert!(matches!(
        managed_attach(&f, viewer, binding.clone(), &other_internal).await,
        Ok(Err(Failure::NotFound))
    ));
    assert_eq!(
        owner.call("preview_watch", Some(scope.clone())).await["result"]["helper_connected"],
        false
    );

    let (ready, _) = managed_attach(&f, viewer, binding, &internal)
        .await
        .unwrap()
        .unwrap();
    let ready = Attached::parse(serde_json::to_value(ready).unwrap()).unwrap();
    assert_eq!(ready.lease.viewer_id, viewer);
    assert_eq!(ready.origin, f.server.url());
    assert_eq!(
        (
            ready.target.workspace_id,
            ready.target.pane_id,
            ready.target.run_id
        ),
        (f.workspace, f.pane, f.run)
    );
    let revoked = shared
        .panes
        .managed_preview_viewer(viewer, owner_grant.clone())
        .await
        .unwrap();
    assert_eq!(
        owner.call("preview_unwatch", Some(scope)).await["result"],
        json!({"removed":true})
    );
    assert!(matches!(
        managed_attach(&f, viewer, revoked, &internal).await,
        Ok(Err(Failure::NotFound))
    ));

    let closing = same_login.call("preview_watch", Some(watch(&f))).await;
    let closing: Uuid = closing["result"]["viewer_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let binding = shared
        .panes
        .managed_preview_viewer(closing, same_grant.clone())
        .await
        .unwrap();
    same_login.close().await;
    tokio::time::timeout(
        std::time::Duration::from_secs(2),
        same_grant.preview_ended(),
    )
    .await
    .unwrap();
    assert!(
        shared
            .panes
            .managed_preview_viewer(closing, same_grant)
            .await
            .is_err()
    );
    assert!(matches!(
        managed_attach(&f, closing, binding, &internal).await,
        Ok(Err(Failure::NotFound))
    ));
    drop(internal);
    drop(other_internal);
    separate_login.close().await;
    owner.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_helper_uses_the_current_browser_owner_and_its_checked_origin() {
    let f = AgentHttpFixture::new().await;
    let another = another_cookie(&f).await;
    let mut browser = Socket::open(&f, &f.cookie).await;
    let mut helper = Socket::open(&f, &another).await;
    let mut competing = Socket::open(&f, &another).await;
    let scope = watch(&f);
    let viewer =
        browser.call("preview_watch", Some(scope.clone())).await["result"]["viewer_id"].clone();
    assert!(viewer.is_string());
    rejected(
        helper
            .call(
                ATTACH,
                Some(json!({"viewer_id": viewer, "origin":"https://other.test"})),
            )
            .await,
        "invalid_request",
    );
    let request = json!({"viewer_id":viewer});
    let ready = helper.call(ATTACH, Some(request.clone())).await["result"].clone();
    assert_eq!(ready["viewer_id"], viewer);
    assert_eq!(ready["origin"], f.server.url());
    assert_eq!(
        ready["target"],
        json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run})
    );
    assert!(Uuid::parse_str(ready["helper_id"].as_str().unwrap()).is_ok());
    let renew = json!({"viewer_id":viewer,"helper_id":ready["helper_id"]});
    assert_eq!(
        helper.call(RENEW, Some(renew.clone())).await["result"],
        renew
    );
    assert_eq!(
        helper.call(ATTACH, Some(request.clone())).await["result"],
        ready
    );
    rejected(
        competing.call(ATTACH, Some(request.clone())).await,
        "preview_busy",
    );
    rejected(
        competing.call(RENEW, Some(renew.clone())).await,
        "preview_not_found",
    );
    assert_eq!(
        browser.call("preview_unwatch", Some(scope)).await["result"],
        json!({"removed":true})
    );
    rejected(helper.call(RENEW, Some(renew)).await, "preview_not_found");
    rejected(
        competing.call(ATTACH, Some(request)).await,
        "preview_not_found",
    );
    competing.close().await;
    helper.close().await;
    browser.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_helper_renews_before_a_browser_refresh_after_a_same_run_project_edit() {
    use sodashitsu_apps::{ConfigRequest, Id};
    use std::time::Duration;

    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let mut browser = Socket::open(&f, &f.cookie).await;
    let another = another_cookie(&f).await;
    let mut helper = Socket::open(&f, &another).await;
    let mut scope = watch(&f);
    let viewer =
        browser.call("preview_watch", Some(scope.clone())).await["result"]["viewer_id"].clone();
    assert!(viewer.is_string());
    scope["expected_viewer"] = viewer.clone();
    let request = json!({"viewer_id":viewer});
    let before = helper.call(ATTACH, Some(request.clone())).await["result"].clone();
    assert!(before["helper_id"].is_string());

    let secret = f.secret();
    let caller = shared.apps.caller(secret.clone()).unwrap();
    let grant = shared
        .clients
        .connection(&shared.auth, secret, browser.id.parse().unwrap())
        .unwrap();
    let id = Id::new().unwrap();
    let revision = shared.panes.source().current_with_revision().unwrap().1;
    let change = ConfigRequest::from_value(json!({
        "operation_id":id, "expected_revision":revision,
        "change":{"kind":"set_project","workspace_id":f.workspace,"project_dir":f.root},
    }))
    .unwrap();
    shared
        .apps
        .change(caller.clone(), grant.clone(), change)
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let operation = shared.apps.config_operation(&caller, &grant, id).unwrap();
            if operation["status"] == "succeeded" {
                break;
            }
            assert_ne!(operation["status"], "failed", "{operation}");
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let renewal = json!({"viewer_id":viewer,"helper_id":before["helper_id"]});
    let unchanged = helper.call(RENEW, Some(renewal.clone())).await;
    assert_eq!(unchanged["result"], renewal, "{unchanged}");
    let watch = browser.call("preview_watch", Some(scope)).await;
    assert_eq!(watch["result"]["viewer_id"], viewer, "{watch}");
    let after = helper.call(ATTACH, Some(request)).await;
    assert_eq!(after["result"], before, "{after}");
    helper.close().await;
    browser.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_helper_does_not_publish_when_the_viewer_loses_authority() {
    use super::transfer_ws::logout;
    use crate::runtime::panes::PreviewTestPoint;
    use std::time::Duration;
    use tokio::time::timeout;
    const WAIT: Duration = Duration::from_secs(3);

    enum Exit {
        Unwatch,
        Protocol,
        Logout,
    }
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let mut survivor = Socket::open(&f, &f.cookie).await;
    let mut survivor_helper = Socket::open(&f, &f.cookie).await;
    let mut survivor_scope = watch(&f);
    let same = survivor
        .call("preview_watch", Some(survivor_scope.clone()))
        .await["result"]["viewer_id"]
        .clone();
    survivor_scope["expected_viewer"] = same.clone();
    let other = survivor_helper
        .call(ATTACH, Some(json!({"viewer_id":same})))
        .await["result"]["helper_id"]
        .clone();
    assert!(other.is_string());

    for exit in [Exit::Unwatch, Exit::Protocol, Exit::Logout] {
        let another = another_cookie(&f).await;
        let mut viewer = Socket::open(&f, &another).await;
        let mut helper = Socket::open(&f, &f.cookie).await;
        let mut scope = watch(&f);
        let viewer_id =
            viewer.call("preview_watch", Some(scope.clone())).await["result"]["viewer_id"].clone();
        assert!(viewer_id.is_string());
        scope["expected_viewer"] = viewer_id.clone();
        let attach = json!({"viewer_id":viewer_id});
        let encoded = shared
            .panes
            .preview_fixture(PreviewTestPoint::BeforePublication);
        let pending = helper.send_call(ATTACH, Some(attach.clone())).await;
        timeout(WAIT, encoded.ready.notified()).await.unwrap();
        let seen = viewer.call("preview_watch", Some(scope.clone())).await;
        assert_eq!(
            seen["result"],
            json!({"viewer_id":viewer_id,"helper_connected":true})
        );
        match exit {
            Exit::Unwatch => {
                assert_eq!(
                    viewer.call("preview_unwatch", Some(scope)).await["result"],
                    json!({"removed":true})
                );
                encoded.resume.notify_one();
                helper.closed_without_reply(pending).await;
                viewer.close().await;
            }
            Exit::Protocol => {
                let closing = shared.questions.gate_screen_close();
                viewer.send_invalid_json().await;
                timeout(WAIT, closing.entered.notified()).await.unwrap();
                assert!(shared.clients.is_live_connection(&viewer.id));
                encoded.resume.notify_one();
                helper.closed_without_reply(pending).await;
                closing.resume.notify_one();
                drop(viewer);
            }
            Exit::Logout => {
                let (saving, release) = shared.files.pause_next_auth_save();
                tokio::join!(logout(&f, &another), async {
                    timeout(WAIT, saving).await.unwrap().unwrap();
                    encoded.resume.notify_one();
                    helper.closed_without_reply(pending).await;
                    release.send(()).unwrap();
                });
                drop(viewer);
            }
        }
        rejected(
            survivor_helper.call(ATTACH, Some(attach)).await,
            "preview_not_found",
        );
        assert_eq!(
            survivor
                .call("preview_watch", Some(survivor_scope.clone()))
                .await["result"],
            json!({"viewer_id":same,"helper_connected":true})
        );
        let renew = json!({"viewer_id":same,"helper_id":other});
        assert_eq!(
            survivor_helper.call(RENEW, Some(renew.clone())).await["result"],
            renew
        );
    }
    survivor_helper.close().await;
    survivor.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_helper_close_releases_its_viewer_before_the_close_frame_is_sent() {
    use crate::runtime::panes::PreviewTestPoint;
    use std::time::Duration;
    use tokio::time::timeout;
    const WAIT: Duration = Duration::from_secs(3);

    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let mut scope = watch(&f);
    let viewer_id =
        viewer.call("preview_watch", Some(scope.clone())).await["result"]["viewer_id"].clone();
    assert!(viewer_id.is_string());
    scope["expected_viewer"] = viewer_id.clone();
    let attach = json!({"viewer_id":viewer_id});
    let status = |connected| json!({"viewer_id":viewer_id,"helper_connected":connected});
    let another = another_cookie(&f).await;
    let mut pending_helper = Socket::open(&f, &another).await;
    let before_commit = shared.panes.preview_fixture(PreviewTestPoint::BeforeCommit);
    let pending = pending_helper.send_call(ATTACH, Some(attach.clone())).await;
    timeout(WAIT, before_commit.ready.notified()).await.unwrap();
    let closing = shared.questions.gate_screen_close();
    pending_helper.send_close().await;
    timeout(WAIT, closing.entered.notified()).await.unwrap();
    assert!(before_commit.admission.get().unwrap().lock_open().is_none());
    before_commit.resume.notify_one();
    assert_eq!(
        viewer.call("preview_watch", Some(scope.clone())).await["result"],
        status(false)
    );
    closing.resume.notify_one();
    pending_helper.closed_without_reply(pending).await;

    let mut attached = Socket::open(&f, &another).await;
    let prior = attached.call(ATTACH, Some(attach.clone())).await["result"]["helper_id"].clone();
    assert!(prior.is_string());
    assert_eq!(
        viewer.call("preview_watch", Some(scope.clone())).await["result"],
        status(true)
    );
    let closing = shared.questions.gate_screen_close();
    attached.send_close().await;
    timeout(WAIT, closing.entered.notified()).await.unwrap();
    assert_eq!(
        viewer.call("preview_watch", Some(scope.clone())).await["result"],
        status(false)
    );
    let mut successor = Socket::open(&f, &another).await;
    let current = successor.call(ATTACH, Some(attach)).await["result"]["helper_id"].clone();
    assert!(current.is_string() && current != prior);
    assert_eq!(
        viewer.call("preview_watch", Some(scope)).await["result"],
        status(true)
    );
    closing.resume.notify_one();
    drop(attached);
    successor.close().await;
    viewer.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_helper_rejects_the_previous_lease_after_its_actual_pane_run_restarts() {
    let f = AgentHttpFixture::new().await;
    let shared = &f.server.shared;
    let mut viewer = Socket::open(&f, &f.cookie).await;
    let other_cookie = another_cookie(&f).await;
    let mut helper = Socket::open(&f, &other_cookie).await;
    let scope = watch(&f);
    let old_viewer =
        viewer.call("preview_watch", Some(scope.clone())).await["result"]["viewer_id"].clone();
    let old_viewer_id: Uuid = old_viewer.as_str().unwrap().parse().unwrap();
    let old_helper = helper
        .call(ATTACH, Some(json!({"viewer_id":old_viewer})))
        .await["result"]["helper_id"]
        .clone();
    assert!(old_viewer.is_string() && old_helper.is_string());
    let old = json!({"viewer_id":old_viewer,"helper_id":old_helper});
    assert_eq!(helper.call(RENEW, Some(old.clone())).await["result"], old);

    let secret = f.secret();
    let other = shared
        .panes
        .call(
            secret.clone(),
            Operation::Create {
                cwd: f.root.to_str().unwrap().to_owned(),
                shell: "/bin/cat".to_owned(),
            },
        )
        .await
        .unwrap();
    let pane = other["pane_id"].as_str().unwrap().parse().unwrap();
    let status = shared
        .panes
        .call(secret.clone(), Operation::Status(pane))
        .await
        .unwrap();
    let there = json!({"workspace_id":other["workspace_id"],"pane_id":pane,"run_id":status["run_id"],"view_id":Uuid::new_v4()});
    let mut witness = Socket::open(&f, &f.cookie).await;
    let mut witness_helper = Socket::open(&f, &other_cookie).await;
    let there_viewer =
        witness.call("preview_watch", Some(there)).await["result"]["viewer_id"].clone();
    let there_helper = witness_helper
        .call(ATTACH, Some(json!({"viewer_id":there_viewer})))
        .await["result"]["helper_id"]
        .clone();
    let independent = json!({"viewer_id":there_viewer,"helper_id":there_helper});
    assert!(there_viewer.is_string() && there_helper.is_string());

    let grant = shared
        .clients
        .connection(&shared.auth, secret.clone(), viewer.id.parse().unwrap())
        .unwrap();
    let managed = shared
        .panes
        .managed_preview_viewer(old_viewer_id, grant.clone())
        .await
        .unwrap();
    let internal = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    shared
        .panes
        .call(
            secret.clone(),
            Operation::Stop(f.pane, f.run, grant.clone()),
        )
        .await
        .unwrap();
    rejected(
        helper.call(RENEW, Some(old.clone())).await,
        "preview_not_found",
    );
    shared
        .panes
        .call(secret.clone(), Operation::Start(f.pane))
        .await
        .unwrap();
    let status = shared
        .panes
        .call(secret, Operation::Status(f.pane))
        .await
        .unwrap();
    let run = status["run_id"].clone();
    assert!(run.is_string());
    assert_ne!(run, f.run.to_string());
    assert!(matches!(
        shared
            .panes
            .managed_preview_viewer(old_viewer_id, grant)
            .await,
        Err(agents::Failure::NotFound)
    ));
    assert!(matches!(
        managed_attach(&f, old_viewer_id, managed, &internal).await,
        Ok(Err(sodashitsu_protocol::web_preview::Failure::NotFound))
    ));
    drop(internal);
    rejected(helper.call(RENEW, Some(old)).await, "preview_not_found");
    let mut current = scope;
    current["run_id"] = run;
    let new_viewer =
        viewer.call("preview_watch", Some(current)).await["result"]["viewer_id"].clone();
    let new_helper = helper
        .call(ATTACH, Some(json!({"viewer_id":new_viewer})))
        .await["result"]["helper_id"]
        .clone();
    assert!(new_viewer.is_string() && new_viewer != old_viewer);
    assert!(new_helper.is_string() && new_helper != old_helper);
    assert_eq!(
        witness_helper.call(RENEW, Some(independent.clone())).await["result"],
        independent
    );
    witness_helper.close().await;
    witness.close().await;
    helper.close().await;
    viewer.close().await;
    f.finish().await;
}

#[derive(Clone, Copy)]
enum ProofRevocation {
    View,
    PreviewLease,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn preview_controller_revoked_view_fences_the_real_proof_write() {
    assert_proof_revocation(ProofRevocation::View).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn preview_controller_preview_lease_closure_fences_the_real_proof_write() {
    assert_proof_revocation(ProofRevocation::PreviewLease).await;
}

async fn assert_proof_revocation(revocation: ProofRevocation) {
    use sodashitsu_preview_helper::probe::{Binding, LIFETIME, Probe, Route};
    use std::{
        net::Ipv4Addr,
        sync::{Arc, Mutex, mpsc},
        time::Duration,
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
        sync::oneshot,
        time::{Instant, timeout},
    };

    let fixture = AgentHttpFixture::new().await;
    let shared = &fixture.server.shared;
    let mut owner = Socket::open(&fixture, &fixture.cookie).await;
    let grant = shared
        .clients
        .connection(&shared.auth, fixture.secret(), owner.id.parse().unwrap())
        .unwrap();
    let mut view = watch(&fixture);
    let watch = owner.call("preview_watch", Some(view.clone())).await;
    let viewer: Uuid = serde_json::from_value(watch["result"]["viewer_id"].clone()).unwrap();
    view["expected_viewer"] = json!(viewer);
    let source = shared
        .panes
        .managed_preview_viewer(viewer, grant.clone())
        .await
        .unwrap();
    let binding =
        Binding::new(grant.id(), Route::Local, viewer, source.origin().to_owned()).unwrap();

    let (seen, reached) = oneshot::channel();
    let (release, hold) = mpsc::channel();
    let pause = Mutex::new(Some((seen, hold)));
    let current = source.clone();
    let fence = Arc::new(move |write: &mut dyn FnMut()| {
        if let Some((seen, hold)) = pause.lock().unwrap().take() {
            tokio::task::block_in_place(|| {
                let _ = seen.send(());
                hold.recv_timeout(Duration::from_secs(2)).unwrap();
            });
        }
        let _ = current.publish(|| {
            write();
            Ok(())
        });
    });
    let mut probe = Probe::listen_with_fence(binding, Instant::now() + LIFETIME, fence)
        .await
        .unwrap();
    let handle = probe.handle();
    let (_, authority) = handle.locator().origin().split_once("://").unwrap();
    let endpoint = (
        Ipv4Addr::LOCALHOST,
        authority
            .rsplit_once(':')
            .unwrap()
            .1
            .parse::<u16>()
            .unwrap(),
    );
    let mut browser = TcpStream::connect(endpoint).await.unwrap();
    browser
        .write_all(format!("GET /probe HTTP/1.1\r\nHost: {authority}\r\n\r\n").as_bytes())
        .await
        .unwrap();
    timeout(Duration::from_secs(2), reached)
        .await
        .unwrap()
        .unwrap();
    match revocation {
        ProofRevocation::View => assert_eq!(
            owner.call("preview_unwatch", Some(view)).await["result"],
            json!({"removed":true})
        ),
        ProofRevocation::PreviewLease => {
            grant.close_preview_lease();
            assert!(grant.check().is_ok(), "the ordinary WS remained authorized");
        }
    }
    timeout(Duration::from_secs(2), source.ended())
        .await
        .unwrap();
    release.send(()).unwrap();
    let mut bytes = Vec::new();
    timeout(Duration::from_secs(2), browser.read_to_end(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    assert!(bytes.is_empty(), "the revoked display sent old proof bytes");
    handle.request_stop();
    probe.wait().await;
    assert_eq!(
        TcpStream::connect(endpoint).await.unwrap_err().kind(),
        std::io::ErrorKind::ConnectionRefused
    );
    owner.close().await;
    fixture.finish().await;
}
