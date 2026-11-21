use super::{
    pane_question_ws::{Socket, another_cookie},
    *,
};
use sodashitsu_protocol::web_preview::helper::{ATTACH, RENEW};

fn watch(f: &AgentHttpFixture) -> Value {
    json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"view_id":Uuid::new_v4()})
}

fn rejected(reply: Value, code: &str) {
    assert_eq!(reply["error"], json!({"code":code}), "{reply}");
    assert!(reply.get("result").is_none());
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
