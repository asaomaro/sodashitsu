//! Browser worktree endpoint; the pane hub owns accepted operations.
use super::{Shared, session, single};
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use sodashitsu_protocol::worktree_management::{Rejection, Reply, Request};
use std::sync::Arc;

#[derive(Clone)]
enum Failure {
    Rejected(Rejection),
    OutcomeUnknown { path: Option<String> },
    RemovedCloseUnknown { path: String },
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
                Rejection::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
                _ => StatusCode::CONFLICT,
            },
            Reply::Rejected { code: code.clone() },
        ),
        Failure::OutcomeUnknown { path } => (
            StatusCode::SERVICE_UNAVAILABLE,
            Reply::OutcomeUnknown { path: path.clone() },
        ),
        Failure::RemovedCloseUnknown { path } => (
            StatusCode::SERVICE_UNAVAILABLE,
            Reply::RemovedCloseUnknown { path: path.clone() },
        ),
    };
    let mut response = (status, Json(reply)).into_response();
    response.extensions_mut().insert(value);
    response
}

fn rejected(code: Rejection) -> Response {
    failure(Failure::Rejected(code))
}

fn unknown() -> Response {
    failure(Failure::OutcomeUnknown { path: None })
}

pub(super) async fn manage(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(secret) = session(&headers, &shared) else {
        return rejected(Rejection::Unauthorized);
    };
    let Ok((_, grant)) = super::displays::grant(&headers, &shared) else {
        return rejected(Rejection::Unauthorized);
    };
    if !shared.auth.verify_normal_session(&secret)
        || shared.actor.is_some()
        || !grant.is_normal_for(&shared.clients)
    {
        return rejected(Rejection::Unauthorized);
    }
    if single(&headers, "content-type") != Some("application/json")
        || body.len() > sodashitsu_protocol::worktree_management::MAX_BODY_BYTES
    {
        return rejected(Rejection::InvalidInput);
    }
    let Ok(request) = serde_json::from_slice::<Request>(&body) else {
        return rejected(Rejection::InvalidInput);
    };
    match shared
        .panes
        .call(
            secret,
            super::super::panes::Operation::WorktreeManagement(
                request,
                grant,
                shared.git_history.clone(),
            ),
        )
        .await
    {
        Ok(value) => match serde_json::from_value::<Reply>(value) {
            Ok(Reply::Rejected { code }) => rejected(code),
            Ok(Reply::OutcomeUnknown { path }) => failure(Failure::OutcomeUnknown { path }),
            Ok(Reply::RemovedCloseUnknown { path }) => {
                failure(Failure::RemovedCloseUnknown { path })
            }
            Ok(reply) => Json(reply).into_response(),
            Err(_) => unknown(),
        },
        Err(super::super::Error::Unauthorized) => rejected(Rejection::Unauthorized),
        Err(super::super::Error::Busy) => rejected(Rejection::Busy),
        Err(_) => unknown(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::http::AgentHttpFixture;
    use serde_json::json;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn browser_inventory_preview_and_creation_recheck_connection_and_revision() {
        let f = AgentHttpFixture::with_nested_project().await;
        let project = f.root.join("project");
        crate::runtime::git_history::tests::fixture_git(&project, &["init", "-qb", "main"]);
        crate::runtime::git_history::tests::fixture_git(
            &project,
            &["commit", "--allow-empty", "-qm", "base"],
        );
        crate::runtime::git_history::tests::fixture_git(&project, &["branch", "existing"]);
        let lease = f
            .server
            .shared
            .clients
            .register(&f.server.shared.auth, f.secret())
            .unwrap();
        let connection = lease.id().to_string();
        let endpoint = format!(
            "{}{}",
            f.server.url(),
            sodashitsu_protocol::worktree_management::PATH
        );
        let send = |body: serde_json::Value| {
            f.client
                .post(&endpoint)
                .header("cookie", &f.cookie)
                .header("origin", f.server.url())
                .header("soda-connection-id", &connection)
                .json(&body)
        };
        let list = json!({"op":"list", "workspace_id":f.workspace});
        assert_eq!(
            f.client
                .post(&endpoint)
                .header("cookie", &f.cookie)
                .header("origin", f.server.url())
                .json(&list)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        let response = send(list).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let listed: serde_json::Value = response.json().await.unwrap();
        assert_eq!(listed["status"], "listed");
        assert_eq!(listed["entries"][0]["branch"], "main");
        let response = send(json!({"op":"preview","workspace_id":f.workspace,"branch":"existing"}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let preview: serde_json::Value = response.json().await.unwrap();
        let body = json!({"op":"create","workspace_id":f.workspace,"branch":"existing","expected_revision":preview["revision"]});
        let created = send(body).send().await.unwrap();
        assert_eq!(created.status(), StatusCode::OK);
        let result: serde_json::Value = created.json().await.unwrap();
        assert_eq!(result["status"], "created");
        let path = result["path"].as_str().unwrap().to_owned();
        assert!(std::path::Path::new(&path).is_dir());
        let before: serde_json::Value = send(json!({"op":"list","workspace_id":f.workspace}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        f.server
            .shared
            .panes
            .call(
                f.secret(),
                super::super::super::panes::Operation::Edit(
                    sodashitsu_domain::Edit::AddWorkspace {
                        cwd: path.clone(),
                        shell: "/bin/sh".into(),
                    },
                ),
            )
            .await
            .unwrap();
        let opened = f.server.shared.panes.source().current().unwrap();
        let opened_id = opened
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| workspace.cwd == path)
            .unwrap()
            .id;
        let stale = send(json!({"op":"remove","workspace_id":f.workspace,"path":path,"force":false,"expected_revision":before["revision"]})).send().await.unwrap();
        assert_eq!(stale.status(), StatusCode::CONFLICT);
        assert_eq!(
            stale.json::<serde_json::Value>().await.unwrap()["code"],
            "target_changed"
        );
        assert!(std::path::Path::new(&path).is_dir());
        let after: serde_json::Value = send(json!({"op":"list","workspace_id":f.workspace}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        f.server
            .shared
            .panes
            .call(
                f.secret(),
                super::super::super::panes::Operation::Edit(
                    sodashitsu_domain::Edit::CloseWorkspace {
                        workspace_id: opened_id,
                    },
                ),
            )
            .await
            .unwrap();
        f.server
            .shared
            .panes
            .call(
                f.secret(),
                super::super::super::panes::Operation::Edit(
                    sodashitsu_domain::Edit::AddWorkspace {
                        cwd: path.clone(),
                        shell: "/bin/sh".into(),
                    },
                ),
            )
            .await
            .unwrap();
        let replacement_id = f
            .server
            .shared
            .panes
            .source()
            .current()
            .unwrap()
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| workspace.cwd == path)
            .unwrap()
            .id;
        assert_ne!(replacement_id, opened_id);
        let stale_replacement = send(json!({"op":"remove","workspace_id":f.workspace,"path":path,"force":false,"expected_revision":after["revision"]})).send().await.unwrap();
        assert_eq!(stale_replacement.status(), StatusCode::CONFLICT);
        assert_eq!(
            stale_replacement.json::<serde_json::Value>().await.unwrap()["code"],
            "target_changed"
        );
        let fresh: serde_json::Value = send(json!({"op":"list","workspace_id":f.workspace}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let removed = send(json!({"op":"remove","workspace_id":f.workspace,"path":path,"force":false,"expected_revision":fresh["revision"]})).send().await.unwrap();
        assert_eq!(removed.status(), StatusCode::OK);
        let removed: serde_json::Value = removed.json().await.unwrap();
        assert_eq!(removed["status"], "removed");
        assert_eq!(removed["closed_workspace_id"], replacement_id.to_string());
        assert!(!std::path::Path::new(&path).exists());
        assert!(
            !f.server
                .shared
                .panes
                .source()
                .current()
                .unwrap()
                .snapshot()
                .workspaces
                .iter()
                .any(|workspace| workspace.id == replacement_id)
        );
    }
}
