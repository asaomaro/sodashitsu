//! Runtime-only names for owned physical agent observations.
use super::{Failure, Result};
use sodashitsu_agent_observation::{Agent, Kind, Request, Status};
use sodashitsu_protocol::{
    agent_keys::Target,
    agent_kind::AgentKind,
    agent_names::AgentName,
    agent_start::{NameFailure, Target as StartTarget},
    graph_pane::{NameReason, NameResult},
};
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
impl Table {
    fn start_conflicts(&self, name: AgentName, target: StartTarget, now: Instant) -> bool {
        self.iter().any(|row| row.name == name)
            || self.starts.iter().any(|record| {
                record.occupies(now)
                    && (record.name == name
                        || (record.target.pane_id == target.pane_id
                            && record.target.run_id == target.run_id))
            })
    }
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
                    && r.occupies(Instant::now())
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
    /// A presentation-only scalar for an independently fresh display observation.
    /// This does not extend the input proof or authorize a name resolution. The
    /// caller must already have verified the current run, membership and observed
    /// instance; a changed instance or workspace needs the ordinary rebind path.
    pub fn display_name(&self, target: Target, kind: Kind) -> Option<AgentName> {
        self.0
            .lock()
            .ok()?
            .iter()
            .find(|row| row.target == target && row.kind == kind)
            .map(|row| row.name)
    }
    /// Caller already holds Source, connection, run, report and actor gates.
    /// Keep the assignment stable through the short nonblocking PTY write.
    pub(in crate::runtime) fn with_assigned<T>(
        &self,
        target: Target,
        kind: Kind,
        name: AgentName,
        effect: impl FnOnce() -> T,
    ) -> Option<T> {
        let rows = self.0.lock().ok()?;
        rows.iter()
            .any(|row| row.target == target && row.kind == kind && row.name == name)
            .then(effect)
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
                || rows
                    .starts
                    .iter()
                    .any(|r| r.name == name && r.occupies(Instant::now())))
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
                if table.starts[i].deadline <= now
                    && matches!(table.starts[i].grant, StartGrant::Connection(_))
                {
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
        if table.start_conflicts(record.name, record.target, now) {
            return Err(Failure::Busy);
        }
        table.starts.push(record.clone());
        Ok(())
    }
    /// Claim an explicit or generated name in the same table used by ordinary
    /// naming. The fresh run intent exists before its PTY is installed.
    pub fn reserve_graph_start(
        &self,
        operation_id: Uuid,
        target: StartTarget,
        kind: AgentKind,
        requested: Option<AgentName>,
        grant: crate::runtime::caller::CallerGrant,
        deadline: Instant,
    ) -> std::result::Result<AgentName, NameReason> {
        let mut table = self.0.lock().map_err(|_| NameReason::Internal)?;
        let now = Instant::now();
        if now >= deadline {
            return Err(NameReason::Deadline);
        }
        if table.starts.len() >= sodashitsu_domain::MAX_PANES {
            return Err(NameReason::Capacity);
        }
        let name = match requested {
            Some(name) if table.start_conflicts(name, target, now) => {
                return Err(NameReason::NameConflict);
            }
            Some(name) => name,
            None => (1..=2 * sodashitsu_domain::MAX_PANES + 1)
                .filter_map(|n| AgentName::parse(&format!("{}-{n}", kind.as_str())))
                .find(|name| !table.start_conflicts(*name, target, now))
                .ok_or(NameReason::Capacity)?,
        };
        table.starts.push(StartReservation {
            operation_id,
            name,
            target,
            kind: kind.into(),
            deadline,
            grant: StartGrant::Caller(grant),
            run: None,
            state: StartState::Reserved,
        });
        Ok(name)
    }

    /// Atomically choose and reserve a fork name in the existing Names table.
    pub fn reserve_fork_start(
        &self,
        operation_id: Uuid,
        target: StartTarget,
        kind: AgentKind,
        source_name: Option<AgentName>,
        source_pane: Uuid,
        grant: crate::runtime::caller::CallerGrant,
        deadline: Instant,
    ) -> std::result::Result<AgentName, NameReason> {
        let mut table = self.0.lock().map_err(|_| NameReason::Internal)?;
        let now = Instant::now();
        if now >= deadline {
            return Err(NameReason::Deadline);
        }
        if table.starts.len() >= sodashitsu_domain::MAX_PANES {
            return Err(NameReason::Capacity);
        }
        if table.starts.iter().any(|record| {
            record.target.pane_id == target.pane_id
                && record.target.run_id == target.run_id
                && record.occupies(now)
        }) {
            return Err(NameReason::RunChanged);
        }
        let name = fork_name_candidates(source_name, source_pane)
            .into_iter()
            .find(|name| !table.start_conflicts(*name, target, now))
            .ok_or(NameReason::Capacity)?;
        table.starts.push(StartReservation {
            operation_id,
            name,
            target,
            kind: kind.into(),
            deadline,
            grant: StartGrant::Caller(grant),
            run: None,
            state: StartState::Reserved,
        });
        Ok(name)
    }

    pub fn arm_graph_start(
        &self,
        id: Uuid,
        target: StartTarget,
        run: &crate::runtime::panes::NameBindingRun,
        deadline: Instant,
    ) -> std::result::Result<(), NameReason> {
        let mut table = self.0.lock().map_err(|_| NameReason::Internal)?;
        let record = table
            .starts
            .iter_mut()
            .find(|r| r.operation_id == id && matches!(r.grant, StartGrant::Caller(_)))
            .ok_or(NameReason::Internal)?;
        let now = Instant::now();
        if now >= deadline || now >= record.deadline {
            return Err(NameReason::Deadline);
        }
        if record.target != target || !matches!(record.state, StartState::Reserved) {
            return Err(NameReason::RunChanged);
        }
        record.deadline = record.deadline.min(deadline);
        record.run = Some(run.clone());
        record.state = StartState::Awaiting { written_at: now };
        Ok(())
    }

    /// A terminal graph result survives expiration until its job publishes it.
    pub fn graph_start_result(&self, id: Uuid, finish: Option<NameReason>) -> Option<NameResult> {
        let mut table = self.0.lock().ok()?;
        let record = table
            .starts
            .iter_mut()
            .find(|r| r.operation_id == id && matches!(r.grant, StartGrant::Caller(_)))?;
        if let Some(reason) = finish
            && matches!(
                record.state,
                StartState::Reserved | StartState::Awaiting { .. }
            )
        {
            record.state = StartState::GraphFailed { reason };
        }
        let name = record.name;
        Some(match record.state {
            StartState::Reserved | StartState::Awaiting { .. } => {
                NameResult::Pending { name: Some(name) }
            }
            StartState::Bound { agent_id } => NameResult::Bound { name, agent_id },
            StartState::Failed { error } => NameResult::Failed {
                name: Some(name),
                reason: match error {
                    NameFailure::WrongEngine => NameReason::WrongEngine,
                    NameFailure::RunChanged => NameReason::RunChanged,
                    NameFailure::Cancelled => NameReason::StartFailed,
                    NameFailure::Expired => NameReason::Deadline,
                },
            },
            StartState::GraphFailed { reason } => NameResult::Failed {
                name: Some(name),
                reason,
            },
        })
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
        let r = table.starts.iter().find(|r| {
            r.operation_id == id
                && Instant::now() < r.deadline
                && matches!(r.grant, StartGrant::Connection(_))
        })?;
        let status = match r.state {
            StartState::Reserved | StartState::Awaiting { .. } => NameStatus::Pending,
            StartState::Bound { agent_id } => NameStatus::Bound { agent_id },
            StartState::Failed { error } => NameStatus::Failed { error },
            StartState::GraphFailed { .. } => return None,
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
        let Some(run) = &record.run else {
            return (None, None);
        };
        let run_gate = std::sync::Arc::downgrade(&run.send_gate);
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
        // A normal name edit on this newly installed graph run wins over its
        // still-pending initial name. Preserve the ordinary shell-start path.
        let graph = matches!(record.grant, StartGrant::Caller(_));
        if graph && old_index.is_some() {
            table.starts[index].state = StartState::GraphFailed {
                reason: NameReason::RunChanged,
            };
            return (None, None);
        }
        if old_index.is_none() && table.len() >= sodashitsu_domain::MAX_PANES {
            if graph {
                table.starts[index].state = StartState::GraphFailed {
                    reason: NameReason::Capacity,
                };
            }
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

fn fork_name_candidates(source: Option<AgentName>, pane: Uuid) -> Vec<AgentName> {
    let base = source
        .map(|name| name.as_str().to_owned())
        .unwrap_or_else(|| format!("fork-{}", &pane.simple().to_string()[..6]));
    (1..=99)
        .filter_map(|n| {
            let suffix = match (source.is_some(), n) {
                (true, 1) => "-fork".to_owned(),
                (false, 1) => String::new(),
                (true, _) => format!("-fork-{n}"),
                (false, _) => format!("-f-{n}"),
            };
            let head = &base[..base.len().min(32 - suffix.len())];
            AgentName::parse(&format!("{head}{suffix}"))
        })
        .collect()
}

#[derive(Clone)]
pub(in crate::runtime) struct StartReservation {
    pub operation_id: Uuid,
    pub name: AgentName,
    pub target: sodashitsu_protocol::agent_start::Target,
    pub kind: Kind,
    pub deadline: Instant,
    pub grant: StartGrant,
    pub run: Option<crate::runtime::panes::NameBindingRun>,
    pub state: StartState,
}
impl StartReservation {
    fn occupies(&self, now: Instant) -> bool {
        now < self.deadline
            && matches!(
                self.state,
                StartState::Reserved | StartState::Awaiting { .. }
            )
    }
}

#[derive(Clone)]
pub(in crate::runtime) enum StartGrant {
    Connection(crate::runtime::lifecycle::ConnectionGrant),
    Caller(crate::runtime::caller::CallerGrant),
}
impl StartGrant {
    pub fn publish<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        match self {
            Self::Connection(grant) => grant.publish(effect).ok(),
            Self::Caller(grant) => grant.with_held_login(|| Some(effect())),
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::runtime) enum StartState {
    Reserved,
    Awaiting { written_at: Instant },
    Bound { agent_id: Uuid },
    Failed { error: NameFailure },
    GraphFailed { reason: NameReason },
}

#[cfg(test)]
mod display_name_tests {
    use super::*;
    use sodashitsu_pty::{Geometry, Limits, Pty, SpawnSpec};
    use std::{collections::BTreeMap, time::Duration};

    #[tokio::test]
    async fn display_name_is_exact_and_does_not_refresh_expired_input_proof() {
        let pty = Pty::spawn(
            SpawnSpec {
                program: "/bin/sleep".into(),
                args: vec!["30".into()],
                cwd: "/tmp".into(),
                env: BTreeMap::new(),
                geometry: Geometry::default(),
            },
            Limits::default(),
        )
        .unwrap();
        let probe = pty.observation_probe();
        let (foreground, image) = tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let deadline = Instant::now() + Duration::from_secs(1);
                if let Ok(mut sample) = probe.sample(deadline) {
                    let foreground = sample.foreground();
                    if sample.pin_images(deadline).is_ok()
                        && let Some(image) = sample
                            .into_processes()
                            .into_iter()
                            .find_map(|mut process| process.take_input_image())
                    {
                        break (foreground, image);
                    }
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let names = Names::default();
        let target = Target::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        )
        .unwrap();
        let name = AgentName::parse("first").unwrap();
        let renamed = AgentName::parse("second").unwrap();
        let expired = Instant::now() - Duration::from_secs(1);
        let request = Request::new(target.workspace_id, target.pane_id, target.run_id).unwrap();
        names
            .set(
                target,
                Some(name),
                Kind::Claude,
                foreground,
                image.clone(),
                expired,
                42,
                Weak::new(),
            )
            .unwrap();
        assert!(names.active(request).is_none());
        assert_eq!(names.display_name(target, Kind::Claude), Some(name));
        assert_eq!(
            names.with_assigned(target, Kind::Claude, name, || 7),
            Some(7)
        );
        assert_eq!(
            names.with_assigned(target, Kind::Claude, renamed, || 7),
            None
        );
        for other in [
            Target {
                workspace_id: Uuid::new_v4(),
                ..target
            },
            Target {
                pane_id: Uuid::new_v4(),
                ..target
            },
            Target {
                run_id: Uuid::new_v4(),
                ..target
            },
            Target {
                agent_id: Uuid::new_v4(),
                ..target
            },
        ] {
            assert_eq!(names.display_name(other, Kind::Claude), None);
        }
        assert_eq!(names.display_name(target, Kind::Codex), None);
        {
            let table = names.0.lock().unwrap();
            assert_eq!(table[0].expires, expired);
            assert_eq!(table[0].expires_at, 42);
        }
        names
            .set(
                target,
                Some(renamed),
                Kind::Claude,
                foreground,
                image.clone(),
                expired,
                42,
                Weak::new(),
            )
            .unwrap();
        assert_eq!(names.display_name(target, Kind::Claude), Some(renamed));
        assert_eq!(names.with_assigned(target, Kind::Claude, name, || 7), None);
        assert_eq!(
            names.with_assigned(target, Kind::Claude, renamed, || 8),
            Some(8)
        );
        assert!(names.active(request).is_none());
        names
            .set(
                target,
                None,
                Kind::Claude,
                foreground,
                image,
                expired,
                42,
                Weak::new(),
            )
            .unwrap();
        assert_eq!(names.display_name(target, Kind::Claude), None);
        assert_eq!(
            names.with_assigned(target, Kind::Claude, renamed, || 9),
            None
        );
        assert!(names.active(request).is_none());
        pty.stop();
        tokio::time::timeout(Duration::from_secs(4), pty.exit_observer().wait())
            .await
            .unwrap()
            .unwrap();
    }
}

#[cfg(test)]
mod fork_name_tests {
    use super::*;

    #[test]
    fn fork_candidates_preserve_suffixes_and_uuid_fallback() {
        let pane = Uuid::parse_str("abcdef12-0000-4000-8000-000000000001").unwrap();
        let named =
            fork_name_candidates(AgentName::parse("abcdefghijklmnopqrstuvwxyzabcdef"), pane);
        assert_eq!(named.len(), 99);
        assert_eq!(
            named
                .iter()
                .map(AgentName::as_str)
                .collect::<std::collections::HashSet<_>>()
                .len(),
            99
        );
        assert_eq!(named[0].as_str(), "abcdefghijklmnopqrstuvwxyza-fork");
        assert_eq!(named[1].as_str(), "abcdefghijklmnopqrstuvwxy-fork-2");
        assert!(named.iter().all(|name| name.as_str().len() <= 32));
        let plain = fork_name_candidates(None, pane);
        assert_eq!(plain.len(), 99);
        assert_eq!(
            plain
                .iter()
                .map(AgentName::as_str)
                .collect::<std::collections::HashSet<_>>()
                .len(),
            99
        );
        assert_eq!(plain[0].as_str(), "fork-abcdef");
        assert_eq!(plain[1].as_str(), "fork-abcdef-f-2");
        assert_eq!(plain[98].as_str(), "fork-abcdef-f-99");
    }
}
