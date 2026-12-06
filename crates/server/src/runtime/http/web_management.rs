use super::{
    Shared, pane_management, session, single, tab_management, target, workspace_management,
};
use axum::{body::Bytes, extract::State, http::HeaderMap, response::Response};
use sodashitsu_protocol::local_tui::TabManagementRejection;
use std::sync::Arc;

pub(super) const PANE_PATH: &str = "/api/v1/pane-management";
pub(super) const WORKSPACE_PATH: &str = "/api/v1/workspace-management";
pub(super) const TAB_PATH: &str = "/api/v1/tab-management";

fn authorize(
    shared: &Arc<Shared>,
    headers: &HeaderMap,
) -> Result<crate::runtime::lifecycle::ConnectionGrant, tab_management::Failure> {
    use tab_management::Failure::Rejected;
    if shared.actor.is_some() {
        return Err(Rejected(TabManagementRejection::Unauthorized));
    }
    let secret = session(headers, shared).ok_or(Rejected(TabManagementRejection::Unauthorized))?;
    if !shared.auth.verify_normal_session(&secret) {
        return Err(Rejected(TabManagementRejection::Unauthorized));
    }
    let id = single(headers, "soda-connection-id")
        .and_then(|value| target(value).ok())
        .ok_or(Rejected(TabManagementRejection::InvalidInput))?;
    let grant = shared
        .clients
        .connection(&shared.auth, secret, id)
        .map_err(|_| Rejected(TabManagementRejection::Unauthorized))?;
    if !grant.is_normal_for(&shared.clients) {
        return Err(Rejected(TabManagementRejection::Unauthorized));
    }
    Ok(grant)
}

pub(super) async fn pane(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(error) = authorize(&shared, &headers) {
        return tab_management::failure(error);
    }
    pane_management::manage(State(shared), headers, body).await
}
pub(super) async fn workspace(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let grant = match authorize(&shared, &headers) {
        Ok(grant) => grant,
        Err(error) => return tab_management::failure(error),
    };
    let action = serde_json::from_slice::<serde_json::Value>(&body)
        .ok()
        .and_then(|value| value.get("action")?.get("op")?.as_str().map(str::to_owned));
    if !matches!(
        action.as_deref(),
        Some("inspect_close" | "close_confirmed" | "inspect_linked" | "close_linked")
    ) {
        return workspace_management::manage(State(shared), headers, body).await;
    }
    use sodashitsu_protocol::local_tui::TabManagementRejection as Rejection;
    use tab_management::Failure;
    if single(&headers, "content-type") != Some("application/json") {
        return tab_management::failure(Failure::Rejected(Rejection::InvalidInput));
    }
    let Ok(request) = serde_json::from_slice::<crate::runtime::panes::WorkspaceCloseRequest>(&body)
    else {
        return tab_management::failure(Failure::Rejected(Rejection::InvalidInput));
    };
    let Some(secret) = session(&headers, &shared) else {
        return tab_management::failure(Failure::Rejected(Rejection::Unauthorized));
    };
    let value = match shared
        .panes
        .call(
            secret,
            crate::runtime::panes::Operation::ManageWebWorkspaceClose(request, grant),
        )
        .await
    {
        Ok(value) => value,
        Err(crate::runtime::Error::Busy) => {
            return tab_management::failure(Failure::Rejected(Rejection::Busy));
        }
        Err(crate::runtime::Error::Unauthorized) => {
            return tab_management::failure(Failure::Rejected(Rejection::Unauthorized));
        }
        Err(_) => return tab_management::failure(Failure::Unknown),
    };
    use axum::response::IntoResponse;
    match value.get("status").and_then(|v| v.as_str()) {
        Some("ok") => axum::Json(value).into_response(),
        Some("rejected") => match serde_json::from_value::<Rejection>(value["code"].clone()) {
            Ok(code) => tab_management::failure(Failure::Rejected(code)),
            Err(_) => tab_management::failure(Failure::Unknown),
        },
        _ => tab_management::failure(Failure::Unknown),
    }
}
pub(super) async fn tab(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(error) = authorize(&shared, &headers) {
        return tab_management::failure(error);
    }
    tab_management::manage(State(shared), headers, body).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::http::AgentHttpFixture;
    use axum::http::StatusCode;
    use futures_util::StreamExt;
    use std::time::Duration;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn browser_routes_require_normal_cookie_and_live_connection() {
        let fixture = AgentHttpFixture::new().await;
        let mut handshake = format!("ws://{}/api/v1/ws", fixture.server.address())
            .into_client_request()
            .unwrap();
        for (name, value) in [
            ("cookie", fixture.cookie.as_str()),
            ("origin", fixture.server.url().as_str()),
            ("sec-websocket-protocol", "soda.v1"),
        ] {
            handshake.headers_mut().insert(name, value.parse().unwrap());
        }
        let (mut socket, _) = tokio_tungstenite::connect_async(handshake).await.unwrap();
        let welcome = tokio::time::timeout(Duration::from_secs(4), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
        let connection = welcome["connection_id"].as_str().unwrap();
        for path in [PANE_PATH, WORKSPACE_PATH, TAB_PATH] {
            let url = format!("{}{path}", fixture.server.url());
            let absent = fixture
                .client
                .post(&url)
                .header("soda-connection-id", connection)
                .header("content-type", "application/json")
                .body("{}")
                .send()
                .await
                .unwrap();
            assert_eq!(absent.status(), StatusCode::UNAUTHORIZED);
            let missing_connection = fixture
                .client
                .post(&url)
                .header("cookie", &fixture.cookie)
                .header("content-type", "application/json")
                .body("{}")
                .send()
                .await
                .unwrap();
            assert_eq!(missing_connection.status(), StatusCode::BAD_REQUEST);
            let stale = fixture
                .client
                .post(&url)
                .header("cookie", &fixture.cookie)
                .header("soda-connection-id", uuid::Uuid::new_v4().to_string())
                .header("content-type", "application/json")
                .body("{}")
                .send()
                .await
                .unwrap();
            assert_eq!(stale.status(), StatusCode::UNAUTHORIZED);
            // A valid live grant reaches the existing parser; malformed bodies are rejected there.
            let malformed = fixture
                .client
                .post(&url)
                .header("cookie", &fixture.cookie)
                .header("soda-connection-id", connection)
                .header("content-type", "application/json")
                .body("{}")
                .send()
                .await
                .unwrap();
            assert_eq!(malformed.status(), StatusCode::BAD_REQUEST);
            assert_eq!(malformed.headers()["cache-control"], "no-store");
        }
        let document = fixture.server.shared.panes.source().current().unwrap();
        let workspace = &document.snapshot().workspaces[0];
        let tab = &workspace.tabs[0];
        let focus = serde_json::json!({"workspace_id":workspace.id, "tab_id":tab.id, "pane_id":fixture.pane,
            "layout_digest":sodashitsu_domain::terminal_layout_digest(&tab.layout, tab.zoomed_pane_id, [fixture.pane]).unwrap(),
            "runs":[{"pane_id":fixture.pane,"run_id":fixture.run}]});
        let inspected = fixture.client.post(format!("{}{PANE_PATH}", fixture.server.url()))
            .header("cookie", &fixture.cookie).header("soda-connection-id", connection)
            .json(&serde_json::json!({"focus":focus,"action":{"op":"inspect","intent":"rename","origins":null}}))
            .send().await.unwrap();
        assert_eq!(inspected.status(), StatusCode::OK);
        let inspected: serde_json::Value = inspected.json().await.unwrap();
        assert_eq!(inspected["result"]["op"], "context");
        let legacy = fixture
            .client
            .post(format!(
                "{}{}",
                fixture.server.url(),
                sodashitsu_protocol::local_tui::MANAGE_TAB_PATH
            ))
            .header("cookie", &fixture.cookie)
            .header("soda-connection-id", connection)
            .body("{}")
            .send()
            .await
            .unwrap();
        assert_eq!(legacy.status(), StatusCode::NOT_FOUND);
        drop(socket);
        fixture.finish().await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn linked_close_binds_real_git_representatives_and_survives_cancelled_response() {
        use crate::runtime::{Config, Server};
        use sodashitsu_domain::{Edit, Focus, Group, SessionDocument, Snapshot, Workspace, new_id};
        use std::{
            fs,
            os::unix::fs::{DirBuilderExt, PermissionsExt},
        };
        let root = std::env::temp_dir().join(format!("soda-linked-close-{}", new_id().unwrap()));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let state = root.join("state");
        fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
        let repo = root.join("repo");
        fs::create_dir(&repo).unwrap();
        let git = crate::runtime::git_history::tests::fixture_git;
        git(&repo, &["init", "-q"]);
        git(&repo, &["commit", "-qm", "initial", "--allow-empty"]);
        let linked = root.join("linked");
        git(
            &repo,
            &["worktree", "add", "-qb", "linked", linked.to_str().unwrap()],
        );
        let other = root.join("other");
        fs::create_dir(&other).unwrap();
        git(&other, &["init", "-q"]);
        let ws = |path: &std::path::Path| {
            Workspace::single(path.to_str().unwrap().into(), "/bin/cat".into()).unwrap()
        };
        let mut linked_a = ws(&linked);
        let mut linked_b = ws(&linked);
        let main = ws(&repo);
        let mut other = ws(&other);
        for workspace in [&mut linked_a, &mut linked_b, &mut other] {
            let tab = &mut workspace.tabs[0];
            let pane_id = tab.panes[0].id;
            tab.panes[0].content = sodashitsu_domain::PaneContent::App {
                binding: sodashitsu_domain::AppBinding {
                    id: new_id().unwrap(),
                    extension_key: "opaque:fixture".into(),
                },
            };
            tab.views.push(sodashitsu_domain::ViewBinding {
                id: new_id().unwrap(),
                extension_key: "opaque:fixture".into(),
                view_id: "view".into(),
                target: sodashitsu_domain::ViewTarget::Tab,
                pane_id,
                placement: sodashitsu_domain::ViewPlacement::Left,
            });
        }
        let group = new_id().unwrap();
        linked_a.group_id = Some(group);
        let main_id = main.id;
        let other_id = other.id;
        let linked_ids = [linked_a.id, linked_b.id];
        let main_tab = main.tabs[0].id;
        let main_pane = main.tabs[0].panes[0].id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.groups.push(Group {
            id: group,
            label: "manual".into(),
            collapsed: false,
        });
        snapshot.focus = Some(Focus {
            workspace_id: main_id,
            tab_id: main_tab,
            pane_id: main_pane,
        });
        snapshot.workspaces = vec![linked_a, main, linked_b, other];
        let file = state.join("session.json");
        fs::write(
            &file,
            SessionDocument::new(snapshot).unwrap().to_json().unwrap(),
        )
        .unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        let mut server = Server::start(Config {
            state_dir: state,
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        })
        .await
        .unwrap();
        let token = server.take_initial_token().unwrap();
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .no_proxy()
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap();
        let login = client
            .post(format!("{}/api/v1/login", server.url()))
            .json(&serde_json::json!({"token":token.expose()}))
            .send()
            .await
            .unwrap();
        assert_eq!(login.status(), StatusCode::OK);
        let cookie = login.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let started = client
            .post(format!("{}/api/v1/panes/{main_pane}/start", server.url()))
            .header("cookie", &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(started.status(), StatusCode::OK);
        let status: serde_json::Value = client
            .get(format!("{}/api/v1/panes/{main_pane}/status", server.url()))
            .header("cookie", &cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(status["run_id"].as_str().is_some());
        let mut handshake = format!("ws://{}/api/v1/ws", server.address())
            .into_client_request()
            .unwrap();
        for (name, value) in [
            ("cookie", cookie.as_str()),
            ("origin", server.url().as_str()),
            ("sec-websocket-protocol", "soda.v1"),
        ] {
            handshake.headers_mut().insert(name, value.parse().unwrap());
        }
        let (mut socket, _) = tokio_tungstenite::connect_async(handshake).await.unwrap();
        let welcome = tokio::time::timeout(Duration::from_secs(4), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
        let connection = welcome["connection_id"].as_str().unwrap().to_owned();
        let path = format!("{}{WORKSPACE_PATH}", server.url());
        let inspect = || {
            client
                .post(&path)
                .header("cookie", &cookie)
                .header("soda-connection-id", &connection)
                .json(&serde_json::json!({"workspace_id":main_id,"action":{"op":"inspect_linked"}}))
        };
        let reply = inspect().send().await.unwrap();
        assert_eq!(reply.status(), StatusCode::OK);
        let value: serde_json::Value = reply.json().await.unwrap();
        let ids = value["result"]["workspace_ids"].as_array().unwrap();
        assert_eq!(ids.len(), 2);
        assert_eq!(ids[0], main_id.to_string());
        let linked_id = uuid::Uuid::parse_str(ids[1].as_str().unwrap()).unwrap();
        assert!(linked_ids.contains(&linked_id));
        let digest = value["result"]["digest"].clone();
        for id in linked_ids {
            let linked_response = client
                .post(&path)
                .header("cookie", &cookie)
                .header("soda-connection-id", &connection)
                .json(&serde_json::json!({"workspace_id":id,"action":{"op":"inspect_linked"}}))
                .send()
                .await
                .unwrap();
            assert_eq!(linked_response.status(), StatusCode::OK);
            let linked_value: serde_json::Value = linked_response.json().await.unwrap();
            assert_eq!(
                linked_value["result"]["workspace_ids"],
                serde_json::json!([])
            );
            assert!(linked_value["result"]["digest"].is_null());
        }
        // A background app-only workspace needs no PTY observation. Its confirmation
        // must be invalidated by the same document revision change as linked close.
        let single = client
            .post(&path)
            .header("cookie", &cookie)
            .header("soda-connection-id", &connection)
            .json(&serde_json::json!({"workspace_id":linked_id,"action":{"op":"inspect_close"}}))
            .send()
            .await
            .unwrap();
        assert_eq!(single.status(), StatusCode::OK);
        let single: serde_json::Value = single.json().await.unwrap();
        let single_digest = single["result"]["digest"].clone();
        let secret = server.shared.auth.cookies().parse(Some(&cookie)).unwrap();
        server
            .shared
            .panes
            .call(
                secret,
                crate::runtime::panes::Operation::Edit(Edit::RenameWorkspace {
                    workspace_id: linked_id,
                    label: "changed".into(),
                }),
            )
            .await
            .unwrap();
        let stale_single=client.post(&path).header("cookie", &cookie).header("soda-connection-id", &connection)
            .json(&serde_json::json!({"workspace_id":linked_id,"action":{"op":"close_confirmed","digest":single_digest}})).send().await.unwrap();
        assert_eq!(stale_single.status(), StatusCode::CONFLICT);
        let stale = client
            .post(&path)
            .header("cookie", &cookie)
            .header("soda-connection-id", &connection)
            .json(
                &serde_json::json!({"workspace_id":main_id,"action":{"op":"close_linked","digest":digest}}),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(stale.status(), StatusCode::CONFLICT);
        let value: serde_json::Value = inspect().send().await.unwrap().json().await.unwrap();
        let digest = value["result"]["digest"].clone();
        let (entered, release) = server.shared.files.pause_next_domain_prepared();
        let close_client = client.clone();
        let close_path = path.clone();
        let close_cookie = cookie.clone();
        let close_connection = connection.clone();
        let close = tokio::spawn(async move {
            close_client.post(close_path).header("cookie", close_cookie).header("soda-connection-id", close_connection)
            .json(&serde_json::json!({"workspace_id":main_id,"action":{"op":"close_linked","digest":digest}})).send().await
        });
        tokio::time::timeout(Duration::from_secs(8), entered)
            .await
            .unwrap()
            .unwrap();
        close.abort();
        let _ = close.await;
        release.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                let document = server.shared.panes.source().current().unwrap();
                if !document
                    .snapshot()
                    .workspaces
                    .iter()
                    .any(|workspace| workspace.id == main_id)
                {
                    assert!(
                        !document
                            .snapshot()
                            .workspaces
                            .iter()
                            .any(|workspace| workspace.id == linked_id)
                    );
                    assert!(
                        document
                            .snapshot()
                            .workspaces
                            .iter()
                            .any(|workspace| linked_ids.contains(&workspace.id))
                    );
                    assert_eq!(document.snapshot().workspaces.len(), 2);
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let single = client
            .post(&path)
            .header("cookie", &cookie)
            .header("soda-connection-id", &connection)
            .json(&serde_json::json!({"workspace_id":other_id,"action":{"op":"inspect_close"}}))
            .send()
            .await
            .unwrap();
        assert_eq!(single.status(), StatusCode::OK);
        let single: serde_json::Value = single.json().await.unwrap();
        let done=client.post(&path).header("cookie", &cookie).header("soda-connection-id", &connection)
            .json(&serde_json::json!({"workspace_id":other_id,"action":{"op":"close_confirmed","digest":single["result"]["digest"]}})).send().await.unwrap();
        assert_eq!(done.status(), StatusCode::OK);
        let state = server.shared.panes.source().current().unwrap();
        assert!(!state.snapshot().workspaces.iter().any(|w| w.id == other_id));
        assert!(
            state
                .snapshot()
                .workspaces
                .iter()
                .any(|w| linked_ids.contains(&w.id))
        );
        drop(socket);
        assert!(server.shutdown().await.unwrap().complete);
        fs::remove_dir_all(root).unwrap();
    }
}
