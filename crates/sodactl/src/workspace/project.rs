use super::{Error, current, response, state};
use crate::{client, machines::Server, ws_client::Socket};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use sodashitsu_apps::{ConfigOperation, ConfigRequest, Id, ProjectCatalog};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::{Instant, sleep, timeout_at};

const RECORD_LIMIT: usize = 512 * 1024 + 4096;
fn issue(
    id: Option<Id>,
    workspace: Option<Id>,
    phase: &'static str,
    result: Option<Value>,
) -> Error {
    let mut e = Error::new(
        "ProjectOperation",
        "project operation did not complete; inspect its journal and workspace state",
        phase,
    );
    e.operation = id;
    e.workspace = workspace;
    e.result = result;
    e
}
fn render(op: &ConfigOperation) -> Value {
    let mut value = op.value().clone();
    value["result"] = json!(op.result());
    value
}
async fn post(
    server: &Server,
    connection: uuid::Uuid,
    route: &str,
    body: Value,
    status: StatusCode,
    limit: usize,
) -> Result<Vec<u8>, Error> {
    let r = server
        .request(Method::POST, route)?
        .header("soda-connection-id", connection.to_string())
        .json(&body)
        .send()
        .await
        .map_err(|_| client::network())?;
    response(r, status, limit).await
}
fn change_failure(mut e: Error, workspace: Id, id: Id) -> Error {
    e.workspace = Some(workspace);
    e.operation = Some(id);
    if e.phase == "not_sent" {
        e.phase = "unknown";
    }
    e
}
async fn socket(server: &Server) -> Result<Socket, Error> {
    Ok(Socket::connect(server.request(Method::GET, "api/v1/ws")?, &server.origin()).await?)
}
async fn lookup(server: &Server, connection: uuid::Uuid, id: Id) -> Result<ConfigOperation, Error> {
    let bytes = post(
        server,
        connection,
        "api/v1/apps/operation",
        json!({"operation_id":id}),
        StatusCode::OK,
        RECORD_LIMIT,
    )
    .await?;
    ConfigOperation::parse(&bytes, id).map_err(|_| client::network().into())
}
pub(super) async fn operation(server: &Server, id: Id, deadline: Instant) -> Result<Value, Error> {
    let mut ws = timeout_at(deadline, socket(server))
        .await
        .map_err(|_| issue(Some(id), None, "not_sent", None))?
        .map_err(|mut e| {
            e.operation = Some(id);
            e
        })?;
    let connection = ws.connection_id();
    let mut observe = |_| {};
    tokio::select! {
        biased;
        _ = ws.wait_closed_observe(&mut observe) => Err(issue(Some(id), None, "not_sent", None)),
        r = timeout_at(deadline, lookup(server, connection, id)) => {
            let op = r.map_err(|_| issue(Some(id), None, "not_sent", None))?.map_err(|mut e| { e.operation = Some(id); e })?;
            Ok(json!({"operation":render(&op)}))
        }
    }
}
pub(super) async fn set(
    server: &Server,
    workspace: Id,
    desired: Option<String>,
    deadline: Instant,
) -> Result<Value, Error> {
    let old = timeout_at(deadline, state(server))
        .await
        .map_err(|_| issue(None, Some(workspace), "not_sent", None))??;
    if current(&old, workspace)? == desired {
        return Ok(
            json!({"workspace_id":workspace,"project_dir":desired,"changed":false,"operation_id":null,"operation":null}),
        );
    }
    let mut ws = timeout_at(deadline, socket(server))
        .await
        .map_err(|_| issue(None, Some(workspace), "not_sent", None))??;
    let connection = ws.connection_id();
    let known: Arc<Mutex<Option<Value>>> = Arc::new(Mutex::new(None));
    let operation: Arc<Mutex<Option<Id>>> = Arc::new(Mutex::new(None));
    let sent = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let observed = Arc::new(Mutex::new(None::<Value>));
    let mut observe = |doc: sodashitsu_domain::SessionDocument| {
        *observed.lock().unwrap() = Some(json!(doc));
    };
    let work = async {
        let bytes = post(
            server,
            connection,
            "api/v1/apps/catalog",
            json!({"workspace_id":workspace}),
            StatusCode::OK,
            sodashitsu_apps::limits::CATALOG_BYTES,
        )
        .await?;
        let catalog = ProjectCatalog::parse(&bytes, workspace).map_err(|_| client::network())?;
        let latest = state(server).await?;
        if current(&latest, workspace)? != current(&old, workspace)? {
            return Err(issue(None, Some(workspace), "not_sent", None));
        }
        let id = Id::new().map_err(|_| client::network())?;
        *operation.lock().unwrap() = Some(id);
        let body = json!({"operation_id":id,"expected_revision":catalog.source_revision().get(),"change":{"kind":"set_project","workspace_id":workspace,"project_dir":desired}});
        ConfigRequest::from_value(body.clone())
            .map_err(|_| crate::Failure::input("invalid project setting"))?;
        if Instant::now() >= deadline {
            return Err(issue(Some(id), Some(workspace), "not_sent", None));
        }
        sent.store(true, std::sync::atomic::Ordering::SeqCst);
        let bytes = match post(
            server,
            connection,
            "api/v1/apps/change",
            body,
            StatusCode::ACCEPTED,
            RECORD_LIMIT,
        )
        .await
        {
            Ok(v) => v,
            Err(e) => return Err(change_failure(e, workspace, id)),
        };
        let mut op = ConfigOperation::parse(&bytes, id)
            .map_err(|_| issue(Some(id), Some(workspace), "unknown", None))?;
        loop {
            *known.lock().unwrap() = Some(render(&op));
            match op.value()["status"].as_str() {
                Some("queued" | "running") => {
                    sleep(Duration::from_millis(200)).await;
                    if Instant::now() >= deadline {
                        return Err(issue(
                            Some(id),
                            Some(workspace),
                            "pending",
                            Some(json!({"operation":render(&op)})),
                        ));
                    }
                    op = lookup(server, connection, id).await.map_err(|mut e| {
                        e.phase = "pending";
                        e.operation = Some(id);
                        e.workspace = Some(workspace);
                        e.result = Some(json!({"operation":render(&op)}));
                        e
                    })?;
                }
                Some("succeeded") => {
                    let Some(completion) = op.project_completion() else {
                        return Err(issue(
                            Some(id),
                            Some(workspace),
                            "partial",
                            Some(json!({"operation":render(&op)})),
                        ));
                    };
                    let latest = state(server).await.map_err(|_| {
                        issue(
                            Some(id),
                            Some(workspace),
                            "partial",
                            Some(json!({"operation":render(&op)})),
                        )
                    })?;
                    let actual = current(&latest, workspace).ok();
                    if actual != Some(desired.clone()) {
                        return Err(issue(
                            Some(id),
                            Some(workspace),
                            "partial",
                            Some(json!({"operation":render(&op),"observed":latest})),
                        ));
                    }
                    return Ok(
                        json!({"workspace_id":workspace,"project_dir":desired,"changed":completion.updated,"operation_id":id,"operation":render(&op)}),
                    );
                }
                Some("rejected") => {
                    return Err(issue(
                        Some(id),
                        Some(workspace),
                        "rejected",
                        Some(json!({"operation":render(&op)})),
                    ));
                }
                _ => {
                    return Err(issue(
                        Some(id),
                        Some(workspace),
                        "unknown",
                        Some(json!({"operation":render(&op)})),
                    ));
                }
            }
        }
    };
    tokio::select! {
        biased;
        _ = ws.wait_closed_observe(&mut observe) => {},
        result = timeout_at(deadline, work) => if let Ok(result) = result { return result; },
    }
    let id = *operation.lock().unwrap();
    let journal = known.lock().unwrap().clone();
    let state = observed.lock().unwrap().clone();
    let phase = if !sent.load(std::sync::atomic::Ordering::SeqCst) {
        "not_sent"
    } else if journal.as_ref().is_some_and(|v| v["status"] == "succeeded") {
        "partial"
    } else if journal.is_some() {
        "pending"
    } else {
        "unknown"
    };
    Err(issue(
        id,
        Some(workspace),
        phase,
        if journal.is_some() || state.is_some() {
            Some(json!({"operation":journal,"observed":state}))
        } else {
            None
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::super::tests::http_fixture;
    use super::*;

    #[tokio::test]
    async fn change_auth_response_preserves_operation_and_workspace() {
        let workspace = Id::parse("11111111-1111-4111-8111-111111111111").unwrap();
        let id = Id::parse("22222222-2222-4222-8222-222222222222").unwrap();
        for (status, body, phase, exit) in [
            (
                403,
                r#"{"error":{"code":"origin_or_host_rejected"}}"#,
                "rejected",
                3,
            ),
            (403, r#"{"error":{"code":"other"}}"#, "unknown", 1),
            (
                401,
                r#"{"error":{"code":"authentication_required","code":"other"}}"#,
                "unknown",
                1,
            ),
        ] {
            let server = http_fixture(status, body, 1);
            let e = post(
                &server,
                workspace.as_uuid(),
                "api/v1/apps/change",
                json!({"operation_id":id}),
                StatusCode::ACCEPTED,
                RECORD_LIMIT,
            )
            .await
            .err()
            .unwrap();
            let e = change_failure(e, workspace, id);
            assert_eq!(e.phase, phase);
            assert_eq!(e.failure.code, exit);
            assert_eq!(e.workspace, Some(workspace));
            assert_eq!(e.operation, Some(id));
        }
    }
}
