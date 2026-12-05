use super::{
    Shared, pane_management, session, single, tab_management, target, workspace_management,
};
use axum::{body::Bytes, extract::State, http::HeaderMap, response::Response};
use sodashitsu_protocol::local_tui::TabManagementRejection;
use std::sync::Arc;

pub(super) const PANE_PATH: &str = "/api/v1/pane-management";
pub(super) const WORKSPACE_PATH: &str = "/api/v1/workspace-management";
pub(super) const TAB_PATH: &str = "/api/v1/tab-management";

fn authorize(shared: &Arc<Shared>, headers: &HeaderMap) -> Result<(), tab_management::Failure> {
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
    Ok(())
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
    if let Err(error) = authorize(&shared, &headers) {
        return tab_management::failure(error);
    }
    workspace_management::manage(State(shared), headers, body).await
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
}
