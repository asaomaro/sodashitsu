use super::*;
use sodashitsu_apps::limits;
fn request(f: &Fixture, path: &str) -> reqwest::RequestBuilder {
    f.client()
        .post(format!("{}{path}", f.server.url()))
        .header("cookie", format!("soda_rust_session={}", f.secret.expose()))
}
fn ui(f: &Fixture, path: &str) -> reqwest::RequestBuilder {
    request(f, path).header(
        "soda-connection-id",
        f.lease.as_ref().unwrap().id().to_string(),
    )
}
async fn response(request: reqwest::RequestBuilder) -> (reqwest::StatusCode, Value) {
    let response = request.send().await.unwrap();
    let status = response.status();
    (status, response.json().await.unwrap())
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn maximum_native_call_and_config_bodies_accept_exact_budgets_and_reject_overflow_without_another_delivery()
 {
    let f = Fixture::new().await;
    let call = f.request("echo", json!({"v":"x".repeat(limits::PARAMS_BYTES-8)}));
    let id = call.call_id();
    let mut bytes = serde_json::to_vec(&call).unwrap();
    assert!(bytes.len() < limits::API_CALL_BYTES);
    bytes.resize(limits::API_CALL_BYTES, b' ');
    let (accepted, _) = response(
        request(&f, "/api/v1/plugin-operations/call")
            .header("content-type", "application/json")
            .body(bytes.clone()),
    )
    .await;
    let result = if accepted == 202 {
        Some(f.wait(id).await)
    } else {
        None
    };
    bytes.push(b' ');
    let (outer, _) = response(
        request(&f, "/api/v1/plugin-operations/call")
            .header("content-type", "application/json")
            .body(bytes),
    )
    .await;
    let mut bad = serde_json::to_value(call).unwrap();
    bad["call_id"] = json!(Id::new().unwrap());
    bad["params"] = json!({"v":"x".repeat(limits::PARAMS_BYTES-7)});
    let (params, _) = response(request(&f, "/api/v1/plugin-operations/call").json(&bad)).await;
    let config_id = Id::new().unwrap();
    let value = json!({"operation_id":config_id,"expected_revision":f.server.shared.panes.source().current_with_revision().unwrap().1,"change":{"kind":"set_project","workspace_id":f.workspace,"project_dir":null}});
    let mut bytes = serde_json::to_vec(&value).unwrap();
    bytes.resize(limits::CONFIG_BYTES, b' ');
    let (config, _) = response(
        ui(&f, "/api/v1/apps/change")
            .header("content-type", "application/json")
            .body(bytes.clone()),
    )
    .await;
    let saved = if config == 202 {
        Some(f.wait(config_id).await)
    } else {
        None
    };
    bytes.push(b' ');
    let (config_over, _) = response(
        ui(&f, "/api/v1/apps/change")
            .header("content-type", "application/json")
            .body(bytes),
    )
    .await;
    let calls = std::fs::read(f.path.join("calls.json"))
        .ok()
        .map(|b| serde_json::from_slice::<Value>(&b).unwrap());
    f.finish().await;
    assert_eq!(accepted, 202);
    assert_eq!(outer, 413);
    assert_eq!(params, 413);
    assert_eq!(config, 202);
    assert_eq!(config_over, 413);
    let result = result.unwrap();
    assert_eq!(result["status"], "succeeded");
    let data: Value = serde_json::from_str(result["result_json"].as_str().unwrap()).unwrap();
    assert_eq!(
        data["echo"]["v"].as_str().unwrap().len(),
        limits::PARAMS_BYTES - 8
    );
    assert_eq!(saved.unwrap()["status"], "succeeded");
    assert_eq!(calls.unwrap().as_array().unwrap().len(), 1);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn strict_native_http_rejects_duplicate_alias_owner_injection_invalid_shape_depth_and_nodes_without_dispatch()
 {
    let f = Fixture::new().await;
    let before = f.server.shared.panes.current().unwrap();
    let base = serde_json::to_value(f.request("echo", json!({}))).unwrap();
    let raw = serde_json::to_string(&base).unwrap();
    let duplicate = raw.replace("\"params\":{}", "\"params\":{},\"params\":{}");
    assert_ne!(duplicate, raw);
    let mut cases = vec![(duplicate, 400)];
    for edit in ["alias", "owner", "params", "nil", "uppercase"] {
        let mut v = base.clone();
        match edit {
            "alias" => {
                v["callId"] = v["call_id"].clone();
            }
            "owner" => v["target"]["run_id"] = json!(Id::new().unwrap()),
            "params" => v["params"] = json!([]),
            "nil" => v["call_id"] = json!(uuid::Uuid::nil()),
            _ => v["target"]["id"] = json!("ABCD"),
        };
        cases.push((v.to_string(), 400));
    }
    let mut deep = json!({});
    for _ in 0..12 {
        deep = json!({"v":deep});
    }
    let mut v = base.clone();
    v["params"] = deep;
    cases.push((v.to_string(), 413));
    let mut v = base.clone();
    v["params"] = json!({"v":vec![0;limits::PARAMS_NODES]});
    cases.push((v.to_string(), 413));
    let mut v = base.clone();
    v["target"]["id"] = json!(Id::new().unwrap());
    cases.push((v.to_string(), 404));
    let mut v = base;
    v["operation"] = json!("unpublished");
    cases.push((v.to_string(), 404));
    let mut observed = Vec::new();
    for (body, expected) in cases {
        let (status, _) = response(
            request(&f, "/api/v1/plugin-operations/call")
                .header("content-type", "application/json")
                .body(body),
        )
        .await;
        observed.push((status, expected));
    }
    let unchanged = Arc::ptr_eq(&before, &f.server.shared.panes.current().unwrap());
    let dispatched = f.path.join("calls.json").exists();
    f.finish().await;
    for (status, expected) in observed {
        assert_eq!(status.as_u16(), expected);
    }
    assert!(unchanged);
    assert!(!dispatched);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_connection_and_session_results_are_separate_from_shared_app_binding_and_cannot_cross_domains()
 {
    let mut f = Fixture::new().await;
    let request_a = f.request("echo", json!({"private":"a"}));
    let id = request_a.call_id();
    let (accepted, _) = f
        .post("call", serde_json::to_value(&request_a).unwrap())
        .await;
    let result = f.wait(id).await;
    let Reply::Login {
        session_id: Some(other),
    } = auth_command(
        &f.server.shared.auth,
        Command::Login {
            token: f.token.clone(),
        },
    )
    .await
    .unwrap()
    else {
        panic!("second login")
    };
    let other_lease = f
        .server
        .shared
        .clients
        .register(&f.server.shared.auth, other.clone())
        .unwrap();
    let cookie = format!("soda_rust_session={}", other.expose());
    let (cross_grant, _) = response(
        f.client()
            .post(format!("{}/api/v1/apps/catalog", f.server.url()))
            .header("cookie", &cookie)
            .header(
                "soda-connection-id",
                f.lease.as_ref().unwrap().id().to_string(),
            )
            .json(&json!({"workspace_id":f.workspace})),
    )
    .await;
    let (shared_catalog, _) = response(
        f.client()
            .post(format!("{}/api/v1/apps/catalog", f.server.url()))
            .header("cookie", &cookie)
            .header("soda-connection-id", other_lease.id().to_string())
            .json(&json!({"workspace_id":f.workspace})),
    )
    .await;
    let (foreign_read, _) = response(
        f.client()
            .post(format!(
                "{}/api/v1/plugin-operations/operation",
                f.server.url()
            ))
            .header("cookie", &cookie)
            .json(&json!({"operation_id":id})),
    )
    .await;
    let (foreign_resubmit, _) = response(
        f.client()
            .post(format!("{}/api/v1/plugin-operations/call", f.server.url()))
            .header("cookie", &cookie)
            .json(&request_a),
    )
    .await;
    let mut changed = serde_json::to_value(&request_a).unwrap();
    changed["params"] = json!({"private":"different"});
    let (conflict, _) =
        response(request(&f, "/api/v1/plugin-operations/call").json(&changed)).await;
    let config_id = Id::new().unwrap();
    let (config_accepted,_)=response(ui(&f,"/api/v1/apps/change").json(&json!({"operation_id":config_id,"expected_revision":f.server.shared.panes.source().current_with_revision().unwrap().1,"change":{"kind":"set_project","workspace_id":f.workspace,"project_dir":null}}))).await;
    let config_result = f.wait(config_id).await;
    let (config_read, config_known) =
        response(ui(&f, "/api/v1/apps/operation").json(&json!({"operation_id":config_id}))).await;
    let (foreign_config, _) = response(
        f.client()
            .post(format!("{}/api/v1/apps/operation", f.server.url()))
            .header("cookie", &cookie)
            .header("soda-connection-id", other_lease.id().to_string())
            .json(&json!({"operation_id":config_id})),
    )
    .await;
    let (config_in_calls, _) = f.post("operation", json!({"operation_id":config_id})).await;
    let (wrong_domain, _) =
        response(ui(&f, "/api/v1/apps/operation").json(&json!({"operation_id":id}))).await;
    let old = f.lease.take().unwrap().id().to_string();
    let (stale, _) = response(
        request(&f, "/api/v1/apps/catalog")
            .header("soda-connection-id", old)
            .json(&json!({"workspace_id":f.workspace})),
    )
    .await;
    let (no_screen_list, _) = f
        .post(
            "list",
            json!({"extension_key":f.key.as_str(),"target":f.selector()}),
        )
        .await;
    let (known, read) = f.post("operation", json!({"operation_id":id})).await;
    let calls: Value =
        serde_json::from_slice(&std::fs::read(f.path.join("calls.json")).unwrap()).unwrap();
    drop(other_lease);
    f.finish().await;
    assert_eq!(accepted, 202);
    assert_eq!(result["status"], "succeeded");
    assert_eq!(cross_grant, 401);
    assert_eq!(shared_catalog, 200);
    assert_eq!(foreign_read, 404);
    assert_eq!(foreign_resubmit, 409);
    assert_eq!(conflict, 409);
    assert_eq!(wrong_domain, 404);
    assert_eq!(config_accepted, 202);
    assert_eq!(config_read, 200);
    assert_eq!(config_known, config_result);
    assert_eq!(foreign_config, 404);
    assert_eq!(config_in_calls, 404);
    assert_eq!(stale, 401);
    assert_eq!(no_screen_list, 200);
    assert_eq!(known, 200);
    assert_eq!(read, result);
    assert_eq!(calls.as_array().unwrap().len(), 1);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn host_origin_query_content_type_and_method_guards_leave_no_app_mutation() {
    let f = Fixture::new().await;
    let before = f.server.shared.panes.current().unwrap();
    let value = serde_json::to_value(f.request("echo", json!({}))).unwrap();
    let mut observed = Vec::new();
    for (builder, expected) in [
        (
            request(&f, "/api/v1/plugin-operations/call")
                .header("origin", "https://foreign.invalid")
                .json(&value),
            403,
        ),
        (
            request(&f, "/api/v1/plugin-operations/call")
                .header("host", "foreign.invalid")
                .json(&value),
            403,
        ),
        (
            request(&f, "/api/v1/plugin-operations/call?x=1").json(&value),
            403,
        ),
        (
            request(&f, "/api/v1/plugin-operations/call")
                .header("content-type", "text/plain")
                .body(value.to_string()),
            400,
        ),
        (
            request(&f, "/api/v1/plugin-operations/call")
                .header("content-type", "application/json")
                .header("content-type", "application/json")
                .body(value.to_string()),
            400,
        ),
    ] {
        let (status, _) = response(builder).await;
        observed.push((status, expected));
    }
    let get = f
        .client()
        .get(format!("{}/api/v1/apps/catalog", f.server.url()))
        .send()
        .await
        .unwrap();
    let method = get.status();
    let allow = get
        .headers()
        .get("allow")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let unchanged = Arc::ptr_eq(&before, &f.server.shared.panes.current().unwrap());
    let dispatched = f.path.join("calls.json").exists();
    f.finish().await;
    for (status, expected) in observed {
        assert_eq!(status.as_u16(), expected);
    }
    assert_eq!(method, 405);
    assert_eq!(allow.as_deref(), Some("POST"));
    assert!(unchanged);
    assert!(!dispatched);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_http_checks_session_and_connection_before_waiting_for_an_unfinished_large_body() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let f = Fixture::new().await;
    let authority = f.server.url().trim_start_matches("http://").to_owned();
    let before = f.server.shared.panes.current().unwrap();
    let mut observed = Vec::new();
    for (path, headers, expected) in [
        ("/api/v1/plugin-operations/call", String::new(), 401),
        (
            "/api/v1/apps/change",
            format!("Cookie: soda_rust_session={}\r\n", f.secret.expose()),
            400,
        ),
        (
            "/api/v1/apps/change",
            format!(
                "Cookie: soda_rust_session={}\r\nSoda-Connection-Id: screen\r\n",
                f.secret.expose()
            ),
            400,
        ),
    ] {
        let mut stream = tokio::net::TcpStream::connect(&authority).await.unwrap();
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: {authority}\r\n{headers}Content-Type: application/json\r\nContent-Length: 999999\r\nConnection: close\r\n\r\n{{"
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        let mut bytes = [0; 1024];
        let status = tokio::time::timeout(Duration::from_secs(1), async {
            let n = stream.read(&mut bytes).await.unwrap();
            std::str::from_utf8(&bytes[..n])
                .ok()
                .and_then(|v| v.lines().next())
                .and_then(|v| v.split_whitespace().nth(1))
                .and_then(|v| v.parse::<u16>().ok())
        })
        .await
        .ok()
        .flatten();
        observed.push((status, expected));
        drop(stream);
    }
    let unchanged = Arc::ptr_eq(&before, &f.server.shared.panes.current().unwrap());
    f.finish().await;
    for (status, expected) in observed {
        assert_eq!(status, Some(expected));
    }
    assert!(unchanged);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn journal_admission_rate_backpressure_maps_to_http_429_and_never_reserves_or_dispatches_the_rejected_call()
 {
    let f = Fixture::new().await;
    let target = f.target();
    // Accepted journal reservations are deliberately rejected before transport;
    // this isolates the HTTP mapping from process/HTTP throughput measurement.
    for _ in 0..limits::CALL_RATE {
        let request = f.request("hold", json!({}));
        let id = request.call_id();
        accepted_contract(
            f.server.shared.apps.journal.reserve(
                f.caller(),
                Intent::Call(Arc::new(request)),
                Some(target.clone()),
            ),
            id,
        );
        f.server
            .shared
            .apps
            .journal
            .finish(
                id,
                crate::runtime::apps::journal::Completion::rejected("not_sent"),
            )
            .unwrap();
    }
    let call = f.request("echo", json!({}));
    let id = call.call_id();
    let response = request(&f, "/api/v1/plugin-operations/call")
        .json(&call)
        .send()
        .await
        .unwrap();
    let status = response.status();
    let retry = response
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let body: Value = response.json().await.unwrap();
    let absent = f.server.shared.apps.call_operation(&f.caller(), id);
    let dispatched = f.path.join("calls.json").exists();
    f.finish().await;
    assert_eq!(status, 429);
    assert_eq!(retry.as_deref(), Some("1"));
    assert_eq!(body["error"]["code"], "rate_limit");
    assert!(matches!(absent, Err(Error::NotFound)));
    assert!(!dispatched);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encoded_action_paths_are_rejected_before_body_collection_and_never_alias_a_fixed_operation_route()
 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let f = Fixture::new().await;
    let authority = f.server.url().trim_start_matches("http://").to_owned();
    let before = f.server.shared.panes.current().unwrap();
    let mut observed = Vec::new();
    for path in [
        "/api/v1/plugin-operations/%63all",
        "/api/v1/plugin-operations/%6cist",
        "/api/v1/plugin-operations/%6fperation",
        "/api/v1/apps/%63hange",
    ] {
        let mut stream = tokio::net::TcpStream::connect(&authority).await.unwrap();
        stream.write_all(format!("POST {path} HTTP/1.1\r\nHost: {authority}\r\nContent-Type: application/json\r\nContent-Length: 999999\r\nConnection: close\r\n\r\n{{").as_bytes()).await.unwrap();
        let mut bytes = [0; 1024];
        let early = tokio::time::timeout(Duration::from_secs(1), async {
            let n = stream.read(&mut bytes).await.unwrap();
            std::str::from_utf8(&bytes[..n])
                .ok()
                .and_then(|v| v.lines().next())
                .and_then(|v| v.split_whitespace().nth(1))
                .and_then(|v| v.parse::<u16>().ok())
        })
        .await
        .ok()
        .flatten();
        drop(stream);
        // Authenticated, complete bodies must not regain the dynamic operation.
        let mut call = serde_json::to_vec(&f.request("echo", json!({}))).unwrap();
        call.resize(limits::API_CALL_BYTES, b' ');
        let (status, _) = response(
            request(&f, path)
                .header(
                    "soda-connection-id",
                    f.lease.as_ref().unwrap().id().to_string(),
                )
                .header("content-type", "application/json")
                .body(call),
        )
        .await;
        let short = f.request("echo", json!({}));
        let short_id = short.call_id();
        let (short_status, _) = response(
            request(&f, path)
                .header(
                    "soda-connection-id",
                    f.lease.as_ref().unwrap().id().to_string(),
                )
                .json(&short),
        )
        .await;
        if short_status == 202 {
            let _ = f.wait(short_id).await;
        }
        observed.push((early, status, short_status));
    }
    let unchanged = Arc::ptr_eq(&before, &f.server.shared.panes.current().unwrap());
    let dispatched = f.path.join("calls.json").exists();
    f.finish().await;
    for (early, status, short_status) in observed {
        assert_eq!(early, Some(404));
        assert_eq!(status, 404);
        assert_eq!(short_status, 404);
    }
    assert!(unchanged);
    assert!(!dispatched);
}
