//! Ordinary authenticated name operations on a current observed run.
use super::super::{Error, Result, agents, caller::CallerGrant, lifecycle::ConnectionGrant};
use super::Hub;
use sodashitsu_agent_observation::{Reply, Request as Observation};
use sodashitsu_protocol::{
    agent_keys::Target,
    agent_names::{ResolveReply, ResolveRequest, SetReply, SetRequest},
    agent_start::Target as StartTarget,
    graph_pane::{NameReason, NameResult},
};
use std::time::{Duration, Instant};

impl Hub {
    async fn named_observe(
        &self,
        caller: CallerGrant,
        request: Observation,
        held: bool,
        deadline: Instant,
    ) -> Result<Reply> {
        loop {
            if Instant::now() >= deadline {
                return Err(Error::Unavailable);
            }
            let target = if held {
                self.agents.bind_held(caller.clone(), request)
            } else {
                self.agents.bind(caller.clone(), request)
            }
            .map_err(super::hub::agent_keys::observation_error)?;
            let result = match self.agents.admit(target) {
                Ok(admission) => self.observe_agent(admission).await,
                Err(error) => Err(error),
            };
            match result {
                Err(agents::Failure::Busy) if Instant::now() + agents::RUN_INTERVAL < deadline => {
                    tokio::time::sleep(agents::RUN_INTERVAL).await
                }
                other => return other.map_err(super::hub::agent_keys::observation_error),
            }
        }
    }

    pub(in crate::runtime) async fn observe_graph_name(
        &self,
        caller: CallerGrant,
        target: StartTarget,
        operation: uuid::Uuid,
        deadline: Instant,
    ) -> NameReason {
        let Ok(request) = Observation::new(target.workspace_id, target.pane_id, target.run_id)
        else {
            return NameReason::Internal;
        };
        while Instant::now() < deadline {
            if !caller.owner_current() {
                return NameReason::Unauthorized;
            }
            if !matches!(
                self.agents.names.graph_start_result(operation, None),
                Some(NameResult::Pending { .. })
            ) {
                break;
            }
            match tokio::time::timeout_at(
                deadline.into(),
                self.named_observe(caller.clone(), request, true, deadline),
            )
            .await
            {
                Ok(Err(Error::Unauthorized)) => return NameReason::Unauthorized,
                Ok(Err(Error::Conflict | Error::NotFound)) => return NameReason::RunChanged,
                Ok(Err(Error::Internal)) => return NameReason::Internal,
                Err(_) => break,
                _ => {}
            }
            if !matches!(
                self.agents.names.graph_start_result(operation, None),
                Some(NameResult::Pending { .. })
            ) {
                break;
            }
            let due = deadline.min(Instant::now() + agents::RUN_INTERVAL);
            tokio::time::sleep_until(due.into()).await;
        }
        NameReason::Unobserved
    }

    pub(in crate::runtime) async fn refresh_graph_names(
        &self,
        caller: CallerGrant,
        deadline: Instant,
    ) {
        self.agents.names.prune_closed();
        for row in self.agents.names.all() {
            if Instant::now() >= deadline {
                break;
            }
            let Ok(snapshot) = self.current() else {
                continue;
            };
            let Some(workspace) = snapshot
                .snapshot()
                .workspaces
                .iter()
                .find(|w| {
                    w.tabs.iter().any(|t| {
                        t.panes
                            .iter()
                            .any(|p| p.id == row.target.pane_id && p.content.terminal().is_some())
                    })
                })
                .map(|w| w.id)
            else {
                continue;
            };
            if row.expires > Instant::now() && workspace == row.target.workspace_id {
                continue;
            }
            let Ok(request) = Observation::new(workspace, row.target.pane_id, row.target.run_id)
            else {
                continue;
            };
            let _ = tokio::time::timeout_at(
                deadline.into(),
                self.named_observe(caller.clone(), request, false, deadline),
            )
            .await;
        }
    }
    pub(in crate::runtime) async fn agent_name_set(
        &self,
        grant: ConnectionGrant,
        caller: CallerGrant,
        request: SetRequest,
    ) -> Result<SetReply> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        grant.check_session(&caller.session())?;
        self.agents.names.prune_closed();
        let target = request.target;
        if let Some(name) = request.name
            && let Some(row) = self.agents.names.candidate(name)
            && (row.target.pane_id != target.pane_id || row.target.run_id != target.run_id)
        {
            let snapshot = self.current()?;
            if let Some(workspace) = snapshot
                .snapshot()
                .workspaces
                .iter()
                .find(|w| {
                    w.tabs.iter().any(|t| {
                        t.panes
                            .iter()
                            .any(|p| p.id == row.target.pane_id && p.content.terminal().is_some())
                    })
                })
                .map(|w| w.id)
                && let Ok(candidate) =
                    Observation::new(workspace, row.target.pane_id, row.target.run_id)
            {
                let _ = self
                    .named_observe(
                        caller.clone(),
                        candidate,
                        false,
                        Instant::now() + Duration::from_secs(2),
                    )
                    .await;
            }
            self.agents.names.prune_closed();
        }
        let observed = Observation::new(target.workspace_id, target.pane_id, target.run_id)
            .map_err(|_| Error::InvalidInput)?;
        let binding = self
            .agents
            .bind(caller.clone(), observed)
            .map_err(super::hub::agent_keys::observation_error)?;
        let binding = self
            .binding_scope(binding)
            .await
            .map_err(super::hub::agent_keys::observation_error)?;
        let deadline = Instant::now() + Duration::from_secs(4);
        let reply = self.named_observe(caller, observed, true, deadline).await?;
        if matches!(
            reply.status(),
            sodashitsu_agent_observation::Status::Unknown
                | sodashitsu_agent_observation::Status::Stale
                | sodashitsu_agent_observation::Status::Unsupported
        ) {
            return Err(Error::Unavailable);
        }
        let agent = reply
            .agent()
            .filter(|a| a.id() == target.agent_id)
            .ok_or(Error::Conflict)?;
        let (proof, _gate) = binding
            .notice_actor(agent.id(), agent.kind())
            .await
            .ok_or(Error::Conflict)?;
        let mut removed = None;
        let changed = binding
            .publish_run(&grant, None, || {
                if Instant::now() >= proof.expires || !proof.current() {
                    return Err(agents::Failure::Changed);
                }
                let result = self.agents.names.set(
                    target,
                    request.name,
                    agent.kind(),
                    proof.foreground(),
                    proof.image.clone(),
                    proof.expires,
                    reply.expires_at(),
                    std::sync::Arc::downgrade(&binding.run().send_gate),
                )?;
                removed = result.1;
                Ok(result.0)
            })
            .map_err(|e| {
                if e == agents::Failure::Busy {
                    Error::NameConflict
                } else {
                    super::hub::agent_keys::observation_error(e)
                }
            })?;
        drop(removed);
        Ok(SetReply {
            target,
            name: request.name,
            changed,
        })
    }
    pub(in crate::runtime) async fn agent_name_resolve(
        &self,
        grant: ConnectionGrant,
        caller: CallerGrant,
        request: ResolveRequest,
    ) -> Result<ResolveReply> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        grant.check_session(&caller.session())?;
        self.agents.names.prune_closed();
        let original = self
            .agents
            .names
            .candidate(request.name)
            .ok_or(Error::NameNotFound)?;
        let target = original.target;
        let snapshot = self.current()?;
        let workspace = snapshot
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| {
                workspace.tabs.iter().any(|tab| {
                    tab.panes
                        .iter()
                        .any(|pane| pane.id == target.pane_id && pane.content.terminal().is_some())
                })
            })
            .map(|workspace| workspace.id)
            .ok_or(Error::Conflict)?;
        let observed = Observation::new(workspace, target.pane_id, target.run_id)
            .map_err(|_| Error::InvalidInput)?;
        let binding = self
            .agents
            .bind(caller.clone(), observed)
            .map_err(super::hub::agent_keys::observation_error)?;
        let binding = self
            .binding_scope(binding)
            .await
            .map_err(super::hub::agent_keys::observation_error)?;
        let reply = self
            .named_observe(
                caller,
                observed,
                false,
                Instant::now() + Duration::from_secs(4),
            )
            .await?;
        if matches!(
            reply.status(),
            sodashitsu_agent_observation::Status::Unknown
                | sodashitsu_agent_observation::Status::Stale
                | sodashitsu_agent_observation::Status::Unsupported
        ) {
            return Err(Error::Unavailable);
        }
        if matches!(
            reply.status(),
            sodashitsu_agent_observation::Status::NotRunning
                | sodashitsu_agent_observation::Status::Unrecognized
        ) {
            return Err(Error::NameNotFound);
        }
        let agent = reply
            .agent()
            .filter(|a| a.name() == Some(request.name))
            .ok_or(Error::Conflict)?;
        let resolved = binding
            .publish_run(&grant, None, || {
                let row = self
                    .agents
                    .names
                    .active(observed)
                    .filter(|r| {
                        r.assignment == original.assignment
                            && r.name == request.name
                            && r.target.agent_id == agent.id()
                    })
                    .ok_or(agents::Failure::Changed)?;
                Ok(row.target)
            })
            .map_err(super::hub::agent_keys::observation_error)?;
        let target = Target::new(
            resolved.workspace_id,
            resolved.pane_id,
            resolved.run_id,
            resolved.agent_id,
        )
        .ok_or(Error::Internal)?;
        Ok(ResolveReply {
            target,
            name: request.name,
        })
    }
}
