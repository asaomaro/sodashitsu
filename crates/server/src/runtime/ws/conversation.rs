//! A live WebSocket reads the current pane conversation or its numeric usage.
use super::*;
use crate::runtime::{
    Error as RuntimeError, agent_summary, agent_usage,
    agents::{self, Failure},
    bridge::realm::{Actor, WeakActor},
    caller::CallerGrant,
    lifecycle::ConnectionGrant,
    panes::{BindingScope, ReportKind, ReportSnapshot},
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
    CodexChildren(sodashitsu_protocol::codex_children::Request, bool),
    Summary(SummaryQuery),
    Source(Uuid, bool),
    ToolsRead(Option<sodashitsu_protocol::session_tools::ReportRef>, bool),
    ToolsChange(
        sodashitsu_protocol::session_tools::ReportRef,
        crate::runtime::session_tools::Change,
    ),
    Catalog(wire_summary::RunnerKind),
}

struct SummaryQuery {
    source: ReadRequest,
    mode: agent_summary::Mode,
    resume: Option<SessionId>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolsParams {
    workspace_id: Uuid,
    pane_id: Uuid,
    run_id: Uuid,
    #[serde(default)]
    source: Option<sodashitsu_protocol::session_tools::ReportRef>,
    #[serde(default)]
    fields: Option<sodashitsu_protocol::session_tools::NoteFields>,
    #[serde(default)]
    previous: Option<crate::runtime::session_tools::Previous>,
}

impl Query {
    fn parse(method: Method, params: Value) -> agents::Result<(PaneRequest, Self)> {
        let query = match method {
            Method::CodexSubagents | Method::ChildHistory => {
                let history = matches!(method, Method::ChildHistory);
                let request = sodashitsu_protocol::codex_children::Request::parse(params, history)
                    .ok_or(Failure::Invalid)?;
                let location =
                    PaneRequest::new(request.workspace_id, request.pane_id, request.run_id)
                        .map_err(|_| Failure::Invalid)?;
                return Ok((location, Self::CodexChildren(request, history)));
            }
            Method::AgentUsage => {
                let location = PaneRequest::parse_value(params).map_err(|_| Failure::Invalid)?;
                return Ok((location, Self::Usage));
            }
            Method::AgentConversationSourceWatch => {
                let source =
                    wire_summary::SourceWatch::parse(params).map_err(|_| Failure::Invalid)?;
                let location = PaneRequest::new(source.workspace_id, source.pane_id, source.run_id)
                    .map_err(|_| Failure::Invalid)?;
                return Ok((location, Self::Source(source.subscription_id, false)));
            }
            Method::AgentSessionToolsWatch => {
                let source =
                    wire_summary::SourceWatch::parse(params).map_err(|_| Failure::Invalid)?;
                let location = PaneRequest::new(source.workspace_id, source.pane_id, source.run_id)
                    .map_err(|_| Failure::Invalid)?;
                return Ok((location, Self::Source(source.subscription_id, true)));
            }
            Method::AgentSessionNotes
            | Method::AgentSessionTodos
            | Method::AgentSessionNoteSave
            | Method::AgentSessionNoteDelete => {
                let object = params.as_object().ok_or(Failure::Invalid)?;
                if object.values().any(Value::is_null) {
                    return Err(Failure::Invalid);
                }
                for key in ["workspace_id", "pane_id", "run_id"] {
                    let raw = object
                        .get(key)
                        .and_then(Value::as_str)
                        .ok_or(Failure::Invalid)?;
                    if sodashitsu_protocol::pane_invocation::parse_id(raw).is_none() {
                        return Err(Failure::Invalid);
                    }
                }
                if let Some(previous) = object.get("previous") {
                    let id = previous
                        .get("id")
                        .and_then(Value::as_str)
                        .ok_or(Failure::Invalid)?;
                    if sodashitsu_protocol::pane_invocation::parse_id(id).is_none() {
                        return Err(Failure::Invalid);
                    }
                    let revision = previous
                        .get("revision")
                        .and_then(Value::as_u64)
                        .ok_or(Failure::Invalid)?;
                    if revision == 0
                        || revision > sodashitsu_protocol::session_tools::MAX_SAFE_INTEGER
                    {
                        return Err(Failure::Invalid);
                    }
                }
                if let Some(source) = object.get("source") {
                    let id = source
                        .get("report_revision")
                        .and_then(Value::as_str)
                        .ok_or(Failure::Invalid)?;
                    if sodashitsu_protocol::pane_invocation::parse_id(id).is_none() {
                        return Err(Failure::Invalid);
                    }
                }
                let parsed: ToolsParams =
                    serde_json::from_value(params).map_err(|_| Failure::Invalid)?;
                let location = PaneRequest::new(parsed.workspace_id, parsed.pane_id, parsed.run_id)
                    .map_err(|_| Failure::Invalid)?;
                if parsed.source.as_ref().is_some_and(|source| !source.valid()) {
                    return Err(Failure::Invalid);
                }
                let query = match method {
                    Method::AgentSessionNotes | Method::AgentSessionTodos
                        if parsed.fields.is_none() && parsed.previous.is_none() =>
                    {
                        Self::ToolsRead(parsed.source, matches!(method, Method::AgentSessionTodos))
                    }
                    Method::AgentSessionNoteSave => Self::ToolsChange(
                        parsed.source.ok_or(Failure::Invalid)?,
                        crate::runtime::session_tools::Change::Save {
                            fields: parsed.fields.ok_or(Failure::Invalid)?,
                            previous: parsed.previous,
                        },
                    ),
                    Method::AgentSessionNoteDelete if parsed.fields.is_none() => Self::ToolsChange(
                        parsed.source.ok_or(Failure::Invalid)?,
                        crate::runtime::session_tools::Change::Delete {
                            previous: parsed.previous.ok_or(Failure::Invalid)?,
                        },
                    ),
                    _ => return Err(Failure::Invalid),
                };
                return Ok((location, query));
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
            Self::Usage
            | Self::CodexChildren(..)
            | Self::Source(..)
            | Self::ToolsRead(..)
            | Self::ToolsChange(..)
            | Self::Catalog(_) => unreachable!(),
        };
        let location = PaneRequest::new(request.workspace_id, request.pane_id, request.run_id)
            .map_err(|_| Failure::Invalid)?;
        Ok((location, query))
    }
}

enum ReadFailure {
    Agent(Failure),
    OutcomeUnknown,
    Code(&'static str),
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
    subscription: Option<(Uuid, bool)>,
    child_selection: Option<Uuid>,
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
    mutation: bool,
    subscription: Option<(Uuid, bool)>,
    child_open: Option<(Uuid, ChildSelection)>,
    child_usage_update: Option<(Uuid, sodashitsu_agent_usage::ChildUsageScan, bool, bool)>,
    provider_update: Option<(
        Uuid,
        agent_usage::provider_children::Selection,
        Option<sodashitsu_agent_usage::ProviderChildUsageScan>,
    )>,
    codex_update: Option<(
        Uuid,
        agent_usage::codex_selected::Selection,
        Option<sodashitsu_agent_usage::CodexChildUsageScan>,
        bool,
    )>,
}

#[derive(Clone)]
struct ChildSelection {
    target: agents::Target,
    scope: BindingScope,
    id: sodashitsu_protocol::subagent_report::Id,
    revision: Uuid,
    expires: Instant,
    usage: Option<ChildUsageState>,
    codex: Option<CodexState>,
    provider: Option<ProviderState>,
    cursor: Option<agent_usage::cursor_children::Selection>,
}
#[derive(Clone)]
struct ProviderState {
    selection: agent_usage::provider_children::Selection,
    scan: sodashitsu_agent_usage::ProviderChildUsageScan,
}
#[derive(Clone)]
struct CodexState {
    selection: agent_usage::codex_selected::Selection,
    scan: sodashitsu_agent_usage::CodexChildUsageScan,
    success_until: Option<Instant>,
}
#[derive(Clone)]
struct ChildUsageState {
    started_at: Option<u64>,
    scan: sodashitsu_agent_usage::ChildUsageScan,
    success_until: Option<Instant>,
}
#[derive(Default)]
pub(super) struct ChildSelections(std::collections::HashMap<Uuid, ChildSelection>);
impl ChildSelections {
    fn expire(&mut self) {
        self.0.retain(|_, entry| {
            entry.expires > Instant::now() && entry.scope.check_report().is_ok()
        });
    }
}

pub(super) fn start_child(
    request: Request,
    pending: &Option<Pending>,
    selections: &mut ChildSelections,
    shared: &Arc<Shared>,
    lease: &ClientLease,
) -> Result<Pending, (u32, Failure)> {
    let id = request.id;
    if id == 0 {
        return Err((id, Failure::Invalid));
    }
    if pending.is_some() {
        return Err((id, Failure::Busy));
    }
    if shared.actor.is_some() {
        return Err((id, Failure::Unauthorized));
    }
    let connection = lease
        .grant(&shared.auth)
        .map_err(|error| (id, agents::runtime(error)))?;
    if !connection.is_normal_for(&shared.clients) {
        return Err((id, Failure::Unauthorized));
    }
    let caller = shared
        .agents
        .caller(lease.secret())
        .map_err(|error| (id, error))?;
    selections.expire();
    let params = request.params.ok_or((id, Failure::Invalid))?;
    let deadline = agent_usage::deadline();
    let mut selection_key = None;
    let task: std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Prepared, ReadFailure>> + Send>,
    > = match request.method {
        Method::ChildTranscriptOpen
        | Method::ChildUsageOpen
        | Method::ChildHistoryTranscriptOpen
        | Method::ChildHistoryUsageOpen => {
            let usage = matches!(
                request.method,
                Method::ChildUsageOpen | Method::ChildHistoryUsageOpen
            );
            let history = matches!(
                request.method,
                Method::ChildHistoryTranscriptOpen | Method::ChildHistoryUsageOpen
            );
            if selections.0.len() >= sodashitsu_protocol::child_transcript::MAX_SELECTIONS {
                return Err((id, Failure::Busy));
            }
            let (input, entry_id) = if history {
                let parsed = sodashitsu_protocol::child_transcript::HistoryOpen::parse(params)
                    .ok_or((id, Failure::Invalid))?;
                (parsed.open, Some(parsed.entry_id))
            } else {
                (
                    sodashitsu_protocol::child_transcript::Open::parse(params)
                        .ok_or((id, Failure::Invalid))?,
                    None,
                )
            };
            let location = PaneRequest::new(input.workspace_id, input.pane_id, input.run_id)
                .map_err(|_| (id, Failure::Invalid))?;
            let shared = shared.clone();
            Box::pin(async move {
                let target = shared.agents.bind(caller, location)?;
                let current = shared
                    .panes
                    .conversation_scope(target.clone(), shared.actor.as_ref())
                    .await?;
                if current.report_revision() != input.report_revision {
                    return Err(Failure::Changed.into());
                }
                if input.birth_witness.is_some()
                    && !matches!(
                        current.check_report()?,
                        State::Reported {
                            engine: ReportedEngine::Grok,
                            ..
                        }
                    )
                {
                    return Err(Failure::Invalid.into());
                }
                if matches!(
                    current.check_report()?,
                    State::Reported {
                        engine: ReportedEngine::Agy
                            | ReportedEngine::Muse
                            | ReportedEngine::Copilot
                            | ReportedEngine::Grok,
                        ..
                    }
                ) {
                    let selection_id = Uuid::new_v4();
                    let (selected, scope) = shared
                        .agent_usage
                        .provider_selected(
                            current,
                            input.agent_id.clone(),
                            None,
                            entry_id,
                            agent_usage::provider_children::Read::Open {
                                usage,
                                birth_witness: input.birth_witness.clone(),
                            },
                            deadline,
                        )
                        .await?;
                    let selection = ChildSelection {
                        target,
                        scope: scope.clone(),
                        id: input.agent_id,
                        revision: input.report_revision,
                        expires: Instant::now() + Duration::from_secs(30 * 60),
                        usage: usage.then(|| ChildUsageState {
                            started_at: None,
                            scan: Default::default(),
                            success_until: None,
                        }),
                        codex: None,
                        provider: Some(ProviderState {
                            selection: selected.selection,
                            scan: Default::default(),
                        }),
                        cursor: None,
                    };
                    let encoded = encode(
                        &json!({"id":id,"result":{"version":1,"selection_id":selection_id}}),
                        1024,
                    )
                    .map_err(|_| Failure::Internal)?;
                    return Ok(Prepared {
                        payload: Payload::Encoded(encoded),
                        scope: Arc::new(scope),
                        subject: publication::Subject::ProviderChild(selected.proof),
                        connection,
                        attachment: None,
                        deadline,
                        mutation: false,
                        subscription: None,
                        child_open: Some((selection_id, selection)),
                        child_usage_update: None,
                        codex_update: None,
                        provider_update: None,
                    });
                }
                if matches!(
                    current.check_report()?,
                    State::Reported {
                        engine: ReportedEngine::Cursor,
                        ..
                    }
                ) {
                    let Some(entry_id) = entry_id else {
                        return Err(Failure::Changed.into());
                    };
                    let selection_id = Uuid::new_v4();
                    let (selected, scope) = shared
                        .agent_usage
                        .cursor_selected(
                            current,
                            input.agent_id.clone(),
                            None,
                            entry_id,
                            agent_usage::cursor_children::Read::Open { usage },
                            deadline,
                        )
                        .await?;
                    let selection = ChildSelection {
                        target,
                        scope: scope.clone(),
                        id: input.agent_id,
                        revision: input.report_revision,
                        expires: Instant::now() + Duration::from_secs(30 * 60),
                        usage: usage.then(|| ChildUsageState {
                            started_at: None,
                            scan: Default::default(),
                            success_until: None,
                        }),
                        codex: None,
                        provider: None,
                        cursor: Some(selected.selection),
                    };
                    let encoded = encode(
                        &json!({"id":id,"result":{"version":1,"selection_id":selection_id}}),
                        1024,
                    )
                    .map_err(|_| Failure::Internal)?;
                    return Ok(Prepared {
                        payload: Payload::Encoded(encoded),
                        scope: Arc::new(scope),
                        subject: publication::Subject::CursorChild(selected.proof),
                        connection,
                        attachment: None,
                        deadline,
                        mutation: false,
                        subscription: None,
                        child_open: Some((selection_id, selection)),
                        child_usage_update: None,
                        codex_update: None,
                        provider_update: None,
                    });
                }
                if sodashitsu_protocol::subagent_report::Id::parse(input.agent_id.as_str())
                    .is_none()
                {
                    return Err(Failure::Invalid.into());
                }
                if matches!(
                    current.check_report()?,
                    State::Reported {
                        engine: ReportedEngine::Core(Engine::Codex),
                        ..
                    }
                ) {
                    let selection_id = Uuid::new_v4();
                    let read = agent_usage::codex_selected::Read::Open;
                    let (selected, scope) = shared
                        .agent_usage
                        .codex_selected(
                            current,
                            input.agent_id.clone(),
                            None,
                            entry_id,
                            false,
                            read,
                            deadline,
                        )
                        .await?;
                    let selection = ChildSelection {
                        target,
                        scope: scope.clone(),
                        id: input.agent_id,
                        revision: input.report_revision,
                        expires: Instant::now() + Duration::from_secs(30 * 60),
                        usage: usage.then(|| ChildUsageState {
                            started_at: None,
                            scan: Default::default(),
                            success_until: None,
                        }),
                        provider: None,
                        codex: Some(CodexState {
                            selection: selected.selection,
                            scan: Default::default(),
                            success_until: None,
                        }),
                        cursor: None,
                    };
                    let encoded = encode(
                        &json!({"id":id,"result":{"version":1,"selection_id":selection_id}}),
                        1024,
                    )
                    .map_err(|_| Failure::Internal)?;
                    return Ok(Prepared {
                        payload: Payload::Encoded(encoded),
                        scope: Arc::new(scope),
                        subject: publication::Subject::CodexChild(selected.proof),
                        connection,
                        attachment: None,
                        deadline,
                        mutation: false,
                        subscription: None,
                        child_open: Some((selection_id, selection)),
                        child_usage_update: None,
                        provider_update: None,
                        codex_update: None,
                    });
                }
                if history {
                    return Err(Failure::NotFound.into());
                }
                let snapshot = shared
                    .panes
                    .read_agent_report(
                        target.clone(),
                        if usage {
                            ReportKind::ChildUsage {
                                id: input.agent_id.clone(),
                                revision: input.report_revision,
                                started_at: None,
                                require_active: true,
                            }
                        } else {
                            ReportKind::Child {
                                id: input.agent_id.clone(),
                                revision: input.report_revision,
                                require_active: true,
                            }
                        },
                    )
                    .await?;
                let (scope, usage_state, subject) = match snapshot {
                    ReportSnapshot::Child(scope, _) if !usage => {
                        (scope, None, publication::Subject::AgentReport)
                    }
                    ReportSnapshot::ChildUsage(scope, started_at, true, proof) if usage => (
                        scope,
                        Some(ChildUsageState {
                            started_at,
                            scan: Default::default(),
                            success_until: None,
                        }),
                        proof.map_or(
                            publication::Subject::AgentReport,
                            publication::Subject::ChildUsage,
                        ),
                    ),
                    _ => return Err(Failure::Internal.into()),
                };
                let selection_id = Uuid::new_v4();
                let selection = ChildSelection {
                    target,
                    scope: scope.clone(),
                    id: input.agent_id,
                    revision: input.report_revision,
                    expires: Instant::now() + Duration::from_secs(30 * 60),
                    usage: usage_state,
                    provider: None,
                    codex: None,
                    cursor: None,
                };
                let encoded = encode(
                    &json!({"id":id,"result":{"version":1,"selection_id":selection_id}}),
                    1024,
                )
                .map_err(|_| Failure::Internal)?;
                Ok(Prepared {
                    payload: Payload::Encoded(encoded),
                    scope: Arc::new(scope),
                    subject,
                    connection,
                    attachment: None,
                    deadline,
                    mutation: false,
                    subscription: None,
                    child_open: Some((selection_id, selection)),
                    child_usage_update: None,
                    provider_update: None,
                    codex_update: None,
                })
            })
        }
        Method::ChildTranscriptRead => {
            let input = sodashitsu_protocol::child_transcript::Read::parse(params)
                .ok_or((id, Failure::Invalid))?;
            let selection = selections
                .0
                .get_mut(&input.selection_id)
                .ok_or((id, Failure::NotFound))?;
            if selection.usage.is_some() {
                return Err((id, Failure::Invalid));
            }
            selection
                .scope
                .check_report()
                .map_err(|error| (id, error))?;
            selection.expires = Instant::now() + Duration::from_secs(30 * 60);
            let selection = selection.clone();
            selection_key = Some(input.selection_id);
            let shared = shared.clone();
            Box::pin(async move {
                if let Some(state) = selection.cursor.clone() {
                    let history = state.history();
                    let (selected, scope) = shared
                        .agent_usage
                        .cursor_selected(
                            selection.scope.clone(),
                            selection.id.clone(),
                            Some(state),
                            history,
                            agent_usage::cursor_children::Read::Transcript {
                                selection: input.selection_id,
                                cursor: input.cursor,
                            },
                            deadline,
                        )
                        .await?;
                    let agent_usage::cursor_children::Payload::Transcript(page) = selected.payload
                    else {
                        return Err(Failure::Internal.into());
                    };
                    let encoded = page
                        .encode(id, input.selection_id, selection.id.as_str(), false)
                        .map_err(|_| Failure::Internal)?;
                    return Ok(Prepared {
                        payload: Payload::Encoded(encoded),
                        scope: Arc::new(scope),
                        subject: publication::Subject::CursorChild(selected.proof),
                        connection,
                        attachment: None,
                        deadline,
                        mutation: false,
                        subscription: None,
                        child_open: None,
                        child_usage_update: None,
                        codex_update: None,
                        provider_update: None,
                    });
                }
                if let Some(state) = selection.provider.clone() {
                    let (selected, scope) = shared
                        .agent_usage
                        .provider_selected(
                            selection.scope.clone(),
                            selection.id.clone(),
                            Some(state.selection),
                            None,
                            agent_usage::provider_children::Read::Transcript {
                                selection: input.selection_id,
                                cursor: input.cursor,
                            },
                            deadline,
                        )
                        .await?;
                    let agent_usage::provider_children::Payload::Transcript(page) =
                        selected.payload
                    else {
                        return Err(Failure::Internal.into());
                    };
                    let encoded = page
                        .encode(id, input.selection_id, selection.id.as_str(), selected.live)
                        .map_err(|_| Failure::Internal)?;
                    return Ok(Prepared {
                        payload: Payload::Encoded(encoded),
                        scope: Arc::new(scope),
                        subject: publication::Subject::ProviderChild(selected.proof),
                        connection,
                        attachment: None,
                        deadline,
                        mutation: false,
                        subscription: None,
                        child_open: None,
                        child_usage_update: None,
                        codex_update: None,
                        provider_update: Some((input.selection_id, selected.selection, None)),
                    });
                }
                if let Some(state) = selection.codex.clone() {
                    let history = match state.selection.relation {
                        agent_usage::codex_selected::Relation::History { entry } => Some(entry),
                        _ => None,
                    };
                    let allowed = state
                        .success_until
                        .is_some_and(|until| until > Instant::now());
                    let (selected, scope) = shared
                        .agent_usage
                        .codex_selected(
                            selection.scope.clone(),
                            selection.id.clone(),
                            Some(state.selection),
                            history,
                            allowed,
                            agent_usage::codex_selected::Read::Transcript {
                                selection_id: input.selection_id,
                                cursor: input.cursor,
                            },
                            deadline,
                        )
                        .await?;
                    let agent_usage::codex_selected::Payload::Transcript(page, observed_state) =
                        selected.payload
                    else {
                        return Err(Failure::Internal.into());
                    };
                    let refresh = page.status == "ok" && selected.live && history.is_none();
                    let encoded = page
                        .encode_state(
                            id,
                            input.selection_id,
                            selection.id.as_str(),
                            observed_state,
                        )
                        .map_err(|_| Failure::Internal)?;
                    let deadline = if !selected.live && history.is_none() {
                        deadline.min(state.success_until.ok_or(Failure::Changed)?)
                    } else {
                        deadline
                    };
                    return Ok(Prepared {
                        payload: Payload::Encoded(encoded),
                        scope: Arc::new(scope),
                        subject: publication::Subject::CodexChild(selected.proof),
                        connection,
                        attachment: None,
                        deadline,
                        mutation: false,
                        subscription: None,
                        child_open: None,
                        child_usage_update: None,
                        provider_update: None,
                        codex_update: Some((input.selection_id, selected.selection, None, refresh)),
                    });
                }
                let snapshot = shared
                    .panes
                    .read_agent_report(
                        selection.target.clone(),
                        ReportKind::Child {
                            id: selection.id.clone(),
                            revision: selection.revision,
                            require_active: false,
                        },
                    )
                    .await?;
                let ReportSnapshot::Child(scope, running) = snapshot else {
                    return Err(Failure::Internal.into());
                };
                let (page, scope) = shared
                    .agent_usage
                    .child_transcript(
                        scope,
                        selection.id.clone(),
                        *input.selection_id.as_bytes(),
                        input.cursor,
                        deadline,
                    )
                    .await?;
                let encoded = page
                    .encode(id, input.selection_id, selection.id.as_str(), running)
                    .map_err(|_| Failure::Internal)?;
                Ok(Prepared {
                    payload: Payload::Encoded(encoded),
                    scope: Arc::new(scope),
                    subject: publication::Subject::AgentReport,
                    connection,
                    attachment: None,
                    deadline,
                    mutation: false,
                    subscription: None,
                    child_open: None,
                    child_usage_update: None,
                    provider_update: None,
                    codex_update: None,
                })
            })
        }
        Method::ChildUsageRead => {
            let selection_id =
                sodashitsu_protocol::child_usage::read(params).ok_or((id, Failure::Invalid))?;
            let selection = selections
                .0
                .get_mut(&selection_id)
                .ok_or((id, Failure::NotFound))?;
            if selection.usage.is_none() {
                return Err((id, Failure::Invalid));
            }
            selection
                .scope
                .check_report()
                .map_err(|error| (id, error))?;
            selection.expires = Instant::now() + Duration::from_secs(30 * 60);
            let mut selection = selection.clone();
            selection_key = Some(selection_id);
            let shared = shared.clone();
            Box::pin(async move {
                if let Some(state) = selection.cursor.clone() {
                    let history = state.history();
                    let (selected, scope) = shared
                        .agent_usage
                        .cursor_selected(
                            selection.scope.clone(),
                            selection.id.clone(),
                            Some(state),
                            history,
                            agent_usage::cursor_children::Read::Usage,
                            deadline,
                        )
                        .await?;
                    let agent_usage::cursor_children::Payload::Usage(usage) = selected.payload
                    else {
                        return Err(Failure::Internal.into());
                    };
                    let reason = usage.is_none().then_some("子の利用状況を取得できません");
                    let encoded = sodashitsu_protocol::child_usage::encode(
                        id,
                        selection_id,
                        selection.id.as_str(),
                        usage.as_ref(),
                        reason,
                        false,
                    )
                    .map_err(|_| Failure::Internal)?;
                    return Ok(Prepared {
                        payload: Payload::Encoded(encoded),
                        scope: Arc::new(scope),
                        subject: publication::Subject::CursorChild(selected.proof),
                        connection,
                        attachment: None,
                        deadline,
                        mutation: false,
                        subscription: None,
                        child_open: None,
                        child_usage_update: None,
                        codex_update: None,
                        provider_update: None,
                    });
                }
                if let Some(state) = selection.provider.clone() {
                    let (selected, scope) = shared
                        .agent_usage
                        .provider_selected(
                            selection.scope.clone(),
                            selection.id.clone(),
                            Some(state.selection),
                            None,
                            agent_usage::provider_children::Read::Usage { scan: state.scan },
                            deadline,
                        )
                        .await?;
                    let agent_usage::provider_children::Payload::Usage(scan, usage) =
                        selected.payload
                    else {
                        return Err(Failure::Internal.into());
                    };
                    let reason = usage.is_none().then_some("子の利用状況を取得できません");
                    let encoded = sodashitsu_protocol::child_usage::encode(
                        id,
                        selection_id,
                        selection.id.as_str(),
                        usage.as_ref(),
                        reason,
                        selected.live,
                    )
                    .map_err(|_| Failure::Internal)?;
                    return Ok(Prepared {
                        payload: Payload::Encoded(encoded),
                        scope: Arc::new(scope),
                        subject: publication::Subject::ProviderChild(selected.proof),
                        connection,
                        attachment: None,
                        deadline,
                        mutation: false,
                        subscription: None,
                        child_open: None,
                        child_usage_update: None,
                        codex_update: None,
                        provider_update: Some((selection_id, selected.selection, Some(scan))),
                    });
                }
                if let Some(state) = selection.codex.clone() {
                    let history = match state.selection.relation {
                        agent_usage::codex_selected::Relation::History { entry } => Some(entry),
                        _ => None,
                    };
                    let allowed = state
                        .success_until
                        .is_some_and(|until| until > Instant::now());
                    let (selected, scope) = shared
                        .agent_usage
                        .codex_selected(
                            selection.scope.clone(),
                            selection.id.clone(),
                            Some(state.selection),
                            history,
                            allowed,
                            agent_usage::codex_selected::Read::Usage { scan: state.scan },
                            deadline,
                        )
                        .await?;
                    let agent_usage::codex_selected::Payload::Usage(scan, mut usage) =
                        selected.payload
                    else {
                        return Err(Failure::Internal.into());
                    };
                    if !selected.live && history.is_none() {
                        if let Some(value) = &mut usage {
                            value.partial = true;
                        }
                    }
                    let refresh = selected.live
                        && usage
                            .as_ref()
                            .is_some_and(|u| u.tokens.is_some() || u.context_tokens.is_some());
                    let reason = if usage.is_none() {
                        Some("子の利用状況を取得できません")
                    } else if !selected.live && history.is_none() {
                        Some("現在の子runは再確認できません")
                    } else {
                        None
                    };
                    let encoded = sodashitsu_protocol::child_usage::encode(
                        id,
                        selection_id,
                        selection.id.as_str(),
                        usage.as_ref(),
                        reason,
                        false,
                    )
                    .map_err(|_| Failure::Internal)?;
                    let deadline = if !selected.live && history.is_none() {
                        deadline.min(state.success_until.ok_or(Failure::Changed)?)
                    } else {
                        deadline
                    };
                    return Ok(Prepared {
                        payload: Payload::Encoded(encoded),
                        scope: Arc::new(scope),
                        subject: publication::Subject::CodexChild(selected.proof),
                        connection,
                        attachment: None,
                        deadline,
                        mutation: false,
                        subscription: None,
                        child_open: None,
                        child_usage_update: None,
                        provider_update: None,
                        codex_update: Some((selection_id, selected.selection, Some(scan), refresh)),
                    });
                }
                let state = selection.usage.take().ok_or(Failure::Invalid)?;
                let kind = || ReportKind::ChildUsage {
                    id: selection.id.clone(),
                    revision: selection.revision,
                    started_at: state.started_at,
                    require_active: false,
                };
                let ReportSnapshot::ChildUsage(scope, started_at, running, _) = shared
                    .panes
                    .read_agent_report(selection.target.clone(), kind())
                    .await?
                else {
                    return Err(Failure::Internal.into());
                };
                let allowed_stopped = state.success_until.is_some_and(|at| at > Instant::now());
                let mut next_scan = state.scan;
                let mut usage = None;
                let mut failed = false;
                if let Some(started_at) = started_at
                    && (running || allowed_stopped)
                {
                    match shared
                        .agent_usage
                        .child_usage(
                            scope,
                            selection.id.clone(),
                            started_at,
                            std::mem::take(&mut next_scan),
                            deadline,
                        )
                        .await
                    {
                        Ok(((next, found), _)) => {
                            next_scan = next;
                            usage = found;
                        }
                        Err(_) => {
                            next_scan = Default::default();
                            failed = true;
                        }
                    }
                }
                let ReportSnapshot::ChildUsage(scope, actual_start, running, proof) = shared
                    .panes
                    .read_agent_report(selection.target.clone(), kind())
                    .await?
                else {
                    return Err(Failure::Internal.into());
                };
                if actual_start != state.started_at {
                    return Err(Failure::Changed.into());
                }
                // Missing bounded start evidence cannot authorize a stopped
                // continuation. An unavailable reply contains no child data.
                let proof =
                    if !running && proof.as_ref().is_some_and(|p| p.publish(|| ()).is_none()) {
                        usage = None;
                        next_scan = Default::default();
                        None
                    } else {
                        proof
                    };
                if !running && (!allowed_stopped || next_scan.replaced()) {
                    usage = None;
                    next_scan = Default::default();
                }
                if !running && let Some(value) = &mut usage {
                    value.partial = true;
                }
                let reason = if usage.is_none() {
                    Some("子の利用状況を取得できません")
                } else if !running {
                    Some("現在の子runは再確認できません")
                } else {
                    None
                };
                let deadline = if !running && usage.is_some() {
                    deadline.min(state.success_until.unwrap_or(deadline))
                } else {
                    deadline
                };
                let refresh_grant = running
                    && usage
                        .as_ref()
                        .is_some_and(|u| u.tokens.is_some() || u.context_tokens.is_some());
                let invalidate_grant = failed || usage.is_none();
                let encoded = sodashitsu_protocol::child_usage::encode(
                    id,
                    selection_id,
                    selection.id.as_str(),
                    usage.as_ref(),
                    reason,
                    running,
                )
                .map_err(|_| Failure::Internal)?;
                let subject = match proof {
                    Some(proof) => publication::Subject::ChildUsage(proof),
                    None => publication::Subject::AgentReport,
                };
                Ok(Prepared {
                    payload: Payload::Encoded(encoded),
                    scope: Arc::new(scope),
                    subject,
                    connection,
                    attachment: None,
                    deadline,
                    mutation: false,
                    subscription: None,
                    child_open: None,
                    provider_update: None,
                    codex_update: None,
                    child_usage_update: Some((
                        selection_id,
                        if failed {
                            Default::default()
                        } else {
                            next_scan
                        },
                        refresh_grant,
                        invalidate_grant,
                    )),
                })
            })
        }
        _ => return Err((id, Failure::Invalid)),
    };
    let (mut send, result) = oneshot::channel();
    tokio::spawn(async move {
        let output = tokio::select! { biased; _ = send.closed() => return, result = tokio::time::timeout_at(deadline.into(), task) => result.unwrap_or(Err(Failure::Cancelled.into())) };
        let _ = send.send(output);
    });
    Ok(Pending {
        id,
        result,
        completed: None,
        generates_summary: false,
        subscription: None,
        child_selection: selection_key,
    })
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
    tools: bool,
}
#[derive(Default)]
pub(super) struct SourceSubscriptions {
    entries: std::collections::HashMap<Uuid, SourceEntry>,
    tasks: tokio::task::JoinSet<Uuid>,
    ready: std::collections::VecDeque<SourceSubscription>,
}
impl SourceSubscriptions {
    fn can_insert(&self, id: Uuid) -> bool {
        self.entries.contains_key(&id)
            || self.ready.iter().any(|event| event.id == id)
            || self.tasks.len() + self.ready.len() < sodashitsu_domain::MAX_PANES + 1
    }

    fn remove(&mut self, id: Uuid) -> bool {
        let before = self.ready.len();
        self.ready.retain(|event| event.id != id);
        if let Some(entry) = self.entries.remove(&id) {
            entry.abort.abort();
            true
        } else {
            before != self.ready.len()
        }
    }

    // A replaced task must leave JoinSet before its successor is spawned. Other
    // completed watches are retained for the normal event-delivery path.
    async fn retire_for_replacement(&mut self, id: Uuid) {
        self.ready.retain(|event| event.id != id);
        let Some(entry) = self.entries.remove(&id) else {
            return;
        };
        let target = entry.task_id;
        entry.abort.abort();
        while let Some(result) = self.tasks.join_next_with_id().await {
            let task_id = match &result {
                Ok((task_id, _)) => *task_id,
                Err(error) => error.id(),
            };
            if task_id == target {
                break;
            }
            self.retain_completion(result);
        }
    }

    fn retain_completion(
        &mut self,
        result: Result<(tokio::task::Id, Uuid), tokio::task::JoinError>,
    ) {
        match result {
            Ok((task_id, id)) => {
                if self
                    .entries
                    .get(&id)
                    .is_some_and(|entry| entry.task_id == task_id)
                {
                    let entry = self.entries.remove(&id).unwrap();
                    self.ready.push_back(SourceSubscription {
                        id,
                        connection: entry.connection,
                    });
                }
            }
            Err(error) => self.entries.retain(|_, entry| entry.task_id != error.id()),
        }
    }
    fn insert(
        &mut self,
        id: Uuid,
        scope: Arc<BindingScope>,
        connection: ConnectionGrant,
        tools: bool,
    ) {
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
                tools,
            },
        );
    }
}

pub(super) fn start(
    request: Request,
    pending: &Option<Pending>,
    shared: &Arc<Shared>,
    lease: &ClientLease,
    sources: &SourceSubscriptions,
) -> Result<Pending, (u32, Failure)> {
    let id = request.id;
    if matches!(
        request.method,
        Method::AgentSessionToolsWatch
            | Method::AgentSessionNotes
            | Method::AgentSessionTodos
            | Method::AgentSessionNoteSave
            | Method::AgentSessionNoteDelete
    ) && shared.actor.is_some()
    {
        return Err((id, Failure::NotFound));
    }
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
    let deadline = if matches!(
        request.method,
        Method::AgentSessionNoteSave | Method::AgentSessionNoteDelete | Method::AgentSessionNotes
    ) {
        Instant::now() + Duration::from_secs(5)
    } else if matches!(request.method, Method::AgentSummaryModels) {
        agent_summary::catalog::deadline()
    } else {
        agent_usage::deadline()
    };
    let params = request.params.ok_or((id, Failure::Invalid))?;
    let (location, query) = Query::parse(request.method, params).map_err(|error| (id, error))?;
    let generates_summary = matches!(&query, Query::Summary(summary) if !matches!(summary.mode, agent_summary::Mode::Cached));
    let subscription = match &query {
        Query::Source(id, tools) => {
            if sources
                .entries
                .get(id)
                .is_some_and(|entry| entry.tools != *tools)
            {
                return Err((request.id, Failure::Invalid));
            }
            if *tools
                && sources
                    .entries
                    .iter()
                    .any(|(other, entry)| entry.tools && other != id)
            {
                return Err((request.id, Failure::Busy));
            }
            Some((*id, *tools))
        }
        _ => None,
    };
    let caller = shared
        .agents
        .caller(lease.secret())
        .map_err(|error| (id, error))?;
    let connection = lease
        .grant(&shared.auth)
        .map_err(|error| (id, agents::runtime(error)))?;
    let verifier = crate::auth::verifier(&lease.secret());
    let shared = shared.clone();
    let (mut send, result) = oneshot::channel();
    tokio::spawn(async move {
        let mutation = matches!(query, Query::ToolsChange(..));
        let long_running = matches!(query, Query::Summary(..) | Query::ToolsChange(..));
        let read = async {
            if let Query::Summary(summary) = query {
                return summarize(shared, caller, connection, location, summary).await;
            }
            let target = shared.agents.bind(caller, location)?;
            let scope = if matches!(query, Query::Usage) {
                shared
                    .panes
                    .usage_scope(target, shared.actor.as_ref())
                    .await?
            } else {
                shared
                    .panes
                    .conversation_scope(target, shared.actor.as_ref())
                    .await?
            };
            let mut subject = if matches!(query, Query::Catalog(_)) {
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
                    subject = publication::Subject::AgentUsage;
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
                Query::CodexChildren(request, history) => {
                    let source = scope.session_tools_source()?;
                    if history
                        && source.as_ref().map(|s| s.report_revision) != request.report_revision
                    {
                        return Err(Failure::Changed.into());
                    }
                    let provider = source.as_ref().is_some_and(|s| {
                        matches!(s.kind.as_str(), "agy" | "muse" | "copilot" | "grok")
                    });
                    let cursor = source.as_ref().is_some_and(|s| s.kind == "cursor");
                    if cursor {
                        if history {
                            let ((view, proof), scope) =
                                shared.agent_usage.cursor_history(scope, deadline).await?;
                            subject = publication::Subject::CursorChild(proof);
                            let (start, end, reset) =
                                sodashitsu_protocol::codex_children::history_range(
                                    view.items.len(),
                                    request.offset,
                                    request.limit,
                                    request.revision,
                                    view.revision,
                                );
                            let result = json!({"version":1,"workspace_id":request.workspace_id,"pane_id":request.pane_id,"run_id":request.run_id,"source":source,"status":"ok","items":&view.items[start..end],"offset":end,"revision":view.revision,"reset":reset,"more":end<view.items.len(),"omitted_before":true,"incomplete":true});
                            (
                                sodashitsu_protocol::codex_children::encode(id, result, true),
                                scope,
                            )
                        } else {
                            let result = json!({"version":1,"workspace_id":request.workspace_id,"pane_id":request.pane_id,"run_id":request.run_id,"source":source,"status":"unavailable","history_available":true,"count":null,"count_basis":null,"agents":[],"list_truncated":false,"count_incomplete":true});
                            (
                                sodashitsu_protocol::codex_children::encode(id, result, false),
                                scope,
                            )
                        }
                    } else if provider {
                        let ((observation, proof), scope) = shared
                            .agent_usage
                            .provider_children(
                                scope,
                                deadline,
                                shared.operator_requests.launch_path(),
                                !history,
                            )
                            .await?;
                        subject = proof.map_or(
                            publication::Subject::AgentReport,
                            publication::Subject::ProviderChild,
                        );
                        let result = if history {
                            let (start, end, reset) = if observation.status == "ok" {
                                sodashitsu_protocol::codex_children::history_range(
                                    observation.items.len(),
                                    request.offset,
                                    request.limit,
                                    request.revision,
                                    observation.revision,
                                )
                            } else {
                                (0, 0, false)
                            };
                            json!({"version":1,"workspace_id":request.workspace_id,"pane_id":request.pane_id,"run_id":request.run_id,"source":source,"status":observation.status,"items":&observation.items[start..end],"offset":end,"revision":observation.revision,"reset":reset,"more":end<observation.items.len(),"omitted_before":observation.status == "ok" && observation.partial,"incomplete":observation.partial})
                        } else {
                            let status =
                                if observation.status == "ok" && observation.count.is_none() {
                                    "unavailable"
                                } else {
                                    observation.status
                                };
                            let count = if status == "ok" {
                                observation.count
                            } else {
                                None
                            };
                            let agents = if status == "ok" {
                                observation.agents.as_slice()
                            } else {
                                &[]
                            };
                            json!({"version":1,"workspace_id":request.workspace_id,"pane_id":request.pane_id,"run_id":request.run_id,"source":source,"status":status,"history_available":true,"count":count,"count_basis":count.map(|_|"alive"),"agents":agents,"list_truncated":count.is_some_and(|n|n>agents.len()),"count_incomplete":count.is_none() || observation.partial})
                        };
                        (
                            sodashitsu_protocol::codex_children::encode(id, result, history),
                            scope,
                        )
                    } else {
                        let codex = source.as_ref().is_some_and(|s| s.kind == "codex");
                        let source = if codex { source } else { None };
                        let (observation, scope) =
                            if source.is_some() && scope.reported_origin().is_some() {
                                let (observed, scope) =
                                    shared.agent_usage.codex_children(scope, deadline).await?;
                                (Some(observed), scope)
                            } else {
                                (None, scope)
                            };
                        let status = observation.as_ref().map_or("unavailable", |o| {
                            if !history && o.status == "ok" && o.count.is_none() {
                                "unavailable"
                            } else {
                                o.status
                            }
                        });
                        let result = if history {
                            let revision = observation.as_ref().and_then(|o| o.revision);
                            let all = observation
                                .as_ref()
                                .map(|o| o.items.as_slice())
                                .unwrap_or(&[]);
                            let (start, end, reset) = if status == "ok" {
                                sodashitsu_protocol::codex_children::history_range(
                                    all.len(),
                                    request.offset,
                                    request.limit,
                                    request.revision,
                                    revision,
                                )
                            } else {
                                (0, 0, false)
                            };
                            let items = &all[start..end];
                            json!({"version":1,"workspace_id":request.workspace_id,"pane_id":request.pane_id,"run_id":request.run_id,"source":source,"status":status,"items":items,"offset":end,"revision":if status == "ok" { revision } else { None },"reset":reset,"more":end < all.len(),"omitted_before":false,"incomplete":true})
                        } else {
                            let count = observation.as_ref().and_then(|o| o.count);
                            let agents = observation
                                .as_ref()
                                .map(|o| o.agents.as_slice())
                                .unwrap_or(&[]);
                            json!({"version":1,"workspace_id":request.workspace_id,"pane_id":request.pane_id,"run_id":request.run_id,"source":source,"status":status,"count":count,"count_basis":count.map(|_| "alive"),"agents":agents,"list_truncated":count.is_some_and(|n| n > agents.len()),"count_incomplete":count.is_none()})
                        };
                        (
                            sodashitsu_protocol::codex_children::encode(id, result, history),
                            scope,
                        )
                    }
                }
                Query::ToolsRead(expected, todos) => {
                    if todos {
                        let source = scope.session_tools_source()?.ok_or(Failure::NotFound)?;
                        if expected.as_ref().is_some_and(|wanted| wanted != &source) {
                            return Err(Failure::Changed.into());
                        }
                        let (content, scope) = shared.agent_usage.todos(scope, deadline).await?;
                        let value = sodashitsu_protocol::session_tools::Todos { source, content };
                        (
                            wire::encode(
                                &json!({"id":id,"result":value}),
                                Limits {
                                    output_bytes:
                                        sodashitsu_protocol::session_tools::TODOS_REPLY_BYTES,
                                    max_nodes: 8192,
                                    ..Limits::default()
                                },
                            ),
                            scope,
                        )
                    } else {
                        let (notes, scope) = shared
                            .session_tools
                            .read(scope, expected, deadline)
                            .await
                            .map_err(tools_failure)?;
                        (
                            wire::encode(
                                &json!({"id":id,"result":notes}),
                                Limits {
                                    output_bytes:
                                        sodashitsu_protocol::session_tools::NOTES_REPLY_BYTES,
                                    max_nodes: 8192,
                                    ..Limits::default()
                                },
                            ),
                            scope,
                        )
                    }
                }
                Query::ToolsChange(source, change) => {
                    let (result, scope) = shared
                        .session_tools
                        .change(
                            scope,
                            source,
                            change,
                            shared.auth.clone().into(),
                            verifier,
                            deadline,
                        )
                        .await
                        .map_err(tools_failure)?;
                    let value = if let Some(saved_id) = result.saved_id {
                        json!({"notes":result.notes.notes,"source":result.notes.source,"saved_id":saved_id})
                    } else {
                        json!(result.notes)
                    };
                    (
                        wire::encode(
                            &json!({"id":id,"result":value}),
                            Limits {
                                output_bytes: sodashitsu_protocol::session_tools::NOTES_REPLY_BYTES,
                                max_nodes: 8192,
                                ..Limits::default()
                            },
                        ),
                        scope,
                    )
                }
                Query::Source(subscription_id, tools) => {
                    let report = if tools {
                        json!(scope.session_tools_source()?)
                    } else {
                        match scope.check_report()? {
                            State::Reported {
                                engine, session, ..
                            } => json!({"kind":engine.as_str(),"session_id":session.as_str()}),
                            _ => Value::Null,
                        }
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
                mutation,
                subscription,
                child_open: None,
                child_usage_update: None,
                provider_update: None,
                codex_update: None,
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
        child_selection: None,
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
        mutation: false,
        subscription: None,
        child_open: None,
        child_usage_update: None,
        provider_update: None,
        codex_update: None,
    })
}

fn summary_issuance(
    published: &agent_summary::Published,
) -> Option<(agent_summary::record::Key, uuid::Uuid)> {
    let record = &published.record;
    let execution = record.execution.as_ref()?;
    Some((
        agent_summary::record::Key {
            engine: record.settings.engine.core()?,
            session: execution.session.clone()?,
        },
        execution.generation?,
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

fn tools_failure(error: crate::runtime::session_tools::Failure) -> ReadFailure {
    use crate::runtime::session_tools::Failure as F;
    match error {
        F::Agent(e) => ReadFailure::Agent(e),
        F::Conflict => ReadFailure::Code("session_note_conflict"),
        F::Limit => ReadFailure::Code("session_note_limit"),
        F::Unreadable => ReadFailure::Code("session_notes_unreadable"),
        F::OutcomeUnknown => ReadFailure::OutcomeUnknown,
    }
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
    children: &mut ChildSelections,
) -> Result<(), ()> {
    let mut prepared = match reply.result {
        Ok(prepared) => prepared,
        Err(ReadFailure::Agent(error)) => {
            return reject(reply.id, error, socket, shared, lease).await;
        }
        Err(ReadFailure::OutcomeUnknown) => {
            return reject_code(reply.id, "outcome_unknown", socket, shared, lease).await;
        }
        Err(ReadFailure::Code(code)) => {
            return reject_code(reply.id, code, socket, shared, lease).await;
        }
    };
    let child_open = prepared.child_open.take();
    let child_usage_update = prepared.child_usage_update.take();
    let codex_update = prepared.codex_update.take();
    let provider_update = prepared.provider_update.take();
    if child_open.is_some() {
        children.expire();
        if children.0.len() >= sodashitsu_protocol::child_transcript::MAX_SELECTIONS {
            return reject(reply.id, Failure::Busy, socket, shared, lease).await;
        }
    }
    let subscription = prepared.subscription.map(|(id, tools)| {
        (
            id,
            prepared.scope.clone(),
            prepared.connection.clone(),
            tools,
        )
    });
    if let Some((id, _, _, _)) = &subscription {
        if !source.can_insert(*id) {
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
                            ReadFailure::Code(code) => code,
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
            if let Some((id, selection)) = child_open {
                children.0.insert(id, selection);
            }
            if let Some((id, scan, refresh, invalidate)) = child_usage_update
                && let Some(state) = children
                    .0
                    .get_mut(&id)
                    .and_then(|entry| entry.usage.as_mut())
            {
                state.scan = scan;
                if invalidate {
                    state.success_until = None;
                }
                if refresh {
                    state.success_until = Some(Instant::now() + Duration::from_secs(30 * 60));
                }
            }
            if let Some((id, selection, scan)) = provider_update
                && let Some(state) = children
                    .0
                    .get_mut(&id)
                    .and_then(|entry| entry.provider.as_mut())
            {
                state.selection = selection;
                if let Some(scan) = scan {
                    state.scan = scan;
                }
            }
            if let Some((id, selection, scan, refresh)) = codex_update
                && let Some(state) = children
                    .0
                    .get_mut(&id)
                    .and_then(|entry| entry.codex.as_mut())
            {
                state.selection = selection;
                if let Some(scan) = scan {
                    state.scan = scan;
                }
                if refresh {
                    state.success_until = Some(Instant::now() + Duration::from_secs(30 * 60));
                }
            }
            if let Some((id, scope, connection, tools)) = subscription {
                source.retire_for_replacement(id).await;
                source.insert(id, scope, connection, tools);
            }
            Ok(())
        }
        Ok(Err(_)) => Err(()),
        Err(_) if prepared.mutation => {
            reject_code(reply.id, "outcome_unknown", socket, shared, lease).await
        }
        Err(error) => reject(reply.id, error, socket, shared, lease).await,
    };
    drop(issuance_guard);
    outcome
}

pub(super) async fn close_child(
    request: Request,
    pending: &mut Option<Pending>,
    selections: &mut ChildSelections,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let id = request.id;
    if shared.actor.is_some() {
        return reject(id, Failure::Unauthorized, socket, shared, lease).await;
    }
    let selection_id = match request
        .params
        .and_then(sodashitsu_protocol::child_transcript::close)
    {
        Some(value) if id != 0 => value,
        _ => return reject(id, Failure::Invalid, socket, shared, lease).await,
    };
    let grant = match lease.grant(&shared.auth) {
        Ok(grant) if grant.is_normal_for(&shared.clients) => grant,
        _ => return reject(id, Failure::Unauthorized, socket, shared, lease).await,
    };
    selections.expire();
    if selections.0.remove(&selection_id).is_none() {
        return reject(id, Failure::NotFound, socket, shared, lease).await;
    }
    if let Some(cancelled) = pending.take_if(|job| job.child_selection == Some(selection_id)) {
        let cancelled_id = cancelled.id;
        drop(cancelled);
        reject(cancelled_id, Failure::Cancelled, socket, shared, lease).await?;
    }
    let encoded = encode(
        &json!({"id":id,"result":{"version":1,"selection_id":selection_id}}),
        1024,
    )?;
    wait_writer(socket, lease).await?;
    publication::queue_connection(
        socket,
        shared,
        grant,
        Instant::now() + Duration::from_secs(3),
        encoded,
    )
    .map_err(|_| ())?
    .map_err(|_| ())?
    .flush(socket, lease)
    .await
}

pub(super) async fn source_changed(source: &mut SourceSubscriptions) -> SourceSubscription {
    loop {
        if let Some(event) = source.ready.pop_front() {
            return event;
        }
        let Some(result) = source.tasks.join_next_with_id().await else {
            return std::future::pending().await;
        };
        source.retain_completion(result);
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
            let cancelled = pending.take_if(|pending| {
                pending
                    .subscription
                    .is_some_and(|(candidate, _)| candidate == id)
            });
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
        child_selection: None,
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

#[cfg(test)]
#[test]
fn session_tools_requests_reject_unknown_fields_nulls_and_invalid_revisions() {
    let workspace = Uuid::new_v4();
    let pane = Uuid::new_v4();
    let run = Uuid::new_v4();
    let report = json!({"kind":"claude", "session_id":Uuid::new_v4().to_string(), "report_revision":Uuid::new_v4()});
    let location = json!({"workspace_id":workspace, "pane_id":pane, "run_id":run});
    assert!(Query::parse(Method::AgentSessionNotes, location.clone()).is_ok());
    let mut bad = location.clone();
    bad["source"] = Value::Null;
    assert!(Query::parse(Method::AgentSessionNotes, bad).is_err());
    let mut bad = location.clone();
    bad["extra"] = json!(true);
    assert!(Query::parse(Method::AgentSessionTodos, bad).is_err());
    let mut bad = location;
    bad["source"] = report;
    bad["previous"] = json!({"id":Uuid::new_v4(), "revision":0});
    assert!(Query::parse(Method::AgentSessionNoteDelete, bad).is_err());
}

#[cfg(test)]
#[tokio::test]
async fn full_source_registry_replaces_the_same_id_without_retaining_aborted_tasks() {
    let fixture = crate::runtime::http::AgentHttpFixture::new().await;
    let shared = &fixture.server.shared;
    let lease = shared
        .clients
        .register(&shared.auth, fixture.secret())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    let mut source = SourceSubscriptions::default();
    let count = sodashitsu_domain::MAX_PANES + 1;
    let mut ids = Vec::new();
    for _ in 0..count {
        let id = Uuid::new_v4();
        let abort = source.tasks.spawn(async move {
            std::future::pending::<()>().await;
            id
        });
        source.entries.insert(
            id,
            SourceEntry {
                task_id: abort.id(),
                abort,
                connection: grant.clone(),
                tools: false,
            },
        );
        ids.push(id);
    }
    let id = ids[0];
    assert!(source.can_insert(id));
    assert!(!source.can_insert(Uuid::new_v4()));
    for _ in 0..(count * 2) {
        source.retire_for_replacement(id).await;
        let abort = source.tasks.spawn(async move {
            std::future::pending::<()>().await;
            id
        });
        source.entries.insert(
            id,
            SourceEntry {
                task_id: abort.id(),
                abort,
                connection: grant.clone(),
                tools: true,
            },
        );
        assert_eq!(source.tasks.len(), count);
        assert!(source.can_insert(id));
        assert!(!source.can_insert(Uuid::new_v4()));
    }
    source.retire_for_replacement(id).await;
    source.ready.push_back(SourceSubscription {
        id,
        connection: grant.clone(),
    });
    assert_eq!(source.tasks.len() + source.ready.len(), count);
    assert!(source.can_insert(id));
    assert!(!source.can_insert(Uuid::new_v4()));
    source.retire_for_replacement(id).await;
    assert!(source.ready.is_empty());
    assert_eq!(source.tasks.len(), count - 1);
    drop(source);
    drop(grant);
    drop(lease);
    fixture.finish().await;
}
