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
struct Table {
    rows: Vec<Named>,
    starts: Vec<StartReservation>,
}
impl std::ops::Deref for Table {
    type Target = Vec<Named>;
    fn deref(&self) -> &Self::Target {
        &self.rows
    }
}
impl std::ops::DerefMut for Table {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.rows
    }
}
#[derive(Default)]
pub(in crate::runtime) struct Names(Mutex<Table>);
impl Names {
    pub fn prune_closed(&self) {
        let snapshot = self
            .0
            .lock()
            .map(|rows| rows.rows.clone())
            .unwrap_or_default();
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
            }) || rows.starts.iter().any(|r| {
                r.target.pane_id == request.pane_id()
                    && r.target.run_id == request.run_id()
                    && Instant::now() < r.deadline
                    && matches!(r.state, StartState::Reserved | StartState::Awaiting { .. })
            })
        })
    }
    pub fn all(&self) -> Vec<Named> {
        self.0
            .lock()
            .map(|rows| rows.rows.clone())
            .unwrap_or_default()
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
            && (rows
                .iter()
                .enumerate()
                .any(|(i, r)| Some(i) != index && r.name == name)
                || rows.starts.iter().any(|r| {
                    r.name == name
                        && Instant::now() < r.deadline
                        && matches!(r.state, StartState::Reserved | StartState::Awaiting { .. })
                }))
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
    pub fn prune_expired_starts(&self) {
        let now = Instant::now();
        let mut expired = Vec::new();
        if let Ok(mut table) = self.0.lock() {
            let mut i = 0;
            while i < table.starts.len() {
                if table.starts[i].deadline <= now {
                    expired.push(table.starts.swap_remove(i));
                } else {
                    i += 1;
                }
            }
        }
        drop(expired);
    }
    /// Reserve under Source, connection and run guards. No I/O or notifications here.
    pub fn reserve_start(&self, record: &StartReservation) -> Result<()> {
        let mut table = self.0.lock().map_err(|_| Failure::Internal)?;
        let now = Instant::now();
        if now >= record.deadline || table.starts.len() >= sodashitsu_domain::MAX_PANES {
            return Err(Failure::Busy);
        }
        if table.iter().any(|r| r.name == record.name)
            || table.starts.iter().any(|r| {
                now < r.deadline
                    && matches!(r.state, StartState::Reserved | StartState::Awaiting { .. })
                    && (r.name == record.name
                        || (r.target.pane_id == record.target.pane_id
                            && r.target.run_id == record.target.run_id))
            })
        {
            return Err(Failure::Busy);
        }
        table.starts.push(record.clone());
        Ok(())
    }
    pub fn start_candidate(&self, request: Request) -> Option<StartReservation> {
        let table = self.0.lock().ok()?;
        table
            .starts
            .iter()
            .find(|r| {
                r.target.pane_id == request.pane_id()
                    && r.target.run_id == request.run_id()
                    && Instant::now() < r.deadline
                    && matches!(r.state, StartState::Awaiting { .. })
            })
            .cloned()
    }
    pub fn start_exists(&self, id: Uuid) -> bool {
        self.0.lock().is_ok_and(|table| {
            table
                .starts
                .iter()
                .any(|r| r.operation_id == id && Instant::now() < r.deadline)
        })
    }
    pub fn start_status(
        &self,
        id: Uuid,
    ) -> Option<sodashitsu_protocol::agent_start::NameStatusReply> {
        use sodashitsu_protocol::agent_start::{NameStatus, NameStatusReply};
        let table = self.0.lock().ok()?;
        let r = table
            .starts
            .iter()
            .find(|r| r.operation_id == id && Instant::now() < r.deadline)?;
        let status = match r.state {
            StartState::Reserved | StartState::Awaiting { .. } => NameStatus::Pending,
            StartState::Bound { agent_id } => NameStatus::Bound { agent_id },
            StartState::Failed { error } => NameStatus::Failed { error },
        };
        Some(NameStatusReply {
            target: r.target,
            operation_id: id,
            status,
        })
    }
    pub fn start_written(&self, id: Uuid, written_at: Instant) -> bool {
        let Ok(mut table) = self.0.lock() else {
            return false;
        };
        let Some(r) = table.starts.iter_mut().find(|r| r.operation_id == id) else {
            return false;
        };
        if written_at >= r.deadline || !matches!(r.state, StartState::Reserved) {
            return false;
        }
        r.state = StartState::Awaiting { written_at };
        true
    }
    pub fn start_cancel_unwritten(&self, id: Uuid) {
        if let Ok(mut table) = self.0.lock()
            && let Some(r) = table.starts.iter_mut().find(|r| r.operation_id == id)
            && matches!(r.state, StartState::Reserved)
        {
            r.state = StartState::Failed {
                error: sodashitsu_protocol::agent_start::NameFailure::Cancelled,
            };
        }
    }
    pub fn close_start(&self, id: Uuid) {
        let removed = self.0.lock().ok().and_then(|mut table| {
            table
                .starts
                .iter()
                .position(|r| r.operation_id == id)
                .map(|i| table.starts.swap_remove(i))
        });
        drop(removed);
    }
    pub fn bind_start(
        &self,
        id: Uuid,
        captured: Instant,
        request: Request,
        agent: Agent,
        foreground: ForegroundStamp,
        image: ProcessImage,
        expires: Instant,
        expires_at: u64,
    ) -> (Option<AgentName>, Option<Named>) {
        use sodashitsu_protocol::agent_start::NameFailure;
        let Ok(mut table) = self.0.lock() else {
            return (None, None);
        };
        let Some(index) = table.starts.iter().position(|r| r.operation_id == id) else {
            return (None, None);
        };
        let record = &table.starts[index];
        let StartState::Awaiting { written_at } = record.state else {
            return (None, None);
        };
        if captured <= written_at
            || Instant::now() >= record.deadline
            || record.target.pane_id != request.pane_id()
            || record.target.run_id != request.run_id()
        {
            return (None, None);
        }
        if record.target.workspace_id != request.workspace_id() {
            table.starts[index].state = StartState::Failed {
                error: NameFailure::RunChanged,
            };
            return (None, None);
        }
        if agent.id() == id {
            table.starts[index].state = StartState::Failed {
                error: NameFailure::RunChanged,
            };
            return (None, None);
        }
        if record.kind != agent.kind() {
            table.starts[index].state = StartState::Failed {
                error: NameFailure::WrongEngine,
            };
            return (None, None);
        }
        let name = record.name;
        let run_gate = std::sync::Arc::downgrade(&record.run.send_gate);
        let target = match Target::new(
            request.workspace_id(),
            request.pane_id(),
            request.run_id(),
            agent.id(),
        ) {
            Some(v) => v,
            None => return (None, None),
        };
        if table.iter().any(|r| {
            r.name == name
                && (r.target.pane_id != request.pane_id() || r.target.run_id != request.run_id())
        }) {
            return (None, None);
        }
        let old_index = table.iter().position(|r| {
            r.target.pane_id == request.pane_id() && r.target.run_id == request.run_id()
        });
        if old_index.is_none() && table.len() >= sodashitsu_domain::MAX_PANES {
            return (None, None);
        }
        let old = old_index.map(|i| table.swap_remove(i));
        table.push(Named {
            assignment: Uuid::new_v4(),
            name,
            target,
            kind: agent.kind(),
            foreground,
            image,
            expires,
            expires_at,
            run_gate,
        });
        table.starts[index].state = StartState::Bound {
            agent_id: agent.id(),
        };
        (Some(name), old)
    }
    pub fn remove_pane_run(&self, pane: Uuid, run: Uuid) -> Option<Named> {
        let mut rows = self.0.lock().ok()?;
        for record in &mut rows.starts {
            if record.target.pane_id == pane
                && record.target.run_id == run
                && matches!(
                    record.state,
                    StartState::Reserved | StartState::Awaiting { .. }
                )
            {
                record.state = StartState::Failed {
                    error: sodashitsu_protocol::agent_start::NameFailure::RunChanged,
                };
            }
        }
        let i = rows
            .iter()
            .position(|r| r.target.pane_id == pane && r.target.run_id == run)?;
        Some(rows.swap_remove(i))
    }
    pub fn remove_run(&self, request: Request) -> Option<Named> {
        let mut rows = self.0.lock().ok()?;
        for record in &mut rows.starts {
            if record.target.pane_id == request.pane_id()
                && record.target.run_id == request.run_id()
                && matches!(
                    record.state,
                    StartState::Reserved | StartState::Awaiting { .. }
                )
            {
                record.state = StartState::Failed {
                    error: sodashitsu_protocol::agent_start::NameFailure::RunChanged,
                };
            }
        }
        let i = rows.iter().position(|r| {
            r.target.pane_id == request.pane_id() && r.target.run_id == request.run_id()
        })?;
        Some(rows.swap_remove(i))
    }
}

#[derive(Clone)]
pub(in crate::runtime) struct StartReservation {
    pub operation_id: Uuid,
    pub name: AgentName,
    pub target: sodashitsu_protocol::agent_start::Target,
    pub kind: Kind,
    pub deadline: Instant,
    pub grant: crate::runtime::lifecycle::ConnectionGrant,
    pub run: crate::runtime::panes::NameBindingRun,
    pub state: StartState,
}
#[derive(Clone, Copy)]
pub(in crate::runtime) enum StartState {
    Reserved,
    Awaiting {
        written_at: Instant,
    },
    Bound {
        agent_id: Uuid,
    },
    Failed {
        error: sodashitsu_protocol::agent_start::NameFailure,
    },
}
