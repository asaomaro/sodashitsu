use super::{PaneRun, State};
use crate::runtime::{Error, Result, custom_commands::Service, lifecycle::ConnectionGrant};
use sodashitsu_persist::operation::Outcome;
use sodashitsu_protocol::{
    custom_commands::{Kind, Run},
    terminal_launch::{Cwd, Direction, Intent},
};
use std::{ffi::OsString, path::PathBuf, sync::Arc, time::Duration};

#[derive(Clone)]
pub(super) struct CommandSpawn {
    pub pane: uuid::Uuid,
    pub definition: crate::runtime::custom_commands::Definition,
    pub revision: uuid::Uuid,
    pub service: Arc<Service>,
    pub grant: ConnectionGrant,
    pub source: Option<super::super::BindingRun>,
    pub environment: std::collections::BTreeMap<OsString, OsString>,
    pub geometry: sodashitsu_pty::Geometry,
}
#[derive(Clone, Copy)]
pub(super) struct TransientPane {
    pub run: uuid::Uuid,
    pub origin: uuid::Uuid,
    pub previous_zoom: Option<uuid::Uuid>,
}

impl State {
    pub(super) async fn run_custom_command(
        &mut self,
        request: Run,
        grant: ConnectionGrant,
        service: Arc<Service>,
    ) -> Result<serde_json::Value> {
        if !grant.normal_session()
            || request.revision.is_nil()
            || request.source.pane_id.is_nil()
            || request.source.run_id.is_some_and(|id| id.is_nil())
            || request.source.running && request.source.run_id.is_none()
        {
            return Err(Error::InvalidInput);
        }
        let definition = service.resolve(request.revision, &request.id)?;
        if (definition.kind == Kind::Popup) != request.popup.is_some() {
            return Err(Error::InvalidInput);
        }
        let intent = Intent::SplitPane {
            pane_id: request.source.pane_id,
            direction: Direction::Right,
            ratio: 0.5,
        };
        let target = self.launch_source(&request.source, &intent).await?;
        let document = self.current()?;
        let (workspace, tab) = document
            .snapshot()
            .workspaces
            .iter()
            .find_map(|workspace| {
                workspace
                    .tabs
                    .iter()
                    .find(|tab| {
                        tab.panes
                            .iter()
                            .any(|pane| pane.id == request.source.pane_id)
                    })
                    .map(|tab| (workspace.id, tab.id))
            })
            .ok_or(Error::Conflict)?;
        let defaults = self.launch_defaults.clone();
        let observed = target.clone();
        let operation = self
            .graph_worktrees
            .operations
            .start(Duration::from_secs(2), move |context| {
                let source_cwd = observed.directory(context.deadline()).0;
                let (cwd, _) = super::terminal_launch::resolve_cwd(
                    &Cwd::Follow { source: None },
                    Some(&observed),
                    &defaults,
                    context.deadline(),
                    super::terminal_launch::usable,
                );
                Ok((cwd, source_cwd))
            })
            .map_err(|_| Error::Busy)?;
        let (cwd, source_cwd) = match operation.wait().await {
            Outcome::Finished(Ok(value)) => value,
            _ => return Err(Error::Unavailable),
        };
        let cwd = cwd.ok_or(Error::Unavailable)?;
        self.launch_source(&request.source, &intent).await?;
        if !grant.normal_session() {
            return Err(Error::Unauthorized);
        }
        let admission = service.admission().await;
        service.resolve(request.revision, &request.id)?;
        let source_binding = if request.source.running {
            Some(
                self.slots
                    .get(&request.source.pane_id)
                    .and_then(|slot| slot.handle.as_ref())
                    .ok_or(Error::Conflict)?
                    .binding_run(),
            )
        } else {
            None
        };
        let fake = PaneRun {
            id: request.source.run_id.unwrap_or_else(uuid::Uuid::nil),
            capability: None,
        };
        let mut environment = self.run_environment(
            std::env::vars_os().chain([(OsString::from("TERM"), OsString::from("xterm-256color"))]),
            request.source.pane_id,
            &fake,
        );
        environment.extend([
            (
                "SODA_ACTIVE_WORKSPACE_ID".into(),
                workspace.to_string().into(),
            ),
            ("SODA_ACTIVE_TAB_ID".into(), tab.to_string().into()),
            (
                "SODA_ACTIVE_PANE_ID".into(),
                request.source.pane_id.to_string().into(),
            ),
            ("SODA_ACTIVE_PANE_CWD".into(), source_cwd.into_os_string()),
            ("SODA_COMMAND_ID".into(), definition.id.clone().into()),
        ]);
        let result = match definition.kind {
            Kind::Shell => {
                service
                    .shell(
                        definition,
                        request.revision,
                        PathBuf::from(cwd),
                        environment,
                        grant,
                        source_binding,
                    )
                    .await?;
                Ok(serde_json::json!({"kind":"shell"}))
            }
            Kind::Pane => {
                let document = self.current()?;
                let origin = document
                    .snapshot()
                    .workspaces
                    .iter()
                    .flat_map(|workspace| &workspace.tabs)
                    .find(|candidate| candidate.id == tab)
                    .ok_or(Error::Conflict)?;
                let previous_zoom = origin.zoomed_pane_id;
                let shell = origin
                    .panes
                    .iter()
                    .find(|pane| pane.id == request.source.pane_id)
                    .and_then(|pane| pane.content.terminal())
                    .map(|(_, shell)| shell.to_owned())
                    .ok_or(Error::Conflict)?;
                let cwd_text = cwd.to_str().ok_or(Error::InvalidInput)?.to_owned();
                let change = Self::plan_edit(
                    &document,
                    sodashitsu_domain::Edit::SplitCommandPane {
                        pane_id: request.source.pane_id,
                        cwd: cwd_text,
                        shell,
                    },
                )?;
                let pane = match change.outcome {
                    sodashitsu_domain::EditOutcome::Split { pane_id, .. } => pane_id,
                    _ => return Err(Error::Internal),
                };
                let geometry = self
                    .slots
                    .get(&request.source.pane_id)
                    .and_then(|slot| slot.handle.as_ref())
                    .and_then(|handle| handle.directory_probe().geometry().ok())
                    .unwrap_or_default();
                self.command_spawn = Some(CommandSpawn {
                    pane,
                    definition,
                    revision: request.revision,
                    service: service.clone(),
                    grant: grant.clone(),
                    source: source_binding,
                    environment,
                    geometry,
                });
                self.theme_launch = true;
                let report = self.apply_change_report(document, change).await;
                self.command_spawn = None;
                self.theme_launch = false;
                let outcome = match report.result {
                    Ok(_) => Ok(()),
                    Err(Error::SpawnFailed) if !report.published => return Err(Error::SpawnFailed),
                    Err(_) if !report.published => return Err(Error::OutcomeUnknown),
                    Err(_) => Err(Error::OutcomeUnknown),
                };
                let slot = self.slots.get(&pane).ok_or(Error::OutcomeUnknown)?;
                let run = slot.run_id.ok_or(Error::OutcomeUnknown)?;
                let mut completion = slot
                    .handle
                    .as_ref()
                    .ok_or(Error::OutcomeUnknown)?
                    .completion();
                self.command_panes.insert(
                    pane,
                    TransientPane {
                        run,
                        origin: request.source.pane_id,
                        previous_zoom,
                    },
                );
                if outcome.is_err() {
                    self.command_exits.spawn(async move {
                        let _ = completion.wait_for(Option::is_some).await;
                        (pane, run)
                    });
                    return Err(Error::OutcomeUnknown);
                }
                let finished = completion.borrow().clone();
                if let Some(finished) = finished {
                    self.command_exited(pane, run).await;
                    let removed = self
                        .current()?
                        .snapshot()
                        .workspaces
                        .iter()
                        .flat_map(|w| &w.tabs)
                        .flat_map(|t| &t.panes)
                        .all(|p| p.id != pane);
                    if !removed {
                        return Err(Error::OutcomeUnknown);
                    }
                    return match finished {
                        Ok(exit) if exit.code == Some(0) && exit.signal.is_none() => {
                            Ok(serde_json::json!({"kind":"pane_finished"}))
                        }
                        Ok(_) => Err(Error::SpawnFailed),
                        Err(_) => Err(Error::OutcomeUnknown),
                    };
                }
                self.command_exits.spawn(async move {
                    let _ = completion.wait_for(Option::is_some).await;
                    (pane, run)
                });
                Ok(
                    serde_json::json!({"kind":"pane","workspace_id":workspace,"tab_id":tab,"pane_id":pane,"run_id":run}),
                )
            }
            Kind::Popup => {
                self.run_popup(
                    request.popup.ok_or(Error::InvalidInput)?,
                    definition,
                    request.revision,
                    cwd,
                    environment,
                    grant,
                    source_binding,
                    service.clone(),
                )
                .await
            }
        };
        drop(admission);
        result
    }
    pub(super) fn plan_close_pane(
        &self,
        document: &sodashitsu_domain::SessionDocument,
        pane: uuid::Uuid,
    ) -> Result<sodashitsu_domain::Change> {
        let edit = match self.command_panes.get(&pane) {
            Some(transient)
                if self
                    .slots
                    .get(&pane)
                    .is_some_and(|slot| slot.run_id == Some(transient.run))
                    && document
                        .snapshot()
                        .workspaces
                        .iter()
                        .flat_map(|workspace| &workspace.tabs)
                        .any(|tab| {
                            tab.panes.iter().any(|item| item.id == pane)
                                && tab.panes.iter().any(|item| item.id == transient.origin)
                        }) =>
            {
                sodashitsu_domain::Edit::CloseCommandPane {
                    pane_id: pane,
                    origin: transient.origin,
                    previous_zoom: transient.previous_zoom,
                }
            }
            _ => sodashitsu_domain::Edit::ClosePane { pane_id: pane },
        };
        Self::plan_edit(document, edit)
    }
    pub(super) async fn command_exited(&mut self, pane: uuid::Uuid, run: uuid::Uuid) {
        if !self
            .command_panes
            .get(&pane)
            .is_some_and(|state| state.run == run)
        {
            return;
        }
        let Ok(document) = self.current() else {
            self.command_panes.remove(&pane);
            return;
        };
        if !self
            .slots
            .get(&pane)
            .is_some_and(|slot| slot.run_id == Some(run))
        {
            self.command_panes.remove(&pane);
            return;
        }
        match self.plan_close_pane(&document, pane) {
            Ok(change) => {
                if self
                    .apply_change_report(document, change)
                    .await
                    .result
                    .is_err()
                {
                    self.clients.fault();
                    return;
                }
            }
            Err(_) => {
                self.command_panes.remove(&pane);
                return;
            }
        }
        self.command_panes.remove(&pane);
    }
}
