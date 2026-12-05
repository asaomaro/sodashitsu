use super::{Shared, session, single, target};
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use sodashitsu_protocol::local_tui::{
    TransferRejection as Rejection, TransferReply as Reply, TransferRequest,
};
use std::sync::Arc;

#[derive(Clone)]
enum Failure {
    Rejected(Rejection),
    Unknown,
}

pub(super) fn sanitize(response: &Response) -> Option<Response> {
    response.extensions().get::<Failure>().cloned().map(failure)
}
fn failure(value: Failure) -> Response {
    let (status, reply) = match &value {
        Failure::Rejected(code) => (
            match code {
                Rejection::InvalidInput => StatusCode::BAD_REQUEST,
                Rejection::Unauthorized => StatusCode::UNAUTHORIZED,
                Rejection::Busy => StatusCode::TOO_MANY_REQUESTS,
                _ => StatusCode::CONFLICT,
            },
            Reply::Rejected { code: code.clone() },
        ),
        Failure::Unknown => (StatusCode::SERVICE_UNAVAILABLE, Reply::OutcomeUnknown {}),
    };
    let mut response = (status, Json(reply)).into_response();
    response.extensions_mut().insert(value);
    response
}
fn rejected(code: Rejection) -> Response {
    failure(Failure::Rejected(code))
}
fn unknown() -> Response {
    failure(Failure::Unknown)
}
pub(super) async fn manage(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(secret) = session(&headers, &shared) else {
        return rejected(Rejection::Unauthorized);
    };
    let Some(connection) = single(&headers, "soda-connection-id").and_then(|id| target(id).ok())
    else {
        return rejected(Rejection::InvalidInput);
    };
    let Ok(grant) = shared
        .clients
        .connection(&shared.auth, secret.clone(), connection)
    else {
        return rejected(Rejection::Unauthorized);
    };
    if !grant.is_normal_for(&shared.clients) {
        return rejected(Rejection::Unauthorized);
    }
    if single(&headers, "content-type") != Some("application/json") {
        return rejected(Rejection::InvalidInput);
    }
    let Ok(request) = serde_json::from_slice::<TransferRequest>(&body) else {
        return rejected(Rejection::InvalidInput);
    };
    match shared
        .panes
        .call(
            secret,
            super::super::panes::Operation::TransferTerminalPane(request, grant),
        )
        .await
    {
        Ok(value) => match serde_json::from_value::<Reply>(value) {
            Ok(Reply::Ok { result }) => Json(Reply::Ok { result }).into_response(),
            Ok(Reply::Rejected { code }) => rejected(code),
            _ => unknown(),
        },
        Err(super::super::Error::Busy) => rejected(Rejection::Busy),
        Err(super::super::Error::Unauthorized) => rejected(Rejection::Unauthorized),
        Err(_) => unknown(),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ScreenRequest {
    workspace_id: String,
    tab_id: String,
    selected_pane_id: String,
}

pub(super) async fn capture(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(secret) = session(&headers, &shared) else {
        return rejected(Rejection::Unauthorized);
    };
    let Some(connection) = single(&headers, "soda-connection-id").and_then(|id| target(id).ok())
    else {
        return rejected(Rejection::InvalidInput);
    };
    let Ok(grant) = shared
        .clients
        .connection(&shared.auth, secret.clone(), connection)
    else {
        return rejected(Rejection::Unauthorized);
    };
    if !grant.is_normal_for(&shared.clients) {
        return rejected(Rejection::Unauthorized);
    }
    if single(&headers, "content-type") != Some("application/json") {
        return rejected(Rejection::InvalidInput);
    }
    let Ok(request) = serde_json::from_slice::<ScreenRequest>(&body) else {
        return rejected(Rejection::InvalidInput);
    };
    let (Ok(workspace), Ok(tab), Ok(selected)) = (
        target(&request.workspace_id),
        target(&request.tab_id),
        target(&request.selected_pane_id),
    ) else {
        return rejected(Rejection::InvalidInput);
    };
    match shared
        .panes
        .call(
            secret,
            super::super::panes::Operation::CaptureTransferScreen(workspace, tab, selected, grant),
        )
        .await
    {
        Ok(value) => match serde_json::to_vec(&value) {
            Ok(bytes) if bytes.len() <= 128 * 1024 => Json(value).into_response(),
            _ => rejected(Rejection::TargetChanged),
        },
        Err(super::super::Error::Busy) => rejected(Rejection::Busy),
        Err(super::super::Error::Unauthorized) => rejected(Rejection::Unauthorized),
        Err(super::super::Error::Conflict) => rejected(Rejection::TargetChanged),
        Err(_) => unknown(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::http::AgentHttpFixture;
    use serde_json::json;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn web_pane_transfer_screen_begin_and_guards() {
        let f = AgentHttpFixture::new().await;
        let lease = f
            .server
            .shared
            .clients
            .register(&f.server.shared.auth, f.secret())
            .unwrap();
        let connection = lease.id().to_string();
        let before = f.server.shared.panes.source().current().unwrap();
        let tab = before
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == f.workspace)
            .unwrap()
            .tabs[0]
            .id;
        let request = json!({"workspace_id":f.workspace,"tab_id":tab,"selected_pane_id":f.pane});
        let send = |path: &str, cookie: &str, id: &str, body: String| {
            f.client
                .post(format!("{}{path}", f.server.url()))
                .header("cookie", cookie)
                .header("soda-connection-id", id)
                .header("content-type", "application/json")
                .body(body)
        };
        let path = "/api/v1/terminal/move-pane/screen";
        let reply = send(path, &f.cookie, &connection, request.to_string())
            .send()
            .await
            .unwrap();
        assert_eq!(reply.status(), StatusCode::OK);
        let captured: serde_json::Value = reply.json().await.unwrap();
        assert_eq!(captured["terminal_ids"], json!([f.pane]));
        assert_eq!(captured["screen"]["selected_pane_id"], json!(f.pane));
        assert_eq!(
            captured["layout"],
            serde_json::to_value(&before.snapshot().workspaces[0].tabs[0].layout).unwrap()
        );
        let begin = send(
            sodashitsu_protocol::local_tui::MOVE_PANE_PATH,
            &f.cookie,
            &connection,
            json!({"op":"begin","screen":captured["screen"]}).to_string(),
        )
        .send()
        .await
        .unwrap();
        assert_eq!(begin.status(), StatusCode::OK);
        let after = f.server.shared.panes.source().current().unwrap();
        assert_eq!(before.snapshot(), after.snapshot());
        for body in [
            json!({"workspace_id":f.workspace,"tab_id":tab,"selected_pane_id":f.pane,"extra":true}).to_string(),
            json!({"workspace_id":f.workspace,"tab_id":tab}).to_string(),
            json!({"workspace_id":uuid::Uuid::nil(),"tab_id":tab,"selected_pane_id":f.pane}).to_string(),
            json!({"workspace_id":"AAAAAAAA-AAAA-4AAA-8AAA-AAAAAAAAAAAA","tab_id":tab,"selected_pane_id":f.pane}).to_string(),
        ] {
            assert_eq!(send(path, &f.cookie, &connection, body).send().await.unwrap().status(), StatusCode::BAD_REQUEST);
        }
        assert_eq!(
            send(path, &f.cookie, &connection, " ".repeat(1025))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
        assert_eq!(
            send(path, "", &connection, request.to_string())
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        let login = f
            .client
            .post(format!("{}/api/v1/login", f.server.url()))
            .json(&json!({"token":f.token.expose()}))
            .send()
            .await
            .unwrap();
        let other = login.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        assert_eq!(
            send(path, &other, &connection, request.to_string())
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            send(path, &f.cookie, &connection, request.to_string())
                .header("origin", "http://invalid.example")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        drop(lease);
        assert_eq!(
            send(path, &f.cookie, &connection, request.to_string())
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        f.finish().await;
    }
}

#[cfg(test)]
mod observation_tests {
    use super::*;
    use crate::runtime::{http::AgentHttpFixture, panes::Operation};
    use serde_json::json;
    use sodashitsu_domain::{Direction, Edit};

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn web_pane_transfer_capture_observes_running_and_shared_zoom() {
        let f = AgentHttpFixture::new().await;
        let lease = f
            .server
            .shared
            .clients
            .register(&f.server.shared.auth, f.secret())
            .unwrap();
        let shared = &f.server.shared;
        let doc = shared.panes.source().current().unwrap();
        let tab = doc.snapshot().workspaces[0].tabs[0].id;
        let read =
            |selected| {
                f.client.post(format!("{}/api/v1/terminal/move-pane/screen", f.server.url()))
            .header("cookie", &f.cookie).header("soda-connection-id", lease.id().to_string())
            .json(&json!({"workspace_id":f.workspace,"tab_id":tab,"selected_pane_id":selected}))
            };
        let value: serde_json::Value = read(f.pane).send().await.unwrap().json().await.unwrap();
        let run = json!({"pane_id":f.pane,"run_id":f.run});
        assert_eq!(value["screen"]["visible_runs"], json!([run]));
        assert_eq!(value["screen"]["input"], run);
        shared
            .panes
            .call(
                f.secret(),
                Operation::Edit(Edit::SplitPane {
                    pane_id: f.pane,
                    direction: Direction::Right,
                    ratio: 0.5,
                    cwd: f.root.to_str().unwrap().into(),
                    shell: "/bin/cat".into(),
                }),
            )
            .await
            .unwrap();
        shared
            .panes
            .call(
                f.secret(),
                Operation::Edit(Edit::ZoomPane {
                    pane_id: f.pane,
                    enabled: true,
                }),
            )
            .await
            .unwrap();
        let doc = shared.panes.source().current().unwrap();
        let other = doc.snapshot().workspaces[0].tabs[0]
            .panes
            .iter()
            .find(|p| p.id != f.pane)
            .unwrap()
            .id;
        let response = read(other).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let value: serde_json::Value = read(f.pane).send().await.unwrap().json().await.unwrap();
        assert_eq!(value["zoomed_pane_id"], json!(f.pane));
        assert_eq!(value["screen"]["visible_runs"], json!([run]));
        assert_eq!(value["screen"]["input"], run);
        assert_eq!(value["terminal_ids"].as_array().unwrap().len(), 2);
        drop(lease);
        f.finish().await;
    }
}
