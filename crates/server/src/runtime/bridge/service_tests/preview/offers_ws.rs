use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn preview_offers_ws_b_only_publishes_the_viewer_bootstrap_to_current_peer() {
    let fixture = Fixture::new().await;
    let f = &fixture.f;
    let shared = fixture.shared();
    let origin = "https://controller.test";
    let mut connection = fixture.connection().await;
    let requester_realm = connection.realm(Role::TerminalClient).await;
    let view_realm = connection.realm(Role::TerminalClient).await;
    let helper_realm = connection.realm(Role::TerminalClient).await;
    let (mut requester, requester_id) = connection.open_websocket(requester_realm.realm_id).await;
    let (mut viewer, viewer_connection) = connection
        .open_websocket_with_origin(view_realm.realm_id, Some(origin))
        .await;
    let (mut helper, _) = connection.open_websocket(helper_realm.realm_id).await;
    let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
    let mut registration = target.clone();
    registration["name"] = json!("unconnected app");
    registration["port"] = json!(if f.server.address().port() == 5173 {
        5174
    } else {
        5173
    });
    send(&mut requester, 1, "preview_register", &registration).await;
    let app = received(&mut requester, 1).await["result"]["app"].clone();
    let mut watch = target.clone();
    watch["view_id"] = json!(Uuid::new_v4());
    send(&mut viewer, 1, "preview_watch", &watch).await;
    let viewer_id = received(&mut viewer, 1).await["result"]["viewer_id"].clone();
    send(
        &mut helper,
        1,
        "preview_helper_attach",
        &json!({"viewer_id":viewer_id}),
    )
    .await;
    let helper_id = received(&mut helper, 1).await["result"]["helper_id"].clone();
    assert!(helper_id.is_string());
    let lease = json!({"viewer_id":viewer_id,"helper_id":helper_id});
    let mut prepare = target;
    prepare["id"] = app["id"].clone();
    prepare["expected_generation"] = app["generation"].clone();
    send(&mut requester, 2, "preview_prepare", &prepare).await;
    let request_id = received(&mut requester, 2).await["result"]["request_id"].clone();
    assert!(request_id.is_string());
    send(&mut helper, 2, "preview_helper_work", &lease).await;
    assert_eq!(
        received(&mut helper, 2).await["result"],
        json!({"job":{"request_id":request_id,"app":app}}),
    );
    let bootstrap_origin = "http://p0123456789abcdef0123456789abcdef.localhost:54000";
    let endpoint = json!({
        "request_id":request_id,
        "origin":bootstrap_origin,
        "url":format!("{bootstrap_origin}/.soda-preview/bootstrap#{}", "x".repeat(43)),
        "expires_at_ms":crate::runtime::agents::now().unwrap()+45_000
    });
    let mut offer = endpoint.clone();
    offer["viewer_id"] = viewer_id.clone();
    offer["helper_id"] = helper_id;
    send(&mut helper, 3, "preview_helper_ready", &offer).await;
    assert_eq!(
        received(&mut helper, 3).await["result"],
        json!({"ready":true})
    );

    let mut foreign = fixture.connection().await;
    let foreign_realm = foreign.realm(Role::TerminalClient).await;
    let (mut witness, _) = foreign
        .open_websocket_with_origin(foreign_realm.realm_id, Some(origin))
        .await;
    let view = json!({"viewer_id":viewer_id,"request_id":request_id});
    for (id, method, params) in [
        (1, "preview_offer_get", view.clone()),
        (2, "preview_offer_list", json!({"viewer_id":viewer_id})),
        (3, "preview_view_accept", view.clone()),
        (4, "preview_view_close", view.clone()),
    ] {
        send(&mut witness, id, method, &params).await;
        let rejected = received(&mut witness, id).await;
        assert_eq!(rejected["error"], json!({"code":"preview_not_found"}));
        assert!(rejected.get("result").is_none());
    }
    send(&mut viewer, 2, "preview_offer_get", &view).await;
    assert_eq!(received(&mut viewer, 2).await["result"], endpoint);

    let (physical, resume) = shared.ws_output_test.pause_for(viewer_connection);
    send(&mut viewer, 3, "preview_offer_get", &view).await;
    timeout(WAIT, physical).await.unwrap().unwrap();
    shared.clients.cancel_connection_for_test(requester_id);
    resume.send(()).unwrap();
    closed_without(&mut viewer, 3).await;

    let (mut replacement, _) = connection
        .open_websocket_with_origin(view_realm.realm_id, Some(origin))
        .await;
    send(&mut replacement, 1, "preview_offer_get", &view).await;
    assert_eq!(
        received(&mut replacement, 1).await["error"],
        json!({"code":"preview_not_found"}),
    );
    drop(replacement);
    drop(witness);
    drop(foreign);
    drop(viewer);
    drop(helper);
    drop(requester);
    drop(connection);
    fixture.finish().await;
}
