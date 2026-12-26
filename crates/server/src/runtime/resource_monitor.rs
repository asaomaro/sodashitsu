//! Shared, bounded on-demand resource samples for local management connections.
mod collect;
mod parse;
use crate::runtime::{
    Error, Result,
    lifecycle::{Clients, Status},
    panes::ResourceRoot,
};
use sodashitsu_persist::operation::{OperationPool, Outcome};
use sodashitsu_protocol::resource_monitor::{Monitor, Process, SAFE_INTEGER, System};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, Semaphore, oneshot};

const HOST_TTL: Duration = Duration::from_secs(1);
const PROCESS_TTL: Duration = Duration::from_secs(2);
const TIMEOUT: Duration = Duration::from_secs(4);
const WAITERS: u32 = 16;

struct State {
    host: Option<(Instant, System)>,
    previous_host: Option<(parse::Cpu, Option<u32>)>,
    monitor: Option<(collect::Sample, Monitor)>,
    previous_processes: BTreeMap<(u32, u64), (parse::Stat, Instant)>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            host: None,
            previous_host: None,
            monitor: None,
            previous_processes: BTreeMap::new(),
        }
    }
}
pub(super) struct Broker {
    clients: Arc<Clients>,
    pool: OperationPool,
    state: Mutex<State>,
    waiters: Arc<Semaphore>,
}

pub(super) enum Snapshot {
    Host(System),
    Monitor(Monitor, Vec<ResourceRoot>),
}

impl Broker {
    pub(super) fn new(clients: Arc<Clients>) -> Arc<Self> {
        Arc::new(Self {
            clients,
            pool: OperationPool::with_limit(1).expect("one resource worker"),
            state: Mutex::new(State::default()),
            waiters: Arc::new(Semaphore::new(WAITERS as usize)),
        })
    }

    /// Each accepted waiter owns a bounded task; disconnecting one waiter does
    /// not cancel a physical read shared with other waiting connections.
    pub(super) fn start(
        self: &Arc<Self>,
        full: bool,
        roots: Vec<ResourceRoot>,
    ) -> Result<oneshot::Receiver<Result<Snapshot>>> {
        if self.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        let permit = self
            .waiters
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let (send, receive) = oneshot::channel();
        let broker = self.clone();
        let deadline = Instant::now() + TIMEOUT;
        tokio::spawn(async move {
            let _permit = permit;
            let result = broker.read(full, roots, deadline).await;
            let _ = send.send(result);
        });
        Ok(receive)
    }

    pub(super) async fn drain(&self) -> Result<()> {
        let _all = self
            .waiters
            .acquire_many(WAITERS)
            .await
            .map_err(|_| Error::ShutdownIncomplete)?;
        self.waiters.close();
        Ok(())
    }

    async fn operation<T: Send + 'static>(
        &self,
        deadline: Instant,
        work: impl FnOnce(&sodashitsu_persist::operation::Context) -> sodashitsu_persist::Result<T>
        + Send
        + 'static,
    ) -> Result<T> {
        if self.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Error::Unavailable);
        }
        let operation = self.pool.start(remaining, work).map_err(|_| Error::Busy)?;
        let cancellation = operation.cancellation();
        let result = match operation.wait().await {
            Outcome::Finished(Ok(value)) => Ok(value),
            Outcome::Finished(Err(_)) | Outcome::TimedOut(_) | Outcome::Cancelled(_) => {
                Err(Error::Unavailable)
            }
            Outcome::CommitInProgress(pending) => {
                let _ = pending.wait().await;
                Err(Error::Unavailable)
            }
        };
        cancellation.settled().await;
        if Instant::now() >= deadline {
            Err(Error::Unavailable)
        } else {
            result
        }
    }

    async fn read(
        &self,
        full: bool,
        roots: Vec<ResourceRoot>,
        deadline: Instant,
    ) -> Result<Snapshot> {
        let mut state = tokio::time::timeout_at(deadline.into(), self.state.lock())
            .await
            .map_err(|_| Error::Unavailable)?;
        if self.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        if Instant::now() >= deadline {
            return Err(Error::Unavailable);
        }
        if !full
            && let Some((at, host)) = &state.host
            && at.elapsed() < HOST_TTL
        {
            return Ok(Snapshot::Host(host.clone()));
        }
        let cached = full
            .then(|| {
                state
                    .monitor
                    .as_ref()
                    .filter(|(sample, _)| sample.at.elapsed() < PROCESS_TTL)
                    .cloned()
            })
            .flatten();
        if let Some((sample, mut monitor)) = cached {
            let cached = sample.clone();
            let wanted = roots.clone();
            let valid = self
                .operation(deadline, move |ctx| collect::verify(ctx, &cached, &wanted))
                .await?;
            monitor
                .processes
                .retain(|row| row.pane_id.is_none_or(|pane| valid.contains(&pane)));
            for row in &mut monitor.processes {
                if let Some(pane) = row.pane_id
                    && let Some(root) = roots.iter().find(|root| root.pane == pane)
                {
                    row.label = if root.label.is_empty() {
                        "端末".to_owned()
                    } else {
                        root.label.clone()
                    };
                    row.group = if root.is_agent() { "agent" } else { "terminal" };
                }
            }
            if valid.len() != sample.proofs.len() || valid.len() != roots.len() {
                monitor.partial = true;
                if monitor.warnings.is_empty() {
                    monitor
                        .warnings
                        .push("Some processes or measurements were unavailable".into());
                }
            }
            let active = roots
                .into_iter()
                .filter(|root| valid.contains(&root.pane) && root.binding_current())
                .collect();
            if !monitor.valid() {
                return Err(Error::Unavailable);
            }
            return Ok(Snapshot::Monitor(monitor, active));
        }
        let (mut sample, valid) = {
            let wanted = roots.clone();
            let mut sample = self
                .operation(deadline, move |ctx| collect::sample(ctx, &wanted, full))
                .await?;
            sample.system.cpu_percent = match (state.previous_host, sample.cpu) {
                (Some((before, count)), Some(after))
                    if count.is_some() && count == sample.system.cpu_count =>
                {
                    parse::cpu_percent(before, after)
                }
                _ => None,
            };
            state.previous_host = if sample.system.cpu_count.is_some() {
                sample.cpu.map(|cpu| (cpu, sample.system.cpu_count))
            } else {
                None
            };
            state.host = Some((sample.at, sample.system.clone()));
            if !full {
                return Ok(Snapshot::Host(sample.system));
            }
            let valid: BTreeSet<_> = sample.proofs.iter().map(|(pane, _, _, _)| *pane).collect();
            (sample, valid)
        };
        let raw_sample = sample.clone();
        #[cfg(target_os = "linux")]
        let page = u64::try_from(rustix::param::page_size()).map_err(|_| Error::Unavailable)?;
        #[cfg(not(target_os = "linux"))]
        let page = 4096u64;
        #[cfg(target_os = "linux")]
        let ticks = u64::try_from(rustix::param::clock_ticks_per_second())
            .map_err(|_| Error::Unavailable)?;
        #[cfg(not(target_os = "linux"))]
        let ticks = 100u64;
        let mut processes = Vec::new();
        let mut next_baseline = BTreeMap::new();
        for row in sample.processes.take().unwrap_or_default() {
            if row.pane.is_some_and(|pane| !valid.contains(&pane)) {
                sample.partial = true;
                continue;
            }
            let root = row
                .pane
                .and_then(|pane| roots.iter().find(|root| root.pane == pane));
            if row.pane.is_some() && root.is_none() {
                sample.partial = true;
                continue;
            }
            let key = (row.stat.pid, row.stat.start);
            let cpu = state
                .previous_processes
                .get(&key)
                .and_then(|(old, at)| {
                    parse::process_cpu(
                        old,
                        &row.stat,
                        sample.at.saturating_duration_since(*at).as_secs_f64(),
                        ticks,
                    )
                })
                .filter(|n| *n <= 100_000.0);
            next_baseline.insert(key, (row.stat.clone(), sample.at));
            let is_server = row.stat.pid == std::process::id();
            let label = if is_server {
                "操舵室サーバ".to_owned()
            } else if let Some(root) = root {
                if root.label.is_empty() {
                    "端末".to_owned()
                } else {
                    root.label.clone()
                }
            } else {
                "関連プロセス".to_owned()
            };
            processes.push(Process {
                id: format!("{}:{}", row.stat.pid, row.stat.start),
                start_identity: row.stat.start.to_string(),
                pid: row.stat.pid,
                parent_pid: row.stat.parent,
                name: row.stat.name,
                group: if is_server {
                    "server"
                } else if let Some(root) = root {
                    if root.is_agent() { "agent" } else { "terminal" }
                } else {
                    "service"
                },
                label,
                source: "server",
                platform: std::env::consts::OS,
                pane_id: row.pane,
                cpu_percent: cpu,
                rss_bytes: row
                    .stat
                    .rss_pages
                    .checked_mul(page)
                    .filter(|n| *n <= SAFE_INTEGER),
                threads: (row.stat.threads > 0).then_some(row.stat.threads),
            });
        }
        state.previous_processes = next_baseline;
        let active = roots
            .into_iter()
            .filter(|root| valid.contains(&root.pane) && root.binding_current())
            .collect();
        let monitor = Monitor {
            version: 1,
            sampled_at_ms: sample.system.sampled_at_ms,
            system: sample.system,
            processes,
            partial: sample.partial,
            warnings: if sample.partial {
                vec!["Some processes or measurements were unavailable".into()]
            } else {
                Vec::new()
            },
            apps_reported: false,
        };
        if !monitor.valid() {
            return Err(Error::Unavailable);
        }
        state.monitor = Some((raw_sample, monitor.clone()));
        Ok(Snapshot::Monitor(monitor, active))
    }
}
