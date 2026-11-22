//! A live WebSocket reads the current pane conversation or its numeric usage.
use super::*;
use crate::runtime::{
    Error as RuntimeError, agent_summary, agent_usage,
    agents::{self, Failure},
    bridge::realm::{Actor, WeakActor},
    caller::CallerGrant,
    lifecycle::ConnectionGrant,
    panes::BindingScope,
};
use serde_json::Value;
use sodashitsu_agent_observation::Request as PaneRequest;
use sodashitsu_protocol::{
    agent_conversation::Request as ReadRequest,
    agent_report::SessionId,
    agent_summary as wire_summary,
    json::{self as wire, Limits},
};
use tokio::sync::oneshot;

enum Query {
    Conversation(ReadRequest),
    Usage,
    Summary(SummaryQuery),
}

struct SummaryQuery {
    source: ReadRequest,
    mode: agent_summary::Mode,
    resume: Option<SessionId>,
}

impl Query {
    fn parse(method: Method, params: Value) -> agents::Result<(PaneRequest, Self)> {
        let query = match method {
            Method::AgentUsage => {
                let location = PaneRequest::parse_value(params).map_err(|_| Failure::Invalid)?;
                return Ok((location, Self::Usage));
            }
            Method::AgentSummaryCached => {
                let source = wire_summary::parse_cached(params).map_err(|_| Failure::Invalid)?;
                Self::Summary(SummaryQuery {
                    source,
                    mode: agent_summary::Mode::Cached,
                    resume: None,
                })
            }
            Method::AgentSummary => {
                let parsed =
                    wire_summary::Generation::parse(params).map_err(|_| Failure::Invalid)?;
                let settings = agent_summary::record::Settings {
                    engine: parsed.settings.engine,
                    model: parsed.settings.model,
                    effort: parsed.settings.effort,
                }
                .normalized()
                .map_err(|_| Failure::Invalid)?;
                let mode = if parsed.mode == wire_summary::Mode::Rebuild
                    || parsed.settings.resume.is_some()
                {
                    agent_summary::Mode::Rebuild(settings)
                } else {
                    agent_summary::Mode::Update(settings)
                };
                Self::Summary(SummaryQuery {
                    source: parsed.source,
                    mode,
                    resume: parsed.settings.resume,
                })
            }
            _ => Self::Conversation(ReadRequest::parse(params).map_err(|_| Failure::Invalid)?),
        };
        let request = match &query {
            Self::Conversation(request) => request,
            Self::Summary(summary) => &summary.source,
            Self::Usage => unreachable!(),
        };
        let location = PaneRequest::new(request.workspace_id, request.pane_id, request.run_id)
            .map_err(|_| Failure::Invalid)?;
        Ok((location, query))
    }
}

enum ReadFailure {
    Agent(Failure),
    OutcomeUnknown,
}

impl From<Failure> for ReadFailure {
    fn from(error: Failure) -> Self {
        Self::Agent(error)
    }
}

pub(super) struct Pending {
    id: u32,
    result: oneshot::Receiver<Result<Prepared, ReadFailure>>,
}

struct Prepared {
    encoded: String,
    scope: Arc<BindingScope>,
    subject: publication::Subject,
    connection: ConnectionGrant,
    attachment: Option<WeakActor>,
    deadline: Instant,
}

pub(super) struct Reply {
    id: u32,
    result: Result<Prepared, ReadFailure>,
}

pub(super) fn start(
    request: Request,
    pending: &Option<Pending>,
    shared: &Arc<Shared>,
    lease: &ClientLease,
) -> Result<Pending, (u32, Failure)> {
    let id = request.id;
    if shared
        .actor
        .as_ref()
        .is_some_and(|actor| actor.role() != sodashitsu_machines::control::Role::TerminalClient)
    {
        return Err((id, Failure::NotFound));
    }
    if pending.is_some() {
        return Err((id, Failure::Busy));
    }
    let deadline = agent_usage::deadline();
    let params = request.params.ok_or((id, Failure::Invalid))?;
    let (location, query) = Query::parse(request.method, params).map_err(|error| (id, error))?;
    let caller = shared
        .agents
        .caller(lease.secret())
        .map_err(|error| (id, error))?;
    let connection = lease
        .grant(&shared.auth)
        .map_err(|error| (id, agents::runtime(error)))?;
    let shared = shared.clone();
    let (mut send, result) = oneshot::channel();
    tokio::spawn(async move {
        let long_running = matches!(query, Query::Summary(..));
        let read = async {
            if let Query::Summary(summary) = query {
                return summarize(shared, caller, connection, location, id, summary).await;
            }
            let target = shared.agents.bind(caller, location)?;
            let scope = shared
                .panes
                .conversation_scope(target, shared.actor.as_ref())
                .await?;
            let (encoded, scope) = match query {
                Query::Conversation(request) => {
                    let (page, scope) = shared
                        .agent_usage
                        .conversation(
                            scope,
                            request.engine,
                            request.session_id,
                            request.cursor,
                            deadline,
                        )
                        .await?;
                    (page.encode(id), scope)
                }
                Query::Usage => {
                    let (reading, scope) = shared.agent_usage.read_current(scope, deadline).await?;
                    (
                        reading.encode_reply(
                            id,
                            location.workspace_id(),
                            location.pane_id(),
                            location.run_id(),
                        ),
                        scope,
                    )
                }
                Query::Summary(..) => unreachable!(),
            };
            let encoded = encoded.map_err(|_| Failure::Internal)?;
            Ok(Prepared {
                encoded,
                scope: Arc::new(scope),
                subject: publication::Subject::AgentReport,
                connection,
                attachment: shared.actor.as_ref().map(Actor::downgrade),
                deadline,
            })
        };
        let read = tokio::select! { biased;
            _ = send.closed() => return,
            result = async {
                if long_running {
                    read.await
                } else {
                    tokio::time::timeout_at(deadline.into(), read).await.unwrap_or(Err(Failure::Cancelled.into()))
                }
            } => result,
        };
        let _ = send.send(read);
    });
    Ok(Pending { id, result })
}

async fn summarize(
    shared: Arc<Shared>,
    caller: CallerGrant,
    connection: ConnectionGrant,
    location: PaneRequest,
    id: u32,
    summary: SummaryQuery,
) -> Result<Prepared, ReadFailure> {
    use agent_summary::Plan;
    let SummaryQuery {
        source,
        mode,
        resume,
    } = summary;
    let cached = matches!(mode, agent_summary::Mode::Cached);
    let attachment = shared.actor.as_ref().map(Actor::downgrade);
    let service = shared.agent_summaries.clone();
    let files = shared.files.clone();
    let planned = service
        .prepare_current(
            shared,
            caller,
            connection.clone(),
            location,
            Some((source.engine, source.session_id)),
            mode,
        )
        .await
        .map_err(summary_failure)?;
    let (summary, authority) = match planned {
        Plan::Cached(published) => (
            Some(summary_value(&files, &published).await?),
            published.authority,
        ),
        Plan::Missing(authority) if cached => (None, authority),
        Plan::Generate(input) if !cached => {
            let published = input.execute(resume).await.map_err(summary_failure)?;
            (
                Some(summary_value(&files, &published).await?),
                published.authority,
            )
        }
        _ => return Err(Failure::Internal.into()),
    };
    let result = if cached {
        json!({"summary":summary})
    } else {
        summary.ok_or(Failure::Internal)?
    };
    let encoded = wire::encode(
        &json!({"id":id,"result":result}),
        Limits {
            output_bytes: FRAME_BYTES,
            ..Limits::default()
        },
    )
    .map_err(|_| Failure::Internal)?;
    Ok(Prepared {
        encoded,
        scope: authority.scope().clone(),
        subject: publication::Subject::AgentSummary(authority),
        connection,
        attachment,
        deadline: agent_usage::deadline(),
    })
}

async fn summary_value(
    files: &crate::runtime::storage::StateFiles,
    published: &agent_summary::Published,
) -> Result<Value, ReadFailure> {
    use agent_summary::record::Key;
    let record = &published.record;
    let mut resume = None;
    if let Some(execution) = &record.execution {
        let key = Key {
            engine: record.settings.engine,
            session: execution.session.clone(),
        };
        let issued = files
            .load_summary_sessions()
            .await
            .map_err(summary_failure)?;
        if issued.generation(&key) == Some(execution.generation) {
            resume = Some(execution.session.as_str());
        }
    }
    Ok(json!({
        "source_kind":record.key.engine.as_str(),
        "source_session_id":record.key.session.as_str(),
        "kind":record.settings.engine.as_str(),
        "model":record.settings.model,
        "effort":record.settings.effort,
        "session_id":resume,
        "text":record.text,
        "updated_at_ms":record.execution.as_ref().map_or(0, |execution| execution.created_at),
        "stale":published.stale,
        "partial":record.history_incomplete || published.stale,
    }))
}

fn summary_failure(error: RuntimeError) -> ReadFailure {
    match error {
        RuntimeError::InvalidInput => Failure::Invalid.into(),
        RuntimeError::OutcomeUnknown => ReadFailure::OutcomeUnknown,
        _ => agents::runtime(error).into(),
    }
}

pub(super) async fn next(slot: &mut Option<Pending>) -> Reply {
    if let Some(pending) = slot.as_mut() {
        let id = pending.id;
        let result = (&mut pending.result)
            .await
            .unwrap_or(Err(Failure::Internal.into()));
        slot.take();
        return Reply { id, result };
    }
    std::future::pending().await
}

pub(super) async fn deliver(
    reply: Reply,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let prepared = match reply.result {
        Ok(prepared) => prepared,
        Err(ReadFailure::Agent(error)) => {
            return reject(reply.id, error, socket, shared, lease).await;
        }
        Err(ReadFailure::OutcomeUnknown) => {
            return reject_code(reply.id, "outcome_unknown", socket, shared, lease).await;
        }
    };
    #[cfg(test)]
    shared
        .agent_usage
        .before_publication(prepared.deadline)
        .await;
    wait_writer(socket, lease).await?;
    let authority = publication::Authority {
        subject: prepared.subject,
        scope: prepared.scope,
        connection: prepared.connection,
        actor: prepared.attachment,
        deadline: prepared.deadline,
    };
    match publication::queue(socket, shared, authority, prepared.encoded) {
        Ok(Ok(queued)) => {
            #[cfg(test)]
            shared.agent_usage.before_flush(prepared.deadline).await;
            queued.flush(socket, lease).await
        }
        Ok(Err(_)) => Err(()),
        Err(error) => reject(reply.id, error, socket, shared, lease).await,
    }
}

pub(super) async fn reject(
    id: u32,
    error: Failure,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let code = match error {
        Failure::Unauthorized => "authentication_required",
        Failure::Invalid => "invalid_request",
        Failure::NotFound => "agent_not_found",
        Failure::Changed => "agent_changed",
        Failure::Busy => "capacity",
        Failure::Cancelled => "agent_cancelled",
        Failure::Internal => "unavailable",
    };
    reject_code(id, code, socket, shared, lease).await
}

async fn reject_code(
    id: u32,
    code: &'static str,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    json_send(
        socket,
        shared,
        lease,
        &json!({"id":id,"error":{"code":code}}),
        FRAME_BYTES,
    )
    .await
}
