use super::tab_management::{Failure, failure};
use super::{Shared, session, single, target};
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use sodashitsu_protocol::local_tui::{
    ArrangementReply as Reply, ArrangementRequest, TabManagementRejection as Rejection,
};
use std::sync::Arc;

pub(super) async fn manage(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(secret) = session(&headers, &shared) else {
        return failure(Failure::Rejected(Rejection::Unauthorized));
    };
    let Some(connection) = single(&headers, "soda-connection-id").and_then(|id| target(id).ok())
    else {
        return failure(Failure::Rejected(Rejection::InvalidInput));
    };
    let Ok(grant) = shared
        .clients
        .connection(&shared.auth, secret.clone(), connection)
    else {
        return failure(Failure::Rejected(Rejection::Unauthorized));
    };
    if !grant.is_normal_for(&shared.clients) {
        return failure(Failure::Rejected(Rejection::Unauthorized));
    }
    if single(&headers, "content-type") != Some("application/json") {
        return failure(Failure::Rejected(Rejection::InvalidInput));
    }
    let Ok(request) = serde_json::from_slice::<ArrangementRequest>(&body) else {
        return failure(Failure::Rejected(Rejection::InvalidInput));
    };
    match shared
        .panes
        .call(
            secret,
            super::super::panes::Operation::ArrangeTerminalPane(request, grant),
        )
        .await
    {
        Ok(value) => match serde_json::from_value::<Reply>(value) {
            Ok(Reply::Ok { result }) => Json(Reply::Ok { result }).into_response(),
            Ok(Reply::Rejected { code }) => {
                let code = match code {
                    sodashitsu_protocol::local_tui::PaneManagementRejection::InvalidInput => {
                        Rejection::InvalidInput
                    }
                    sodashitsu_protocol::local_tui::PaneManagementRejection::Unauthorized => {
                        Rejection::Unauthorized
                    }
                    sodashitsu_protocol::local_tui::PaneManagementRejection::TargetChanged => {
                        Rejection::TargetChanged
                    }
                    sodashitsu_protocol::local_tui::PaneManagementRejection::Busy => {
                        Rejection::Busy
                    }
                };
                failure(Failure::Rejected(code))
            }
            _ => failure(Failure::Unknown),
        },
        Err(super::super::Error::Busy) => failure(Failure::Rejected(Rejection::Busy)),
        Err(super::super::Error::Unauthorized) => {
            failure(Failure::Rejected(Rejection::Unauthorized))
        }
        Err(_) => failure(Failure::Unknown),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::http::AgentHttpFixture;
    use axum::http::StatusCode;
    use serde_json::json;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn web_arrangement_plan_authentication_and_input_guards() {
        let f = AgentHttpFixture::new().await;
        let lease = f
            .server
            .shared
            .clients
            .register(&f.server.shared.auth, f.secret())
            .unwrap();
        let connection = lease.id().to_string();
        let tab = f
            .server
            .shared
            .panes
            .source()
            .current()
            .unwrap()
            .snapshot()
            .workspaces[0]
            .tabs[0]
            .id;
        let captured: serde_json::Value = f
            .client
            .post(format!(
                "{}/api/v1/terminal/move-pane/screen",
                f.server.url()
            ))
            .header("cookie", &f.cookie)
            .header("soda-connection-id", &connection)
            .json(&json!({"workspace_id":f.workspace,"tab_id":tab,"selected_pane_id":f.pane}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let body = json!({"op":"begin","screen":captured["screen"]}).to_string();
        let send = |cookie: &str, body: String| {
            f.client
                .post(format!(
                    "{}{}",
                    f.server.url(),
                    sodashitsu_protocol::local_tui::ARRANGE_PANE_PATH
                ))
                .header("cookie", cookie)
                .header("soda-connection-id", &connection)
                .header("content-type", "application/json")
                .body(body)
        };
        let response = send(&f.cookie, body.clone()).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.json::<serde_json::Value>().await.unwrap()["result"]["op"],
            "begun"
        );
        assert_eq!(
            send("", body.clone()).send().await.unwrap().status(),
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
            send(&other, body.clone()).send().await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            send(&f.cookie, body.clone())
                .header("origin", "http://invalid.example")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send(
                &f.cookie,
                json!({"op":"begin","screen":captured["screen"],"extra":true}).to_string()
            )
            .send()
            .await
            .unwrap()
            .status(),
            StatusCode::BAD_REQUEST
        );
        let mut exact = body.clone();
        exact.push_str(
            &" ".repeat(sodashitsu_protocol::local_tui::ARRANGE_PANE_BODY_BYTES - exact.len()),
        );
        assert_eq!(
            send(&f.cookie, exact.clone())
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        exact.push(' ');
        assert_eq!(
            send(&f.cookie, exact).send().await.unwrap().status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
        drop(lease);
        assert_eq!(
            send(&f.cookie, body).send().await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        f.finish().await;
    }
}
