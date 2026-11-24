//! Read the actual local agent and its current reported conversation for a fork.
use super::Shared;
use crate::{
    auth::Secret,
    runtime::{
        agents::{self, Failure},
        panes::BindingScope,
    },
};
use serde::Serialize;
use sodashitsu_agent_observation::{Kind, Request};
use sodashitsu_protocol::agent_report::{Engine, ReportedEngine, State};
use std::{path::Path, time::Instant};
use tokio::sync::Semaphore;
use uuid::Uuid;

static DIRECTORY_SLOTS: Semaphore = Semaphore::const_new(4);

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum Preview {
    Available { session_head: String },
    Unavailable { reason: Reason },
}

impl Preview {
    pub(super) fn requires_foreground(&self) -> bool {
        matches!(self, Self::Available { .. })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Reason {
    NoSessionId,
    WrongEngine,
    BadSessionId,
    NoAgent,
    ReportedAgentChanged,
    UnsupportedShell,
    WorkingDirectoryUnavailable,
}

pub(super) async fn preview(
    shared: &Shared,
    secret: Secret,
    request: Request,
    deadline: Instant,
) -> agents::Result<(BindingScope, Preview)> {
    let caller = shared.agents.caller(secret)?;
    let target = shared.agents.bind(caller, request)?;
    let scope = shared.panes.binding_scope(target.clone()).await?;
    let reported = scope.check_report()?;
    let preview = match reported_session(reported) {
        Err(reason) => Preview::Unavailable { reason },
        Ok(session) => {
            let document = shared.panes.current().map_err(agents::runtime)?;
            scope.check_snapshot(&document)?;
            let shell = document
                .snapshot()
                .workspaces
                .iter()
                .find(|workspace| workspace.id == request.workspace_id())
                .and_then(|workspace| {
                    workspace
                        .tabs
                        .iter()
                        .flat_map(|tab| &tab.panes)
                        .find(|pane| pane.id == request.pane_id())
                })
                .and_then(|pane| pane.content.terminal())
                .map(|(_, shell)| shell)
                .ok_or(Failure::Changed)?;
            if !supported_shell(shell) {
                Preview::Unavailable {
                    reason: Reason::UnsupportedShell,
                }
            } else {
                let admitted = shared.agents.admit(target)?;
                let observed = shared.panes.observe_agent(admitted).await?;
                match observed.agent().map(|agent| agent.kind()) {
                    Some(Kind::Claude) => match scope.reported_origin() {
                        Some(origin) => {
                            let permit =
                                DIRECTORY_SLOTS.try_acquire().map_err(|_| Failure::Busy)?;
                            let directory = tokio::task::spawn_blocking(move || {
                                let _permit = permit;
                                origin.directory(deadline)
                            })
                            .await
                            .map_err(|_| Failure::Internal)?;
                            if directory
                                .as_ref()
                                .is_some_and(|path| path.path().to_str().is_some())
                            {
                                Preview::Available {
                                    session_head: session.hyphenated().to_string()[..8].to_owned(),
                                }
                            } else {
                                Preview::Unavailable {
                                    reason: Reason::WorkingDirectoryUnavailable,
                                }
                            }
                        }
                        None => Preview::Unavailable {
                            reason: Reason::ReportedAgentChanged,
                        },
                    },
                    Some(_) => Preview::Unavailable {
                        reason: Reason::WrongEngine,
                    },
                    None => Preview::Unavailable {
                        reason: Reason::NoAgent,
                    },
                }
            }
        }
    };
    scope.check_report()?;
    Ok((scope, preview))
}

fn reported_session(report: &State) -> Result<Uuid, Reason> {
    let State::Reported {
        engine, session, ..
    } = report
    else {
        return Err(Reason::NoSessionId);
    };
    if *engine != ReportedEngine::Core(Engine::Claude) {
        return Err(Reason::WrongEngine);
    }
    let value = session.as_str();
    let session = Uuid::parse_str(value).map_err(|_| Reason::BadSessionId)?;
    if session.is_nil() || !session.hyphenated().to_string().eq_ignore_ascii_case(value) {
        return Err(Reason::BadSessionId);
    }
    Ok(session)
}

fn supported_shell(shell: &str) -> bool {
    matches!(
        Path::new(shell).file_name().and_then(|name| name.to_str()),
        Some("sh" | "bash" | "dash" | "zsh" | "ksh" | "mksh")
    )
}
