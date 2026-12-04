//! Runtime-only names for owned physical agent observations.
use super::{Failure, Result};
use sodashitsu_agent_observation::{Agent, Kind, Request, Status};
use sodashitsu_protocol::{agent_keys::Target, agent_names::AgentName};
use sodashitsu_pty::{ForegroundStamp, ProcessImage};
use std::{
    sync::{Mutex, Weak},
    time::Instant,
};
use uuid::Uuid;

#[derive(Clone)]
pub(in crate::runtime) struct Named {
    pub assignment: Uuid,
    pub name: AgentName,
    pub target: Target,
    pub kind: Kind,
    pub foreground: ForegroundStamp,
    pub image: ProcessImage,
    pub expires: Instant,
    pub expires_at: u64,
    pub run_gate: Weak<crate::runtime::lifecycle::RunSendGate>,
}
#[derive(Default)]
pub(in crate::runtime) struct Names(Mutex<Vec<Named>>);
impl Names {
    pub fn prune_closed(&self) {
        let snapshot = self.0.lock().map(|rows| rows.clone()).unwrap_or_default();
        let closed: Vec<_> = snapshot
            .iter()
            .filter(|row| {
                row.run_gate
                    .upgrade()
                    .is_none_or(|gate| gate.while_open(|| ()).is_none())
            })
            .map(|row| row.assignment)
            .collect();
        let mut removed = Vec::new();
        if let Ok(mut rows) = self.0.lock() {
            let mut index = 0;
            while index < rows.len() {
                if closed.contains(&rows[index].assignment) {
                    removed.push(rows.swap_remove(index));
                } else {
                    index += 1;
                }
            }
        }
        drop(removed);
    }
    pub fn has_run(&self, request: Request) -> bool {
        self.0.lock().is_ok_and(|rows| {
            rows.iter().any(|row| {
                row.target.run_id == request.run_id() && row.target.pane_id == request.pane_id()
            })
        })
    }
    pub fn all(&self) -> Vec<Named> {
        self.0.lock().map(|rows| rows.clone()).unwrap_or_default()
    }
    pub fn candidate(&self, name: AgentName) -> Option<Named> {
        self.0
            .lock()
            .ok()?
            .iter()
            .find(|row| row.name == name)
            .cloned()
    }
    pub fn active_run(&self, pane: Uuid, run: Uuid) -> Option<Named> {
        let now = Instant::now();
        self.0
            .lock()
            .ok()?
            .iter()
            .find(|row| row.target.pane_id == pane && row.target.run_id == run && now < row.expires)
            .cloned()
    }
    pub fn active(&self, request: Request) -> Option<Named> {
        let now = Instant::now();
        self.0
            .lock()
            .ok()?
            .iter()
            .find(|row| {
                row.target.workspace_id == request.workspace_id()
                    && row.target.pane_id == request.pane_id()
                    && row.target.run_id == request.run_id()
                    && now < row.expires
            })
            .cloned()
    }
    /// Caller holds Source, ordinary grant, and run; returned pin must be dropped outside those guards.
    pub fn set(
        &self,
        target: Target,
        name: Option<AgentName>,
        kind: Kind,
        foreground: ForegroundStamp,
        image: ProcessImage,
        expires: Instant,
        expires_at: u64,
        run_gate: Weak<crate::runtime::lifecycle::RunSendGate>,
    ) -> Result<(bool, Option<Named>)> {
        let mut rows = self.0.lock().map_err(|_| Failure::Internal)?;
        let index = rows
            .iter()
            .position(|r| r.target.pane_id == target.pane_id && r.target.run_id == target.run_id);
        if index.is_some_and(|i| {
            rows[i].target.agent_id != target.agent_id
                || rows[i].kind != kind
                || rows[i].foreground != foreground
                || !rows[i].image.same_image(&image)
        }) {
            return Err(Failure::Changed);
        }
        if let Some(name) = name
            && rows
                .iter()
                .enumerate()
                .any(|(i, r)| Some(i) != index && r.name == name)
        {
            return Err(Failure::Busy);
        }
        if index.is_some_and(|i| Some(rows[i].name) == name) || (index.is_none() && name.is_none())
        {
            return Ok((false, None));
        }
        if index.is_none() && rows.len() >= sodashitsu_domain::MAX_PANES {
            return Err(Failure::Busy);
        }
        let old = index.map(|i| rows.swap_remove(i));
        if let Some(name) = name {
            rows.push(Named {
                assignment: Uuid::new_v4(),
                name,
                target,
                kind,
                foreground,
                image,
                expires,
                expires_at,
                run_gate,
            });
        }
        Ok((true, old))
    }
    /// Apply only a fresh owner-adopted observation. Removed image pins leave with the caller.
    pub fn observe(
        &self,
        request: Request,
        status: Status,
        agent: Option<Agent>,
        proof: Option<(ForegroundStamp, ProcessImage, Instant)>,
        expires_at: u64,
    ) -> (Option<AgentName>, Option<Named>) {
        let Ok(mut rows) = self.0.lock() else {
            return (None, None);
        };
        let Some(index) = rows.iter().position(|r| {
            r.target.pane_id == request.pane_id() && r.target.run_id == request.run_id()
        }) else {
            return (None, None);
        };
        if status == Status::Unrecognized || status == Status::NotRunning {
            return (None, Some(rows.swap_remove(index)));
        }
        let (Some(agent), Some((foreground, image, expires))) = (agent, proof) else {
            rows[index].expires = Instant::now();
            return (None, None);
        };
        if rows[index].kind != agent.kind()
            || rows[index].foreground != foreground
            || !rows[index].image.same_image(&image)
        {
            return (None, Some(rows.swap_remove(index)));
        }
        let row = &mut rows[index];
        row.target.workspace_id = request.workspace_id();
        row.target.agent_id = agent.id();
        row.expires = expires;
        row.expires_at = expires_at;
        (Some(row.name), None)
    }
    pub fn remove_pane_run(&self, pane: Uuid, run: Uuid) -> Option<Named> {
        let mut rows = self.0.lock().ok()?;
        let i = rows
            .iter()
            .position(|r| r.target.pane_id == pane && r.target.run_id == run)?;
        Some(rows.swap_remove(i))
    }
    pub fn remove_run(&self, request: Request) -> Option<Named> {
        let mut rows = self.0.lock().ok()?;
        let i = rows.iter().position(|r| {
            r.target.pane_id == request.pane_id() && r.target.run_id == request.run_id()
        })?;
        Some(rows.swap_remove(i))
    }
}
