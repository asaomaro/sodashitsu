use super::*;
use sodashitsu_protocol::web_preview::{
    helper::ATTACH,
    preparations::{PREPARE, WORK},
};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_preparations_ws_b_fences_work_after_another_realm_ws_closes() {
    let fixture = Fixture::new().await;
    let f = &fixture.f;
    let shared = fixture.shared();
    let origin = "https://controller.test";
    let mut connection = fixture.connection().await;
    let request_realm = connection.realm(Role::TerminalClient).await;
    let view_realm = connection.realm(Role::TerminalClient).await;
    let helper_realm = connection.realm(Role::TerminalClient).await;
    let (mut requester, requester_id) = connection.open_websocket(request_realm.realm_id).await;
    let (mut viewer, _) = connection
        .open_websocket_with_origin(view_realm.realm_id, Some(origin))
        .await;
    let (mut helper, _) = connection.open_websocket(helper_realm.realm_id).await;
    let pane = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let mut register = pane.clone();
    register["name"] = json!("registration only");
    register["port"] = json!(if f.server.address().port() == 5173 {
        5174
    } else {
        5173
    });
    send(&mut requester, 1, "preview_register", &register).await;
    let app = received(&mut requester, 1).await["result"]["app"].clone();
    assert!(app["id"].is_string());
    let mut watch = pane.clone();
    watch["view_id"] = json!(Uuid::new_v4());
    send(&mut viewer, 1, "preview_watch", &watch).await;
    let viewer_id = received(&mut viewer, 1).await["result"]["viewer_id"].clone();
    assert!(viewer_id.is_string());
    let attach = json!({"viewer_id":viewer_id});
    send(&mut helper, 1, ATTACH, &attach).await;
    let helper_id = received(&mut helper, 1).await["result"]["helper_id"].clone();
    assert!(helper_id.is_string());
    let lease = json!({"viewer_id":viewer_id,"helper_id":helper_id});
    let mut request = pane;
    request["id"] = app["id"].clone();
    request["expected_generation"] = app["generation"].clone();
    request["viewer_id"] = viewer_id.clone();

    let mut foreign = fixture.connection().await;
    let foreign_realm = foreign.realm(Role::TerminalClient).await;
    let (mut outsider, _) = foreign
        .open_websocket_with_origin(foreign_realm.realm_id, Some(origin))
        .await;
    send(&mut outsider, 10, "preview_watch", &watch).await;
    let foreign_viewer = received(&mut outsider, 10).await["result"]["viewer_id"].clone();
    assert!(foreign_viewer.is_string() && foreign_viewer != viewer_id);
    let mut explicit_foreign = request.clone();
    explicit_foreign["viewer_id"] = foreign_viewer.clone();
    send(&mut requester, 10, PREPARE, &explicit_foreign).await;
    assert_eq!(
        received(&mut requester, 10).await["error"],
        json!({"code":"preview_not_found"}),
    );

    for (id, method, params) in [(1, PREPARE, &request), (2, WORK, &lease)] {
        send(&mut outsider, id, method, params).await;
        assert_eq!(
            received(&mut outsider, id).await["error"],
            json!({"code":"preview_not_found"}),
        );
    }

    let (mut foreign_helper, _) = foreign.open_websocket(foreign_realm.realm_id).await;
    send(
        &mut foreign_helper,
        1,
        ATTACH,
        &json!({"viewer_id":foreign_viewer}),
    )
    .await;
    assert!(received(&mut foreign_helper, 1).await["result"]["helper_id"].is_string());
    send(&mut requester, 11, PREPARE, &explicit_foreign).await;
    assert_eq!(
        received(&mut requester, 11).await["error"],
        json!({"code":"preview_not_found"}),
    );
    let mut implicit = request.clone();
    implicit.as_object_mut().unwrap().remove("viewer_id");
    send(&mut requester, 2, PREPARE, &implicit).await;
    let first = received(&mut requester, 2).await["result"]["request_id"].clone();
    assert!(first.is_string());
    send(&mut helper, 2, WORK, &lease).await;
    assert_eq!(
        received(&mut helper, 2).await["result"],
        json!({"job":{"request_id":first,"app":app}}),
    );
    send(&mut helper, 3, WORK, &lease).await;
    assert_eq!(
        received(&mut helper, 3).await["result"],
        json!({"job":null})
    );

    send(&mut requester, 3, PREPARE, &request).await;
    let old = received(&mut requester, 3).await["result"]["request_id"].clone();
    assert!(old.is_string() && old != first);
    let (physical, resume) = shared.ws_output_test.pause();
    send(&mut helper, 4, WORK, &lease).await;
    timeout(WAIT, physical).await.unwrap().unwrap();
    shared.clients.cancel_connection_for_test(requester_id);
    resume.send(()).unwrap();
    closed_without(&mut helper, 4).await;

    let (mut replacement, _) = connection.open_websocket(helper_realm.realm_id).await;
    send(&mut replacement, 1, ATTACH, &attach).await;
    let fresh = received(&mut replacement, 1).await["result"]["helper_id"].clone();
    assert!(fresh.is_string() && fresh != helper_id);
    send(
        &mut replacement,
        2,
        WORK,
        &json!({"viewer_id":viewer_id,"helper_id":fresh}),
    )
    .await;
    assert_eq!(
        received(&mut replacement, 2).await["result"],
        json!({"job":null})
    );
    let (mut next_requester, _) = connection.open_websocket(request_realm.realm_id).await;
    send(&mut next_requester, 1, PREPARE, &request).await;
    let current = received(&mut next_requester, 1).await["result"]["request_id"].clone();
    assert!(current.is_string() && current != old && current != first);
    send(
        &mut replacement,
        3,
        WORK,
        &json!({"viewer_id":viewer_id,"helper_id":fresh}),
    )
    .await;
    assert_eq!(
        received(&mut replacement, 3).await["result"],
        json!({"job":{"request_id":current,"app":app}}),
    );

    drop(next_requester);
    drop(replacement);
    drop(foreign_helper);
    drop(outsider);
    drop(viewer);
    drop(helper);
    drop(requester);
    drop(foreign);
    drop(connection);
    fixture.finish().await;
}
