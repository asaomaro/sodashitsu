//! Local graph projection and relationship settings on the ordinary management socket.
use super::{
    ClientLease, Error, Method, Request, STATE_BYTES, Shared, WebSocket, category, encode,
    json_send, publication, wait_writer,
};
use crate::runtime::{
    lifecycle::ConnectionGrant,
    panes::{GraphSettingsRequest, Operation, graph_history::RESPONSE_LIMIT},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    future::{Future, pending},
    pin::Pin,
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

pub(super) mod runs;

const CAPTURE_TIME: Duration = Duration::from_secs(2);
const UPDATE_TIME: Duration = Duration::from_secs(8);
const SEND_TIME: Duration = Duration::from_secs(3);
pub(super) const LINK_UPDATE_BYTES: usize = 128 * 1024;
// Up to 64 UUIDs and two finite coordinates per row, plus the RPC envelope.
pub(super) const ARRANGEMENT_MOVE_BYTES: usize = 8 * 1024;

type Query = Pin<Box<dyn Future<Output = Result<Value, Error>> + Send>>;

struct ResponseGuard {
    hard: tokio::sync::watch::Receiver<Uuid>,
    catalog: Option<
        Arc<std::sync::Mutex<Option<crate::runtime::machines::metadata::GraphCatalogStamp>>>,
    >,
}
impl ResponseGuard {
    fn current(&self) -> bool {
        matches!(self.hard.has_changed(), Ok(false))
            && self.catalog.as_ref().is_none_or(|slot| {
                slot.lock()
                    .ok()
                    .and_then(|stamp| stamp.as_ref().map(|stamp| stamp.current()))
                    .unwrap_or(false)
            })
    }
}

pub(super) struct Pending {
    id: u32,
    grant: ConnectionGrant,
    query: Query,
    max_bytes: usize,
    guard: Option<ResponseGuard>,
}

pub(super) struct Reply {
    id: u32,
    grant: ConnectionGrant,
    result: Result<Value, Error>,
    max_bytes: usize,
    guard: Option<ResponseGuard>,
}

#[derive(Serialize)]
struct Success {
    id: u32,
    result: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryRequest {
    #[serde(default, deserialize_with = "history_link")]
    link_id: Option<Uuid>,
    #[serde(default = "history_limit")]
    limit: usize,
}

fn history_link<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<Option<Uuid>, D::Error> {
    let id = Uuid::deserialize(decoder)?;
    if id.is_nil() {
        return Err(serde::de::Error::custom("invalid link id"));
    }
    Ok(Some(id))
}

const fn history_limit() -> usize {
    RESPONSE_LIMIT
}

fn history_params(params: Option<Value>) -> Result<HistoryRequest, Error> {
    let Some(params) = params else {
        return Ok(HistoryRequest {
            link_id: None,
            limit: RESPONSE_LIMIT,
        });
    };
    if !params.is_object() {
        return Err(Error::InvalidInput);
    }
    let request: HistoryRequest =
        serde_json::from_value(params).map_err(|_| Error::InvalidInput)?;
    if !(1..=RESPONSE_LIMIT).contains(&request.limit) {
        return Err(Error::InvalidInput);
    }
    Ok(request)
}

fn history_result(id: u32, runs: impl IntoIterator<Item = impl Serialize>) -> Result<Value, Error> {
    const ENVELOPE_BYTES: usize = br#"{"id":,"result":{"runs":[]}}"#.len();
    let mut used = ENVELOPE_BYTES + id.to_string().len();
    let mut accepted = Vec::new();
    for run in runs.into_iter().take(RESPONSE_LIMIT) {
        let value = serde_json::to_value(run).map_err(|_| Error::Internal)?;
        let bytes = serde_json::to_vec(&value)
            .map_err(|_| Error::Internal)?
            .len();
        used += bytes + usize::from(!accepted.is_empty());
        if used > STATE_BYTES {
            break;
        }
        accepted.push(value);
    }
    Ok(Value::Object(serde_json::Map::from_iter([(
        "runs".to_owned(),
        Value::Array(accepted),
    )])))
}

fn graph_pane_error(error: crate::runtime::operator_requests::Failure) -> Error {
    use crate::runtime::operator_requests::Failure;
    match error {
        Failure::Invalid => Error::InvalidInput,
        Failure::Unauthorized => Error::Unauthorized,
        Failure::NotFound => Error::NotFound,
        Failure::Changed => Error::Conflict,
        Failure::Busy => Error::Busy,
        Failure::Cancelled | Failure::Unavailable => Error::Unavailable,
        Failure::Internal => Error::Internal,
    }
}

pub(super) fn start(
    request: Request,
    occupied: bool,
    shared: &Arc<Shared>,
    lease: &ClientLease,
) -> Result<Pending, (u32, Error)> {
    if matches!(
        request.method,
        Method::AgentStatuslineInstall | Method::AgentStatuslineUninstall | Method::AgentHookChange
    ) {
        return start_statusline_mutation(request, shared, lease, occupied);
    }
    let id = request.id;
    if shared.actor.is_some() {
        return Err((id, Error::Unauthorized));
    }
    if occupied {
        return Err((id, Error::Busy));
    }
    let grant = lease.grant(&shared.auth).map_err(|error| (id, error))?;
    let started = Instant::now();
    if matches!(request.method, Method::AgentIntegrationsStatus) {
        if request
            .params
            .as_ref()
            .and_then(Value::as_object)
            .is_none_or(|v| !v.is_empty())
        {
            return Err((id, Error::InvalidInput));
        }
        grant.check().map_err(|_| (id, Error::Unauthorized))?;
        let sources = shared.agent_integrations.sources();
        let operation = shared
            .agent_integrations
            .pool
            .start(CAPTURE_TIME, move |ctx| {
                super::super::agent_integrations::read(ctx, &sources)
            })
            .map_err(|_| (id, Error::Busy))?;
        let query = Box::pin(async move {
            match operation.wait().await {
                sodashitsu_persist::operation::Outcome::Finished(Ok(status)) => {
                    serde_json::to_value(status).map_err(|_| Error::Internal)
                }
                _ => Err(Error::Unavailable),
            }
        });
        return Ok(Pending {
            id,
            grant,
            query,
            max_bytes: sodashitsu_protocol::agent_integrations::REPLY_BYTES,
            guard: None,
        });
    }

    if matches!(
        request.method,
        Method::GraphPaneOptions
            | Method::GraphPaneAdd
            | Method::GraphPaneReceipt
            | Method::GraphPaneContinue
    ) {
        use sodashitsu_protocol::graph_pane::{
            self, AddRequest, ContinueRequest, OptionsRequest, ReceiptRequest,
        };
        let bytes = request
            .params
            .as_ref()
            .and_then(|v| serde_json::to_vec(v).ok())
            .ok_or((id, Error::InvalidInput))?;
        let caller = shared
            .agents
            .caller(lease.secret())
            .map_err(|_| (id, Error::Unauthorized))?;
        let authority = grant.clone();
        let broker = shared.operator_requests.clone();
        let query: Query = match request.method {
            Method::GraphPaneOptions => {
                let params: OptionsRequest =
                    graph_pane::decode(&bytes).ok_or((id, Error::InvalidInput))?;
                Box::pin(async move {
                    serde_json::to_value(
                        broker
                            .graph_options(caller, &authority, params)
                            .await
                            .map_err(graph_pane_error)?,
                    )
                    .map_err(|_| Error::Internal)
                })
            }
            Method::GraphPaneAdd => {
                let params: AddRequest =
                    graph_pane::decode(&bytes).ok_or((id, Error::InvalidInput))?;
                Box::pin(async move {
                    serde_json::to_value(
                        broker
                            .graph_add(caller, &authority, params)
                            .await
                            .map_err(graph_pane_error)?,
                    )
                    .map_err(|_| Error::Internal)
                })
            }
            Method::GraphPaneReceipt => {
                let params: ReceiptRequest =
                    graph_pane::decode(&bytes).ok_or((id, Error::InvalidInput))?;
                Box::pin(async move {
                    serde_json::to_value(
                        broker
                            .graph_receipt(&caller, &authority, params)
                            .map_err(graph_pane_error)?,
                    )
                    .map_err(|_| Error::Internal)
                })
            }
            Method::GraphPaneContinue => {
                let params: ContinueRequest =
                    graph_pane::decode(&bytes).ok_or((id, Error::InvalidInput))?;
                Box::pin(async move {
                    serde_json::to_value(
                        broker
                            .graph_continue(caller, &authority, params)
                            .await
                            .map_err(graph_pane_error)?,
                    )
                    .map_err(|_| Error::Internal)
                })
            }
            _ => unreachable!(),
        };
        return Ok(Pending {
            id,
            grant,
            query,
            max_bytes: graph_pane::MAX_BYTES,
            guard: None,
        });
    }
    if matches!(request.method, Method::GraphHistory) {
        let filter = history_params(request.params).map_err(|error| (id, error))?;
        let panes = shared.panes.clone();
        let authority = grant.clone();
        let query = Box::pin(async move {
            let runs = tokio::time::timeout_at(
                (started + CAPTURE_TIME).into(),
                panes.graph_history(authority, filter.link_id, filter.limit),
            )
            .await
            .unwrap_or(Err(Error::Unavailable))?;
            history_result(id, runs.iter().map(Arc::as_ref))
        });
        return Ok(Pending {
            id,
            grant,
            query,
            max_bytes: STATE_BYTES,
            guard: None,
        });
    }
    if matches!(request.method, Method::GraphRemoteCatalogGet) {
        let observations_only = match request.params.as_ref() {
            None => false,
            Some(value)
                if value.as_object().is_some_and(|object| {
                    object.len() == 1 && object.get("observations_only") == Some(&Value::Bool(true))
                }) =>
            {
                true
            }
            _ => return Err((id, Error::InvalidInput)),
        };
        if !grant.is_normal_for(&shared.clients) {
            return Err((id, Error::Unauthorized));
        }
        let service = shared.machines.get().ok_or((id, Error::Unavailable))?;
        let manager = service.manager.clone();
        let metadata = service.metadata.clone();
        let panes = shared.panes.clone();
        let authority = grant.clone();
        let mut hard = shared.panes.graph_remote_hard();
        let _ = hard.borrow_and_update();
        let stamp = (!observations_only).then(|| Arc::new(std::sync::Mutex::new(None)));
        let output_stamp = stamp.clone();
        let query = Box::pin(async move {
            if observations_only {
                let observations = panes.graph_remote_projection(authority.clone()).await?;
                authority.check()?;
                return Ok(json!({ "observations": observations }));
            }
            let mut snapshot = metadata.graph_catalog(&manager)?;
            let observations = panes.graph_remote_projection(authority.clone()).await?;
            authority.check()?;
            if !snapshot.stamp.current() {
                return Err(Error::Conflict);
            }
            *output_stamp
                .as_ref()
                .ok_or(Error::Internal)?
                .lock()
                .map_err(|_| Error::Internal)? = Some(snapshot.stamp.clone());
            let mut observations: std::collections::BTreeMap<_, _> = observations
                .into_iter()
                .map(|row| ((row.machine_id, row.pane_id), row))
                .collect();
            let mut used = 256usize;
            for row in &mut snapshot.rows {
                for pane in &mut row.panes {
                    if let Some(value) = observations.remove(&(row.machine_id, pane.pane.pane_id))
                        && value.workspace_id == pane.pane.workspace_id
                        && value.tab_id == pane.pane.tab_id
                        && row.identity == Some(value.identity)
                    {
                        pane.agent = Some(value.agent);
                    }
                }
                let size = serde_json::to_vec(&row).map_err(|_| Error::Internal)?.len() + 1;
                if used + size > STATE_BYTES {
                    row.available = false;
                    row.truncated = false;
                    row.panes.clear();
                }
                used += serde_json::to_vec(&row).map_err(|_| Error::Internal)?.len() + 1;
            }
            Ok(json!({ "machines": snapshot.rows }))
        });
        return Ok(Pending {
            id,
            grant,
            query,
            max_bytes: STATE_BYTES,
            guard: Some(ResponseGuard {
                hard,
                catalog: stamp,
            }),
        });
    }
    let (settings, deadline, timeout_error) = match request.method {
        Method::GraphScreenRead if request.params.is_none() => (
            GraphSettingsRequest::Screen,
            started + CAPTURE_TIME,
            Error::Unavailable,
        ),
        Method::GraphLinksGet if request.params.is_none() => (
            GraphSettingsRequest::Links,
            started + CAPTURE_TIME,
            Error::Unavailable,
        ),
        Method::GraphForkOriginsGet if request.params.is_none() => (
            GraphSettingsRequest::ForkOrigins,
            started + CAPTURE_TIME,
            Error::Unavailable,
        ),
        Method::GraphLayoutGet if request.params.is_none() => (
            GraphSettingsRequest::Layout,
            started + CAPTURE_TIME,
            Error::Unavailable,
        ),
        Method::GraphArrangementGet if request.params.is_none() => {
            let deadline = started + UPDATE_TIME;
            (
                GraphSettingsRequest::Arrangement { deadline },
                deadline,
                Error::OutcomeUnknown,
            )
        }
        Method::GraphArrangementMove => {
            let request = request
                .params
                .and_then(|params| serde_json::from_value(params).ok())
                .ok_or((id, Error::InvalidInput))?;
            let deadline = started + UPDATE_TIME;
            (
                GraphSettingsRequest::Move { request, deadline },
                deadline,
                Error::OutcomeUnknown,
            )
        }
        Method::GraphLinksUpdate => {
            let patch = request
                .params
                .and_then(|params| serde_json::from_value(params).ok())
                .ok_or((id, Error::InvalidInput))?;
            let deadline = started + UPDATE_TIME;
            (
                GraphSettingsRequest::Update { patch, deadline },
                deadline,
                Error::OutcomeUnknown,
            )
        }
        _ => return Err((id, Error::InvalidInput)),
    };
    let panes = shared.panes.clone();
    let authority = grant.clone();
    let refresh = matches!(
        request.method,
        Method::GraphScreenRead | Method::GraphArrangementGet | Method::GraphArrangementMove
    );
    let caller = if refresh {
        Some(
            shared
                .agents
                .caller(lease.secret())
                .map_err(|_| (id, Error::Unauthorized))?,
        )
    } else {
        None
    };
    let query = Box::pin(async move {
        if let Some(caller) = caller {
            panes
                .refresh_graph_names(caller, deadline - Duration::from_millis(200))
                .await;
        }
        tokio::time::timeout_at(deadline.into(), panes.graph_settings(authority, settings))
            .await
            .unwrap_or(Err(timeout_error))
    });
    Ok(Pending {
        id,
        grant,
        query,
        max_bytes: STATE_BYTES,
        guard: None,
    })
}

pub(super) async fn next(slot: &mut Option<Pending>) -> Reply {
    let Some(job) = slot.as_mut() else {
        return pending().await;
    };
    let result = job.query.as_mut().await;
    let Pending {
        id,
        grant,
        max_bytes,
        guard,
        ..
    } = slot.take().expect("graph request has just completed");
    Reply {
        id,
        grant,
        result,
        max_bytes,
        guard,
    }
}

pub(super) async fn respond_projection(
    request: Request,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let id = request.id;
    if shared.actor.is_some() {
        return reject(id, Error::Unauthorized, socket, shared, lease).await;
    }
    if request.params.is_some() {
        return reject(id, Error::InvalidInput, socket, shared, lease).await;
    }
    let grant = lease.grant(&shared.auth).map_err(|_| ())?;
    let caller = shared.agents.caller(lease.secret()).map_err(|_| ())?;
    let panes = shared.panes.clone();
    let secret = lease.secret();
    let deadline = Instant::now() + CAPTURE_TIME;
    let query = async {
        panes
            .refresh_graph_names(caller, deadline - Duration::from_millis(200))
            .await;
        panes
            .call(secret, Operation::GraphRead(grant.clone()))
            .await
    };
    let result = tokio::select! { biased;
        _ = lease.cancelled() => return Err(()),
        result = tokio::time::timeout(CAPTURE_TIME, query) => result.unwrap_or(Err(Error::Unavailable)),
    };
    deliver(
        Reply {
            id,
            grant,
            result,
            max_bytes: STATE_BYTES,
            guard: None,
        },
        socket,
        shared,
        lease,
    )
    .await
}

pub(super) async fn deliver(
    reply: Reply,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let Reply {
        id,
        grant,
        result,
        max_bytes,
        guard,
    } = reply;
    let observation = match result {
        Ok(observation) => observation,
        Err(error) => return reject(id, error, socket, shared, lease).await,
    };
    let encoded = encode(
        &Success {
            id,
            result: observation,
        },
        max_bytes,
    )?;
    wait_writer(socket, lease).await?;
    #[cfg(test)]
    shared.ws_output_test.before_graph_write(lease.id()).await;
    if guard.as_ref().is_some_and(|guard| !guard.current()) {
        return reject(id, Error::Conflict, socket, shared, lease).await;
    }
    let queued =
        publication::queue_connection(socket, shared, grant, Instant::now() + SEND_TIME, encoded)
            .map_err(|_| ())?
            .map_err(|_| ())?;
    queued.flush(socket, lease).await
}

pub(super) async fn reject(
    id: u32,
    error: Error,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let code = match error {
        Error::Conflict => "revision_conflict",
        Error::FrameOverlap => "frame_overlap",
        other => category(other),
    };
    let response = json!({"id":id,"error":{"code":code}});
    json_send(socket, shared, lease, &response, 1024).await
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod history_tests {
    use super::*;

    #[test]
    fn graph_history_accepts_bounded_filters_and_rejects_invalid_input() {
        let id = Uuid::from_u128(1);
        for params in [None, Some(json!({}))] {
            let filter = history_params(params).unwrap();
            assert_eq!((filter.link_id, filter.limit), (None, RESPONSE_LIMIT));
        }
        let filter = history_params(Some(json!({ "link_id": id, "limit": 17 }))).unwrap();
        assert_eq!((filter.link_id, filter.limit), (Some(id), 17));
        for params in [
            json!([]),
            json!({"unknown": true}),
            json!({"limit": 0}),
            json!({"limit": RESPONSE_LIMIT + 1}),
            json!({"limit": 1.5}),
            json!({"limit": null}),
            json!({"link_id": null}),
            json!({"link_id": "not-a-uuid"}),
            json!({"link_id": Uuid::nil()}),
        ] {
            assert!(matches!(
                history_params(Some(params)),
                Err(Error::InvalidInput)
            ));
        }
    }

    #[test]
    fn graph_history_returns_the_newest_prefix_that_fits_exact_wire_bytes() {
        let id = 987_654_321;
        let link_id = Uuid::from_u128(1);
        let escaped = "\u{1}".repeat(200);
        let row = |index| {
            json!({
                "link_id": link_id,
                "at_ms": RESPONSE_LIMIT - index,
                "result": "sent",
                "text": &escaped,
            })
        };
        let result = history_result(id, (0..RESPONSE_LIMIT).map(row)).unwrap();
        let count = result["runs"].as_array().unwrap().len();
        assert!((1..RESPONSE_LIMIT).contains(&count));
        assert_eq!(result["runs"][0], row(0));
        assert_eq!(result["runs"][count - 1], row(count - 1));
        assert!(
            encode(
                &Success {
                    id,
                    result: result.clone()
                },
                STATE_BYTES
            )
            .is_ok()
        );
        let mut too_large = result;
        too_large["runs"].as_array_mut().unwrap().push(row(count));
        assert!(
            encode(
                &Success {
                    id,
                    result: too_large
                },
                STATE_BYTES
            )
            .is_err()
        );

        let compact = history_result(
            id,
            (0..=RESPONSE_LIMIT)
                .map(|at_ms| json!({ "link_id": link_id, "at_ms": at_ms, "result": "waiting" })),
        )
        .unwrap();
        assert_eq!(compact["runs"].as_array().unwrap().len(), RESPONSE_LIMIT);
    }
}

// Accepted mutations remain owned by the integration service after WS departure.
fn start_statusline_mutation(
    request: Request,
    shared: &Arc<Shared>,
    lease: &ClientLease,
    occupied: bool,
) -> Result<Pending, (u32, Error)> {
    use super::super::agent_integrations::statusline_workflow::{self, Failure, ResultValue};
    use sodashitsu_protocol::statusline_wrap::{Mutation, MutationOutcome};
    let id = request.id;
    if shared.actor.is_some() {
        return Err((id, Error::Unauthorized));
    }
    if occupied {
        return Err((id, Error::Busy));
    }
    let hook = if matches!(request.method, Method::AgentHookChange) {
        Some(
            serde_json::from_value::<sodashitsu_protocol::agent_integrations::HookChange>(
                request.params.clone().ok_or((id, Error::InvalidInput))?,
            )
            .map_err(|_| (id, Error::InvalidInput))?,
        )
    } else {
        if request
            .params
            .as_ref()
            .and_then(Value::as_object)
            .is_none_or(|v| !v.is_empty())
        {
            return Err((id, Error::InvalidInput));
        }
        None
    };
    let grant = lease.grant(&shared.auth).map_err(|e| (id, e))?;
    if !grant.normal_session() {
        return Err((id, Error::Unauthorized));
    }
    let service = &shared.agent_integrations;
    let paths = service.statusline_paths();
    let claude_path = service.claude_path();
    let codex_path = service.codex_path();
    let copilot_path = service.copilot_path();
    let agy_path = service.agy_path();
    let muse_anchor = service.muse_anchor();
    let grok_path = service.grok_path();
    let cursor_path = service.cursor_path();
    if hook.as_ref().is_some_and(|h| match h.kind {
        sodashitsu_protocol::agent_integrations::HookKind::Claude => claude_path.is_none(),
        sodashitsu_protocol::agent_integrations::HookKind::Codex => codex_path.is_none(),
        sodashitsu_protocol::agent_integrations::HookKind::Copilot => copilot_path.is_none(),
        sodashitsu_protocol::agent_integrations::HookKind::Agy => agy_path.is_none(),
        sodashitsu_protocol::agent_integrations::HookKind::Muse => muse_anchor.is_none(),
        sodashitsu_protocol::agent_integrations::HookKind::Grok => grok_path.is_none(),
        sodashitsu_protocol::agent_integrations::HookKind::Cursor => cursor_path.is_none(),
    }) || hook.is_none() && paths.is_none()
    {
        return Err((id, Error::Unavailable));
    }
    let pool = service.pool.clone();
    let operation_grant = grant.clone();
    let install = matches!(request.method, Method::AgentStatuslineInstall);
    let receipt = service
        .statusline_owner
        .start(async move {
            if let Some(hook) = hook {
                let install = matches!(
                    hook.action,
                    sodashitsu_protocol::agent_integrations::HookAction::Install
                );
                match hook.kind {
                    sodashitsu_protocol::agent_integrations::HookKind::Claude => {
                        super::super::agent_integrations::change_core_hook(
                            pool,
                            claude_path.unwrap(),
                            hook.kind,
                            operation_grant,
                            install,
                        )
                        .await
                    }
                    sodashitsu_protocol::agent_integrations::HookKind::Codex => {
                        super::super::agent_integrations::change_core_hook(
                            pool,
                            codex_path.unwrap(),
                            hook.kind,
                            operation_grant,
                            install,
                        )
                        .await
                    }
                    sodashitsu_protocol::agent_integrations::HookKind::Copilot => {
                        super::super::agent_integrations::change_core_hook(
                            pool,
                            copilot_path.unwrap(),
                            hook.kind,
                            operation_grant,
                            install,
                        )
                        .await
                    }
                    sodashitsu_protocol::agent_integrations::HookKind::Agy => {
                        super::super::agent_integrations::agy_hooks::change(
                            pool,
                            agy_path.unwrap(),
                            operation_grant,
                            install,
                        )
                        .await
                    }
                    sodashitsu_protocol::agent_integrations::HookKind::Muse => {
                        super::super::agent_integrations::muse_hooks::change(
                            pool,
                            muse_anchor.unwrap(),
                            operation_grant,
                            install,
                        )
                        .await
                    }
                    sodashitsu_protocol::agent_integrations::HookKind::Grok => {
                        super::super::agent_integrations::grok_cursor_hooks::change(
                            pool,
                            grok_path.unwrap(),
                            super::super::agent_integrations::grok_cursor_hooks::Provider::Grok,
                            operation_grant,
                            install,
                        )
                        .await
                    }
                    sodashitsu_protocol::agent_integrations::HookKind::Cursor => {
                        super::super::agent_integrations::grok_cursor_hooks::change(
                            pool,
                            cursor_path.unwrap(),
                            super::super::agent_integrations::grok_cursor_hooks::Provider::Cursor,
                            operation_grant,
                            install,
                        )
                        .await
                    }
                }
            } else if install {
                statusline_workflow::install(pool, paths.unwrap(), operation_grant).await
            } else {
                statusline_workflow::uninstall(pool, paths.unwrap(), operation_grant).await
            }
        })
        .map_err(|_| (id, Error::Busy))?;
    let query = Box::pin(async move {
        let result = receipt.await.map_err(|_| Error::Unavailable)?;
        let outcome = match result {
            Ok(ResultValue::Committed) => MutationOutcome::Committed,
            Ok(ResultValue::Unchanged) => MutationOutcome::Unchanged,
            Err(Failure::Partial) => MutationOutcome::Partial,
            Err(Failure::Unknown) => MutationOutcome::OutcomeUnknown,
            Err(Failure::Busy) => return Err(Error::Busy),
            Err(Failure::Invalid) => return Err(Error::InvalidInput),
            Err(Failure::Changed | Failure::Detached) => return Err(Error::Conflict),
        };
        serde_json::to_value(Mutation { outcome }).map_err(|_| Error::Internal)
    });
    Ok(Pending {
        id,
        grant,
        query,
        max_bytes: 2048,
        guard: None,
    })
}
