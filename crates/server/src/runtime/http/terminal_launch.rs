use super::{Shared, failure, operation_error, session, single, target};
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use std::sync::Arc;

#[cfg(target_os = "linux")]
pub(super) async fn create(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if shared.actor.is_some() {
        return failure(StatusCode::UNAUTHORIZED);
    }
    let Some(secret) = session(&headers, &shared) else {
        return failure(StatusCode::UNAUTHORIZED);
    };
    let result = async {
        let connection = target(
            single(&headers, "soda-connection-id").ok_or(crate::runtime::Error::InvalidInput)?,
        )?;
        let grant = shared
            .clients
            .connection(&shared.auth, secret.clone(), connection)?;
        if single(&headers, "content-type") != Some("application/json") {
            return Err(crate::runtime::Error::InvalidInput);
        }
        let request = sodashitsu_protocol::terminal_launch::Request::parse(&body)
            .ok_or(crate::runtime::Error::InvalidInput)?;
        shared
            .panes
            .call(
                secret,
                crate::runtime::panes::Operation::TerminalLaunch(request, grant),
            )
            .await
    }
    .await;
    match result {
        Ok(value) => (StatusCode::CREATED, Json(value)).into_response(),
        Err(error) => operation_error(error),
    }
}

#[cfg(not(target_os = "linux"))]
pub(super) async fn create() -> StatusCode {
    StatusCode::NOT_FOUND
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::runtime::http::AgentHttpFixture;
    #[tokio::test]
    async fn requires_cookie_even_with_bearer() {
        let fixture = AgentHttpFixture::new().await;
        let response = fixture
            .client
            .post(format!(
                "{}{}",
                fixture.server.url(),
                sodashitsu_protocol::terminal_launch::PATH
            ))
            .bearer_auth(fixture.token.expose())
            .header("content-type", "application/json")
            .body(r#"{"intent":{"kind":"create_workspace"},"cwd":{"policy":"home"}}"#)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        fixture.finish().await;
    }
}
