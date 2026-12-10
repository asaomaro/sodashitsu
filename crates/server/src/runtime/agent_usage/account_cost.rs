//! One coalesced cost slice sharing the existing physical record IO slots.
use super::{Broker, Failure, Outcome, Result, Status, agents};
use crate::runtime::lifecycle::ConnectionGrant;
use sodashitsu_agent_usage::{AccountCostObservation, AccountCostScan};
use sodashitsu_protocol::agent_usage_account_cost::{Cost, Group};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::watch;
const CACHE: Duration = Duration::from_secs(10);
const IDLE: Duration = Duration::from_secs(30);
type SharedResult = Result<(Arc<Cost>, Option<u64>)>;
struct Running {
    key: String,
    tx: watch::Sender<Option<SharedResult>>,
}
#[derive(Default)]
struct State {
    running: Option<Running>,
    idle: Option<(String, Instant, AccountCostScan)>,
    cached: VecDeque<(String, Instant, u64, Arc<Cost>)>,
}
pub(super) struct Cache(Mutex<State>);
impl Cache {
    pub(super) fn new() -> Self {
        Self(Mutex::new(State::default()))
    }
}
fn scanning(key: String, time: i64) -> Result<Cost> {
    let as_of_ms = u64::try_from(time).map_err(|_| Failure::Internal)?;
    let v = Cost {
        version: 1,
        account_key: key,
        total_usd: None,
        sessions: 0,
        unpriced_sessions: 0,
        by_model: vec![],
        by_effort: vec![],
        partial: true,
        scanning: true,
        as_of_ms,
    };
    if !v.valid() {
        return Err(Failure::Internal);
    }
    Ok(v)
}
impl Broker {
    #[cfg(test)]
    pub(in crate::runtime) fn cost_waiters_for_test(&self) -> usize {
        self.account_cost
            .0
            .lock()
            .ok()
            .and_then(|s| s.running.as_ref().map(|r| r.tx.receiver_count()))
            .unwrap_or(0)
    }
    #[cfg(test)]
    pub(in crate::runtime) fn hold_cost_test_slot(
        &self,
    ) -> Result<tokio::sync::OwnedSemaphorePermit> {
        self.reserve_read()
    }
    pub(in crate::runtime) fn cost_listed(&self, key: &str) -> bool {
        if self.agents.quota.cost_selection(key).is_some() {
            return true;
        }
        self.accounts.cached_codex_listed(key)
    }
    pub(in crate::runtime) fn cost_generation_current(
        &self,
        key: &str,
        generation: Option<u64>,
    ) -> bool {
        match generation {
            Some(g) => self
                .agents
                .quota
                .cost_selection(key)
                .is_some_and(|v| v.1 == g),
            None => self.accounts.cached_codex_listed(key),
        }
    }
    pub(in crate::runtime) fn publish_cost<T>(
        &self,
        key: &str,
        generation: Option<u64>,
        send: impl FnOnce() -> T,
    ) -> Option<T> {
        match generation {
            Some(g) => self.agents.quota.publish_cost(key, g, send),
            None => self.accounts.publish_codex(key, send),
        }
    }
    pub(in crate::runtime) async fn account_cost(
        self: &Arc<Self>,
        connection: ConnectionGrant,
        key: String,
        deadline: Instant,
    ) -> SharedResult {
        connection.publish(|| ()).map_err(agents::runtime)?;
        if Instant::now() >= deadline || self.clients.status() != Status::Running {
            return Err(Failure::Cancelled);
        }
        // Claude's current store is authoritative and avoids an unrelated Codex scan.
        let (config, generation, _) =
            if let Some(selection) = self.agents.quota.cost_selection(&key) {
                selection
            } else {
                let accounts = self.accounts(connection.clone(), deadline).await?;
                let account = accounts
                    .accounts
                    .iter()
                    .find(|v| v.key == key && v.kind == "codex")
                    .ok_or(Failure::NotFound)?;
                let now = account.observed_at_ms;
                return Ok((
                    Arc::new(Cost {
                        version: 1,
                        account_key: key,
                        total_usd: None,
                        sessions: 0,
                        unpriced_sessions: 0,
                        by_model: vec![],
                        by_effort: vec![],
                        partial: false,
                        scanning: false,
                        as_of_ms: now,
                    }),
                    None,
                ));
            };
        enum Lookup {
            Cached(Arc<Cost>, u64),
            Wait(watch::Receiver<Option<SharedResult>>),
        }
        let lookup = {
            let mut s = self.account_cost.0.lock().map_err(|_| Failure::Internal)?;
            let now = Instant::now();
            if let Some((_, _, g, value)) = s
                .cached
                .iter()
                .find(|(k, until, g, _)| k == &key && *until > now && *g == generation)
            {
                Lookup::Cached(value.clone(), *g)
            } else if let Some(active) = &s.running {
                if active.key != key {
                    return Err(Failure::Busy);
                }
                Lookup::Wait(active.tx.subscribe())
            } else {
                let slot = self.reserve_read()?;
                let scan = match s.idle.take() {
                    Some((k, until, scan)) if k == key && until > now => scan,
                    _ => AccountCostScan::default(),
                };
                let (tx, rx) = watch::channel(None);
                s.running = Some(Running {
                    key: key.clone(),
                    tx: tx.clone(),
                });
                let worker = self.clone();
                let k = key.clone();
                tokio::spawn(async move {
                    worker.run_cost(k, config, scan, slot, tx).await;
                });
                Lookup::Wait(rx)
            }
        };
        let mut receiver = match lookup {
            Lookup::Cached(value, g) => {
                if !self.cost_generation_current(&key, Some(g)) {
                    return Err(Failure::NotFound);
                }
                return connection
                    .publish(|| (value, Some(g)))
                    .map_err(agents::runtime);
            }
            Lookup::Wait(rx) => rx,
        };
        let mut disconnected = connection.cancellation().map_err(agents::runtime)?;
        let mut shutdown = self.clients.subscribe();
        loop {
            if let Some(value) = receiver.borrow_and_update().clone() {
                if !self.cost_listed(&key) {
                    return Err(Failure::NotFound);
                }
                return connection.publish(|| value).map_err(agents::runtime)?;
            }
            tokio::select! {biased;_ = disconnected.changed()=>return Err(Failure::Cancelled),_=shutdown.changed()=>return Err(Failure::Cancelled),_=tokio::time::sleep_until(deadline.into())=>return Err(Failure::Cancelled),v=receiver.changed()=>if v.is_err(){return Err(Failure::Internal)}}
        }
    }
    async fn run_cost(
        self: Arc<Self>,
        key: String,
        config: String,
        mut scan: AccountCostScan,
        _slot: tokio::sync::OwnedSemaphorePermit,
        tx: watch::Sender<Option<SharedResult>>,
    ) {
        let deadline = Instant::now() + super::TIME;
        let mut shutdown = self.clients.subscribe();
        let op = self.start_io(deadline, move |sources, context| {
            let result = sources.read_account_cost(context, &config, &mut scan);
            Ok((scan, result))
        });
        let observed = match op {
            Ok(op) => {
                let cancel = op.cancellation();
                let wait = op.wait();
                tokio::pin!(wait);
                let output = tokio::select! {biased;_=tx.closed()=>{cancel.cancel();wait.await},_=shutdown.changed()=>{cancel.cancel();wait.await},_=tokio::time::sleep_until(deadline.into())=>{cancel.cancel();wait.await},v=&mut wait=>v};
                let result = match output {
                    Outcome::Finished(Ok(v)) => Some(v),
                    Outcome::CommitInProgress(p) => {
                        let _ = p.wait().await;
                        None
                    }
                    _ => None,
                };
                cancel.settled().await;
                result
            }
            Err(_) => None,
        };
        let live = self.agents.quota.cost_selection(&key);
        let allowed = tx.receiver_count() > 0
            && self.clients.status() == Status::Running
            && Instant::now() < deadline;
        let mut finish = None;
        let mut idle = None;
        let output = if !allowed {
            Err(Failure::Cancelled)
        } else if let (Some((scan, Ok(observation))), Some((_, generation, live))) =
            (observed, live)
        {
            match observation {
                AccountCostObservation::Scanning => {
                    match scan.as_of_ms().and_then(|t| scanning(key.clone(), t).ok()) {
                        Some(value) => {
                            idle = Some((key.clone(), Instant::now() + IDLE, scan));
                            Ok((Arc::new(value), Some(generation)))
                        }
                        None => Err(Failure::Internal),
                    }
                }
                AccountCostObservation::Complete {
                    mut ledger,
                    partial,
                    as_of_ms,
                } => {
                    for item in live {
                        ledger.merge_live(
                            &item.session_id.to_string(),
                            item.usd,
                            item.adopted_at_ms,
                        );
                    }
                    let result = ledger.finish();
                    let value = Cost {
                        version: 1,
                        account_key: key.clone(),
                        total_usd: result.total_usd,
                        sessions: result.sessions,
                        unpriced_sessions: result.unpriced_sessions,
                        by_model: result
                            .by_model
                            .into_iter()
                            .map(|v| Group {
                                label: v.label,
                                usd: v.usd,
                                sessions: v.sessions,
                            })
                            .collect(),
                        by_effort: result
                            .by_effort
                            .into_iter()
                            .map(|v| Group {
                                label: v.label,
                                usd: v.usd,
                                sessions: v.sessions,
                            })
                            .collect(),
                        partial: partial || result.partial,
                        scanning: false,
                        as_of_ms: u64::try_from(as_of_ms).unwrap_or(u64::MAX),
                    };
                    if value.valid() {
                        let value = Arc::new(value);
                        finish = Some((
                            key.clone(),
                            Instant::now() + CACHE,
                            generation,
                            value.clone(),
                        ));
                        Ok((value, Some(generation)))
                    } else {
                        Err(Failure::Internal)
                    }
                }
            }
        } else {
            Err(Failure::Internal)
        };
        if let Ok(mut state) = self.account_cost.0.lock() {
            state.running = None;
            if allowed
                && tx.receiver_count() > 0
                && self.clients.status() == Status::Running
                && Instant::now() < deadline
            {
                state.idle = idle;
                if let Some(entry) = finish {
                    state.cached.retain(|(k, _, _, _)| k != &key);
                    if state.cached.len() >= 16 {
                        state.cached.pop_front();
                    }
                    state.cached.push_back(entry);
                }
            }
        }
        tx.send_replace(Some(output));
    }
}
