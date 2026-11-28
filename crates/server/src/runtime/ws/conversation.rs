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
    agent_report::{Engine, ReportedEngine, SessionId, State},
    agent_summary as wire_summary,
    json::{self as wire, Limits},
};
use tokio::sync::oneshot;
use uuid::Uuid;

enum Query {
    Conversation(ReadRequest),
    Usage,
    Summary(SummaryQuery),
    Source(Uuid),
    Catalog(Engine),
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
            Method::AgentConversationSourceWatch => {
                let source =
                    wire_summary::SourceWatch::parse(params).map_err(|_| Failure::Invalid)?;
                let location = PaneRequest::new(source.workspace_id, source.pane_id, source.run_id)
                    .map_err(|_| Failure::Invalid)?;
                return Ok((location, Self::Source(source.subscription_id)));
            }
            Method::AgentSummaryModels => {
                let options =
                    wire_summary::CatalogRequest::parse(params).map_err(|_| Failure::Invalid)?;
                let location =
                    PaneRequest::new(options.workspace_id, options.pane_id, options.run_id)
                        .map_err(|_| Failure::Invalid)?;
                return Ok((location, Self::Catalog(options.engine)));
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
            Self::Usage | Self::Source(_) | Self::Catalog(_) => unreachable!(),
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
    completed: Option<Result<Prepared, ReadFailure>>,
    generates_summary: bool,
    subscription: Option<Uuid>,
}

impl Pending {
    pub(super) fn generates_summary(&self) -> bool {
        self.generates_summary
    }
}

enum Payload {
    Encoded(String),
    Summary {
        value: Value,
        issuance: Option<(agent_summary::record::Key, uuid::Uuid)>,
        cached: bool,
    },
}

struct Prepared {
    payload: Payload,
    scope: Arc<BindingScope>,
    subject: publication::Subject,
    connection: ConnectionGrant,
    attachment: Option<WeakActor>,
    deadline: Instant,
    subscription: Option<Uuid>,
}

pub(super) struct Reply {
    id: u32,
    result: Result<Prepared, ReadFailure>,
}

pub(super) struct SourceSubscription {
    id: Uuid,
    connection: ConnectionGrant,
}
struct SourceEntry {
    task_id: tokio::task::Id,
    abort: tokio::task::AbortHandle,
    connection: ConnectionGrant,
}
#[derive(Default)]
pub(super) struct SourceSubscriptions {
    entries: std::collections::HashMap<Uuid, SourceEntry>,
    tasks: tokio::task::JoinSet<Uuid>,
}
impl SourceSubscriptions {
    fn remove(&mut self, id: Uuid) -> bool {
        if let Some(entry) = self.entries.remove(&id) {
            entry.abort.abort();
            true
        } else {
            false
        }
    }
    fn insert(&mut self, id: Uuid, scope: Arc<BindingScope>, connection: ConnectionGrant) {
        self.remove(id);
        let abort = self.tasks.spawn(async move {
            scope.report_ended().await;
            id
        });
        self.entries.insert(
            id,
            SourceEntry {
                task_id: abort.id(),
                abort,
                connection,
            },
        );
    }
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
    let deadline = if matches!(request.method, Method::AgentSummaryModels) {
        agent_summary::catalog::deadline()
    } else {
        agent_usage::deadline()
    };
    let params = request.params.ok_or((id, Failure::Invalid))?;
    let (location, query) = Query::parse(request.method, params).map_err(|error| (id, error))?;
    let generates_summary = matches!(&query, Query::Summary(summary) if !matches!(summary.mode, agent_summary::Mode::Cached));
    let subscription = match &query {
        Query::Source(id) => Some(*id),
        _ => None,
    };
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
                return summarize(shared, caller, connection, location, summary).await;
            }
            let target = shared.agents.bind(caller, location)?;
            let scope = shared
                .panes
                .conversation_scope(target, shared.actor.as_ref())
                .await?;
            let subject = if matches!(query, Query::Catalog(_)) {
                publication::Subject::Run
            } else {
                publication::Subject::AgentReport
            };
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
                Query::Source(subscription_id) => {
                    let report = match scope.check_report()? {
                        State::Reported {
                            engine: ReportedEngine::Core(engine),
                            session,
                            ..
                        } => json!({"kind":engine.as_str(),"session_id":session.as_str()}),
                        _ => Value::Null,
                    };
                    let encoded = wire::encode(
                        &json!({
                            "id":id,"result":{"subscription_id":subscription_id,"source":report},
                        }),
                        Limits {
                            output_bytes: 1024,
                            ..Limits::default()
                        },
                    );
                    (encoded, scope)
                }
                Query::Catalog(engine) => {
                    let options = shared.agent_summaries.catalog.read(engine).await?;
                    let encoded = wire::encode(
                        &json!({"id":id,"result":options}),
                        Limits {
                            output_bytes: FRAME_BYTES,
                            ..Limits::default()
                        },
                    );
                    (encoded, scope)
                }
                Query::Summary(..) => unreachable!(),
            };
            let encoded = encoded.map_err(|_| Failure::Internal)?;
            Ok(Prepared {
                payload: Payload::Encoded(encoded),
                scope: Arc::new(scope),
                subject,
                connection,
                attachment: shared.actor.as_ref().map(Actor::downgrade),
                deadline,
                subscription,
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
    Ok(Pending {
        id,
        result,
        completed: None,
        generates_summary,
        subscription,
    })
}

async fn summarize(
    shared: Arc<Shared>,
    caller: CallerGrant,
    connection: ConnectionGrant,
    location: PaneRequest,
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
    let (value, issuance, authority) = match planned {
        Plan::Cached(published) => (
            summary_value(&published),
            summary_issuance(&published),
            published.authority,
        ),
        Plan::Missing(authority) if cached => (Value::Null, None, authority),
        Plan::Generate(input) if !cached => {
            let published = input.execute(resume).await.map_err(summary_failure)?;
            (
                summary_value(&published),
                summary_issuance(&published),
                published.authority,
            )
        }
        _ => return Err(Failure::Internal.into()),
    };
    Ok(Prepared {
        payload: Payload::Summary {
            value,
            issuance,
            cached,
        },
        scope: authority.scope().clone(),
        subject: publication::Subject::AgentSummary(authority),
        connection,
        attachment,
        deadline: agent_usage::deadline(),
        subscription: None,
    })
}

fn summary_issuance(
    published: &agent_summary::Published,
) -> Option<(agent_summary::record::Key, uuid::Uuid)> {
    let record = &published.record;
    let execution = record.execution.as_ref()?;
    Some((
        agent_summary::record::Key {
            engine: record.settings.engine,
            session: execution.session.clone(),
        },
        execution.generation,
    ))
}

fn summary_value(published: &agent_summary::Published) -> Value {
    let record = &published.record;
    json!({
        "source_kind":record.key.engine.as_str(),
        "source_session_id":record.key.session.as_str(),
        "kind":record.settings.engine.as_str(),
        "model":record.settings.model,
        "effort":record.settings.effort,
        "session_id":null,
        "text":record.text,
        "updated_at_ms":record.execution.as_ref().map_or(0, |execution| execution.created_at),
        "stale":published.stale,
        "partial":record.history_incomplete || published.stale,
    })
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
        let result = match pending.completed.take() {
            Some(result) => result,
            None => (&mut pending.result)
                .await
                .unwrap_or(Err(Failure::Internal.into())),
        };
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
    source: &mut SourceSubscriptions,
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
    let subscription = prepared
        .subscription
        .map(|id| (id, prepared.scope.clone(), prepared.connection.clone()));
    if subscription.is_some() {
        if source.tasks.len() >= sodashitsu_domain::MAX_PANES + 1 {
            return reject(reply.id, Failure::Busy, socket, shared, lease).await;
        }
    }
    #[cfg(test)]
    shared
        .agent_usage
        .before_publication(prepared.deadline)
        .await;
    wait_writer(socket, lease).await?;
    let mut issuance_guard = None;
    let encoded = match prepared.payload {
        Payload::Encoded(encoded) => encoded,
        Payload::Summary {
            mut value,
            issuance,
            cached,
        } => {
            if let Some((key, generation)) = issuance {
                let current = tokio::select! { biased;
                    _ = lease.cancelled() => return Err(()),
                    current = tokio::time::timeout_at(prepared.deadline.into(),
                        shared.agent_summaries.confirm_issuance(&shared.files, &key, generation)
                    ) => current,
                };
                match current {
                    Ok(Ok(Some(guard))) => {
                        value["session_id"] = json!(key.session.as_str());
                        issuance_guard = Some(guard);
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => {
                        let code = match summary_failure(error) {
                            ReadFailure::Agent(failure) => {
                                return reject(reply.id, failure, socket, shared, lease).await;
                            }
                            ReadFailure::OutcomeUnknown => "outcome_unknown",
                        };
                        return reject_code(reply.id, code, socket, shared, lease).await;
                    }
                    Err(_) => {
                        return reject(reply.id, Failure::Cancelled, socket, shared, lease).await;
                    }
                }
            }
            let result = if cached {
                json!({"summary":value})
            } else {
                value
            };
            match wire::encode(
                &json!({"id":reply.id,"result":result}),
                Limits {
                    output_bytes: FRAME_BYTES,
                    ..Limits::default()
                },
            ) {
                Ok(encoded) => encoded,
                Err(_) => return reject(reply.id, Failure::Internal, socket, shared, lease).await,
            }
        }
    };
    let authority = publication::Authority {
        subject: prepared.subject,
        scope: prepared.scope,
        connection: prepared.connection,
        actor: prepared.attachment,
        deadline: prepared.deadline,
    };
    let outcome = match publication::queue(socket, shared, authority, encoded) {
        Ok(Ok(queued)) => {
            #[cfg(test)]
            shared.agent_usage.before_flush(prepared.deadline).await;
            queued.flush(socket, lease).await?;
            if let Some((id, scope, connection)) = subscription {
                source.insert(id, scope, connection);
            }
            Ok(())
        }
        Ok(Err(_)) => Err(()),
        Err(error) => reject(reply.id, error, socket, shared, lease).await,
    };
    drop(issuance_guard);
    outcome
}

pub(super) async fn source_changed(source: &mut SourceSubscriptions) -> SourceSubscription {
    loop {
        let Some(result) = source.tasks.join_next_with_id().await else {
            return std::future::pending().await;
        };
        match result {
            Ok((task_id, id)) => {
                if source
                    .entries
                    .get(&id)
                    .is_some_and(|entry| entry.task_id == task_id)
                {
                    let entry = source.entries.remove(&id).unwrap();
                    return SourceSubscription {
                        id,
                        connection: entry.connection,
                    };
                }
            }
            Err(error) => {
                let task_id = error.id();
                source.entries.retain(|_, entry| entry.task_id != task_id);
            }
        }
    }
}

pub(super) async fn send_source_changed(
    source: SourceSubscription,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let encoded = encode(
        &json!({"event":"agent_conversation_source_changed","subscription_id":source.id}),
        1024,
    )?;
    wait_writer(socket, lease).await?;
    match publication::queue_connection(
        socket,
        shared,
        source.connection,
        Instant::now() + Duration::from_secs(3),
        encoded,
    ) {
        Ok(Ok(queued)) => queued.flush(socket, lease).await,
        Ok(Err(_)) => Err(()),
        Err(_) => Err(()),
    }
}

pub(super) async fn withdraw(
    request: Request,
    pending: &mut Option<Pending>,
    source: &mut SourceSubscriptions,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let params = request.params.unwrap_or(Value::Null);
    let outcome = match request.method {
        Method::AgentSummaryCancel => wire_summary::cancel_request(params).map(|id| {
            let cancelled = cancel_generation(pending, id);
            (json!({"cancelled":cancelled.is_some()}), cancelled)
        }),
        Method::AgentConversationSourceUnwatch => wire_summary::source_unwatch(params).map(|id| {
            let cancelled = pending.take_if(|pending| pending.subscription == Some(id));
            let removed = source.remove(id);
            (json!({"removed":removed || cancelled.is_some()}), cancelled)
        }),
        _ => unreachable!(),
    };
    let Ok((result, cancelled)) = outcome else {
        return reject(request.id, Failure::Invalid, socket, shared, lease).await;
    };
    if let Some(cancelled) = cancelled {
        let id = cancelled.id;
        drop(cancelled);
        reject(id, Failure::Cancelled, socket, shared, lease).await?;
    }
    json_send(
        socket,
        shared,
        lease,
        &json!({"id":request.id,"result":result}),
        1024,
    )
    .await
}

fn cancel_generation(slot: &mut Option<Pending>, id: u32) -> Option<Pending> {
    let pending = slot
        .as_mut()
        .filter(|pending| pending.generates_summary && pending.id == id)?;
    if pending.completed.is_some() {
        return None;
    }
    // Prevent a future send without discarding a result the worker already sent.
    pending.result.close();
    match pending.result.try_recv() {
        Ok(result) => {
            pending.completed = Some(result);
            None
        }
        Err(_) => slot.take(),
    }
}

#[cfg(test)]
#[tokio::test]
async fn completed_summary_wins_cancel_before_the_socket_reads_the_result() {
    let (send, result) = oneshot::channel();
    let mut pending = Some(Pending {
        id: 41,
        result,
        completed: None,
        generates_summary: true,
        subscription: None,
    });
    assert!(send.send(Err(ReadFailure::OutcomeUnknown)).is_ok());
    assert!(cancel_generation(&mut pending, 41).is_none());
    assert!(cancel_generation(&mut pending, 41).is_none());
    let reply = next(&mut pending).await;
    assert_eq!(reply.id, 41);
    assert!(matches!(reply.result, Err(ReadFailure::OutcomeUnknown)));
    assert!(pending.is_none());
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
