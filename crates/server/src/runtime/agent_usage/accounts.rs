//! Coalesced, bounded account reads sharing the ordinary record I/O owner.
use super::{Broker, Failure, Outcome, Result, Status, agents, persist_failure};
use crate::runtime::lifecycle::ConnectionGrant;
use sha2::{Digest, Sha256};
use sodashitsu_agent_usage::{
    CodexAccountsObservation, CodexAccountsScan, codex_accounts::CodexLimitWindow,
};
use sodashitsu_protocol::agent_usage_accounts::{Account, Snapshot, Window};
use std::{
    fs::File,
    io::Read,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::watch;

const GOOD: Duration = Duration::from_secs(10);
const ERROR: Duration = Duration::from_secs(3);
type ResultSnapshot = Result<Arc<Snapshot>>;
#[derive(Default)]
struct State {
    scan: Option<CodexAccountsScan>,
    cached: Option<(Instant, Arc<Snapshot>)>,
    running: Option<watch::Sender<Option<ResultSnapshot>>>,
}
pub(super) struct Cache {
    state: Mutex<State>,
}
impl Cache {
    pub(super) fn new() -> Self {
        Self {
            state: Mutex::new(State {
                scan: Some(CodexAccountsScan::default()),
                ..Default::default()
            }),
        }
    }
    pub(super) fn cached_codex_listed(&self, key: &str) -> bool {
        self.state
            .lock()
            .ok()
            .and_then(|s| {
                s.cached
                    .as_ref()
                    .map(|(_, v)| v.accounts.iter().any(|a| a.kind == "codex" && a.key == key))
            })
            .unwrap_or(false)
    }
    pub(super) fn publish_codex<T>(&self, key: &str, send: impl FnOnce() -> T) -> Option<T> {
        let s = self.state.lock().ok()?;
        let (_, v) = s.cached.as_ref()?;
        if !v.accounts.iter().any(|a| a.kind == "codex" && a.key == key) {
            return None;
        }
        Some(send())
    }
}

fn now_ms() -> Option<u64> {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_millis(),
    )
    .ok()
    .filter(|n| *n <= 9_007_199_254_740_991)
}
fn key(home: &Path) -> Option<String> {
    #[cfg(unix)]
    let mut bytes = {
        let mut bytes = Vec::new();
        File::open("/proc/sys/kernel/hostname")
            .ok()?
            .take(257)
            .read_to_end(&mut bytes)
            .ok()?;
        bytes
    };
    #[cfg(not(unix))]
    let mut bytes = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()?
        .into_bytes();
    while matches!(bytes.last(), Some(b'\n' | b'\r')) {
        bytes.pop();
    }
    if bytes.is_empty() || bytes.len() > 255 || bytes.iter().any(|b| *b < 32 || *b == 127) {
        return None;
    }
    let root = home.to_str()?;
    let mut hash = Sha256::new();
    hash.update(&bytes);
    hash.update([0]);
    hash.update(root.as_bytes());
    let digest = hash.finalize();
    let mut out = String::with_capacity(16);
    use std::fmt::Write as _;
    for byte in &digest[..8] {
        write!(&mut out, "{byte:02x}").ok()?;
    }
    Some(out)
}
fn window(raw: CodexLimitWindow, primary: bool, now: u64) -> Window {
    let label = match raw.window_minutes {
        Some(value) if value == 300.0 => "5 時間".into(),
        Some(value) if value == 10080.0 => "週".into(),
        Some(value) if value <= 9_007_199_254_740_991.0 => format!("{} 分", value.round()),
        Some(_) if primary => "主の枠".into(),
        Some(_) => "副の枠".into(),
        None if primary => "主の枠".into(),
        None => "副の枠".into(),
    };
    let resets_at_ms = raw.resets_at_ms.filter(|v| *v <= 9_007_199_254_740_991.0);
    let stale = resets_at_ms.is_some_and(|r| r <= now as f64);
    Window {
        label,
        used_percent: raw.used_percent,
        resets_at_ms,
        window_minutes: raw.window_minutes.filter(|v| *v <= 9_007_199_254_740_991.0),
        used_usd: None,
        limit_usd: None,
        stale,
    }
}
fn project(
    observation: CodexAccountsObservation,
    identity: Option<String>,
    previous: Option<&Snapshot>,
    now: u64,
) -> Snapshot {
    let mut partial = observation.partial;
    let mut accounts = Vec::new();
    if observation.scanning {
        if let (Some(identity), Some(previous)) = (identity.as_deref(), previous) {
            accounts.extend(
                previous
                    .accounts
                    .iter()
                    .filter(|account| account.kind == "codex" && account.key == identity)
                    .cloned(),
            );
        }
    } else if let Some(limits) = observation.limits {
        if let Some(key) = identity {
            let mut windows = Vec::new();
            if let Some(primary) = limits.primary {
                windows.push(window(primary, true, now));
            }
            if let Some(secondary) = limits.secondary {
                windows.push(window(secondary, false, now));
            }
            accounts.push(Account {
                key,
                kind: "codex",
                label: "codex".into(),
                plan: limits.plan_type,
                source: "rollout",
                recorded_at_ms: limits.recorded_at_ms.and_then(|n| u64::try_from(n).ok()),
                observed_at_ms: now,
                windows,
            });
        } else {
            partial = true;
        }
    }
    Snapshot {
        version: 1,
        accounts,
        partial,
        scanning: observation.scanning,
        observed_at_ms: now,
    }
}

fn cache_lifetime(snapshot: &Snapshot) -> Duration {
    if snapshot.scanning {
        Duration::ZERO
    } else if snapshot.partial && snapshot.accounts.is_empty() {
        ERROR
    } else {
        GOOD
    }
}

/// Verified values outlive the reporting pane. Configuration identifiers are
/// opaque labels only; they are never interpreted as a filesystem path.
#[derive(Default)]
pub(in crate::runtime) struct ClaudeStore {
    state: Mutex<ClaudeState>,
}
#[derive(Default)]
struct ClaudeState {
    accounts: std::collections::VecDeque<ClaudeAccount>,
    panes: std::collections::VecDeque<(uuid::Uuid, String)>,
    live: std::collections::VecDeque<LiveCost>,
    live_generation: u64,
}
#[derive(Clone, Debug)]
pub(in crate::runtime) struct LiveCost {
    pub pane: uuid::Uuid,
    pub config_key: String,
    pub session_id: uuid::Uuid,
    pub usd: f64,
    pub adopted_at_ms: i64,
}
struct ClaudeAccount {
    key: String,
    generation: u64,
    config_name: Option<String>,
    account: Account,
    panes: std::collections::VecDeque<uuid::Uuid>,
}
fn bump(state: &mut ClaudeState, key: &str) {
    state.live_generation = state.live_generation.wrapping_add(1);
    let generation = state.live_generation;
    if let Some(account) = state.accounts.iter_mut().find(|v| v.key == key) {
        account.generation = generation;
    }
}
fn claude_account_key(config_key: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"claude\0");
    hash.update(config_key.as_bytes());
    let digest = hash.finalize();
    let mut out = String::with_capacity(16);
    use std::fmt::Write as _;
    for byte in &digest[..8] {
        write!(&mut out, "{byte:02x}").expect("writing to String");
    }
    out
}
impl ClaudeStore {
    pub(in crate::runtime) fn note(
        &self,
        pane: uuid::Uuid,
        report: &sodashitsu_protocol::agent_usage_report::Report,
    ) {
        if !report.valid() || (!report.has_quota() && report.cost_usd.is_none()) {
            return;
        }
        let Some(now) = now_ms() else {
            return;
        };
        let mut windows = Vec::new();
        let basic =
            |label: &str, minutes: f64, value: &sodashitsu_protocol::agent_usage_report::Window| {
                let resets_at_ms = value.resets_at_ms.map(|n| n as f64);
                Window {
                    label: label.into(),
                    used_percent: value.used_percent,
                    resets_at_ms,
                    window_minutes: Some(minutes),
                    used_usd: None,
                    limit_usd: None,
                    stale: resets_at_ms.is_some_and(|r| r <= now as f64),
                }
            };
        if let Some(value) = &report.five_hour {
            windows.push(basic("5 時間", 300.0, value));
        }
        if let Some(value) = &report.seven_day {
            windows.push(basic("週", 10080.0, value));
        }
        if let Some(value) = &report.spend_limit {
            let resets_at_ms = value.resets_at_ms.map(|n| n as f64);
            windows.push(Window {
                label: "組織の枠".into(),
                used_percent: value.used_percent,
                resets_at_ms,
                window_minutes: None,
                used_usd: value.used_usd,
                limit_usd: value.limit_usd,
                stale: resets_at_ms.is_some_and(|r| r <= now as f64),
            });
        }
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let previous = state.live.iter().find(|v| v.pane == pane).cloned();
        if previous
            .as_ref()
            .is_some_and(|v| v.config_key != report.config_key || v.session_id != report.session_id)
        {
            state.live.retain(|v| v.pane != pane);
            bump(&mut state, &previous.as_ref().unwrap().config_key);
        }
        state.panes.retain(|(id, _)| *id != pane);
        for entry in &mut state.accounts {
            entry.panes.retain(|id| *id != pane);
        }
        if state.panes.len() >= 256 {
            if let Some((old, old_key)) = state.panes.pop_front() {
                let n = state.live.len();
                state.live.retain(|v| v.pane != old);
                if n != state.live.len() {
                    bump(&mut state, &old_key);
                }
                for entry in &mut state.accounts {
                    entry.panes.retain(|id| *id != old);
                }
            }
        }
        if state
            .panes
            .iter()
            .filter(|(_, key)| key == &report.config_key)
            .count()
            >= 16
        {
            if let Some(index) = state
                .panes
                .iter()
                .position(|(_, key)| key == &report.config_key)
            {
                let (old, old_key) = state.panes.remove(index).expect("index in range");
                let n = state.live.len();
                state.live.retain(|v| v.pane != old);
                if n != state.live.len() {
                    bump(&mut state, &old_key);
                }
                for entry in &mut state.accounts {
                    entry.panes.retain(|id| *id != old);
                }
            }
        }
        state.panes.push_back((pane, report.config_key.clone()));
        if let Some(usd) = report.cost_usd {
            let existed = state.live.iter().any(|v| v.pane == pane);
            state.live.retain(|v| v.pane != pane);
            if !existed {
                bump(&mut state, &report.config_key);
            }
            state.live.push_back(LiveCost {
                pane,
                config_key: report.config_key.clone(),
                session_id: report.session_id,
                usd,
                adopted_at_ms: now as i64,
            });
        }
        if !report.has_quota() {
            if let Some(entry) = state
                .accounts
                .iter_mut()
                .find(|entry| entry.key == report.config_key)
            {
                entry.panes.push_back(pane);
            }
            return;
        }
        if !state
            .accounts
            .iter()
            .any(|entry| entry.key == report.config_key)
        {
            if state.accounts.len() >= 16 {
                if let Some(old) = state.accounts.pop_front() {
                    state.live_generation = state.live_generation.wrapping_add(1);
                    state.panes.retain(|(_, key)| key != &old.key);
                    state.live.retain(|v| v.config_key != old.key);
                }
            }
            state.live_generation = state.live_generation.wrapping_add(1);
            let generation = state.live_generation;
            state.accounts.push_back(ClaudeAccount {
                key: report.config_key.clone(),
                generation,
                config_name: report.config_name.clone(),
                account: Account {
                    key: claude_account_key(&report.config_key),
                    kind: "claude",
                    label: "Claude Code".into(),
                    plan: None,
                    source: "statusline",
                    recorded_at_ms: None,
                    observed_at_ms: now,
                    windows: Vec::new(),
                },
                panes: std::collections::VecDeque::new(),
            });
        }
        let evicted = {
            let Some(entry) = state
                .accounts
                .iter_mut()
                .find(|entry| entry.key == report.config_key)
            else {
                return;
            };
            if let Some(name) = &report.config_name {
                entry.config_name = Some(name.clone());
            }
            entry.account.observed_at_ms = now;
            // A report may omit any slot; preserve its last observed value.
            for window in windows {
                if let Some(existing) = entry
                    .account
                    .windows
                    .iter_mut()
                    .find(|old| old.label == window.label)
                {
                    *existing = window;
                } else {
                    entry.account.windows.push(window);
                }
            }
            entry
                .account
                .windows
                .sort_by_key(|window| match window.label.as_str() {
                    "5 時間" => 0,
                    "週" => 1,
                    _ => 2,
                });
            entry.panes.retain(|id| *id != pane);
            let evicted = if entry.panes.len() >= 16 {
                entry.panes.pop_front()
            } else {
                None
            };
            entry.panes.push_back(pane);
            evicted
        };
        if let Some(evicted) = evicted {
            state.panes.retain(|(id, _)| *id != evicted);
        }
    }
    pub(in crate::runtime) fn retire_pane(&self, pane: uuid::Uuid) {
        if let Ok(mut state) = self.state.lock() {
            state.panes.retain(|(id, _)| *id != pane);
            let old = state
                .live
                .iter()
                .find(|v| v.pane == pane)
                .map(|v| v.config_key.clone());
            state.live.retain(|v| v.pane != pane);
            if let Some(key) = old {
                bump(&mut state, &key);
            }
            for entry in &mut state.accounts {
                entry.panes.retain(|id| *id != pane);
            }
        }
    }
    pub(in crate::runtime) fn cost_selection(
        &self,
        account_key: &str,
    ) -> Option<(String, u64, Vec<LiveCost>)> {
        let state = self.state.lock().ok()?;
        let account = state
            .accounts
            .iter()
            .find(|v| v.account.key == account_key)?;
        let mut live: Vec<_> = state
            .live
            .iter()
            .filter(|v| v.config_key == account.key)
            .cloned()
            .collect();
        live.sort_by_key(|v| v.adopted_at_ms);
        Some((account.key.clone(), account.generation, live))
    }
    pub(in crate::runtime) fn publish_cost<T>(
        &self,
        key: &str,
        generation: u64,
        send: impl FnOnce() -> T,
    ) -> Option<T> {
        let s = self.state.lock().ok()?;
        if !s
            .accounts
            .iter()
            .any(|a| a.account.key == key && a.generation == generation)
        {
            return None;
        }
        Some(send())
    }
    fn merge(&self, base: &Snapshot) -> Snapshot {
        let mut result = base.clone();
        let Ok(state) = self.state.lock() else {
            result.partial = true;
            return result;
        };
        let now = now_ms().unwrap_or(result.observed_at_ms);
        for account in &mut result.accounts {
            for w in &mut account.windows {
                w.stale = w.resets_at_ms.is_some_and(|r| r <= now as f64);
            }
        }
        let multiple = state.accounts.len() > 1;
        for entry in &state.accounts {
            if result.accounts.len() >= sodashitsu_protocol::agent_usage_accounts::MAX_ACCOUNTS {
                result.partial = true;
                break;
            }
            let mut account = entry.account.clone();
            for w in &mut account.windows {
                w.stale = w.resets_at_ms.is_some_and(|r| r <= now as f64);
            }
            if multiple {
                account.label = format!(
                    "Claude Code ({})",
                    entry.config_name.as_deref().unwrap_or("既定")
                );
            }
            result.observed_at_ms = result.observed_at_ms.max(account.observed_at_ms);
            result.accounts.push(account);
        }
        result
    }
}

impl Broker {
    fn merge_claude(&self, snapshot: Arc<Snapshot>) -> Arc<Snapshot> {
        Arc::new(self.agents.quota.merge(&snapshot))
    }
    #[cfg(test)]
    pub(in crate::runtime) fn expire_accounts_for_test(&self) {
        if let Some((until, _)) = self.accounts.state.lock().unwrap().cached.as_mut() {
            *until = Instant::now();
        }
    }
    #[cfg(test)]
    pub(in crate::runtime) fn account_waiters_for_test(&self) -> usize {
        self.accounts
            .state
            .lock()
            .ok()
            .and_then(|state| state.running.as_ref().map(|tx| tx.receiver_count()))
            .unwrap_or(0)
    }
    pub(in crate::runtime) async fn accounts(
        self: &Arc<Self>,
        connection: ConnectionGrant,
        deadline: Instant,
    ) -> Result<Arc<Snapshot>> {
        connection.publish(|| ()).map_err(agents::runtime)?;
        if self.clients.status() != Status::Running || Instant::now() >= deadline {
            return Err(Failure::Cancelled);
        }
        enum Lookup {
            Cached(Arc<Snapshot>),
            Waiting(watch::Receiver<Option<ResultSnapshot>>),
        }
        let lookup = {
            let mut state = self.accounts.state.lock().map_err(|_| Failure::Internal)?;
            if let Some((until, snapshot)) = &state.cached
                && Instant::now() < *until
            {
                Lookup::Cached(snapshot.clone())
            } else if let Some(tx) = &state.running {
                Lookup::Waiting(tx.subscribe())
            } else {
                let slot = self.reserve_read()?;
                let scan = state.scan.take().unwrap_or_default();
                let (tx, rx) = watch::channel(None);
                state.running = Some(tx.clone());
                let broker = self.clone();
                tokio::spawn(async move {
                    broker.run_accounts(deadline, slot, scan, tx).await;
                });
                Lookup::Waiting(rx)
            }
        };
        // Do not acquire connection/auth locks under the account cache mutex.
        let mut receiver = match lookup {
            Lookup::Cached(snapshot) => {
                let snapshot = self.merge_claude(snapshot);
                return connection.publish(|| snapshot).map_err(agents::runtime);
            }
            Lookup::Waiting(receiver) => receiver,
        };
        let mut disconnected = connection.cancellation().map_err(agents::runtime)?;
        let mut shutdown = self.clients.subscribe();
        loop {
            if let Some(result) = receiver.borrow_and_update().clone() {
                let merged = result.map(|snapshot| self.merge_claude(snapshot));
                return connection.publish(|| merged).map_err(agents::runtime)?;
            }
            tokio::select! { biased;
                _ = disconnected.changed() => return Err(Failure::Cancelled),
                _ = shutdown.changed() => return Err(Failure::Cancelled),
                _ = tokio::time::sleep_until(deadline.into()) => return Err(Failure::Cancelled),
                result = receiver.changed() => if result.is_err() { return Err(Failure::Internal); },
            }
        }
    }
    async fn run_accounts(
        self: Arc<Self>,
        deadline: Instant,
        _slot: tokio::sync::OwnedSemaphorePermit,
        mut scan: CodexAccountsScan,
        tx: watch::Sender<Option<ResultSnapshot>>,
    ) {
        let mut shutdown = self.clients.subscribe();
        let operation = self.start_io(deadline, move |sources, context| {
            let identity = sources.codex_home().and_then(key);
            let result = sources.read_codex_accounts(context, &mut scan);
            Ok((scan, identity, result))
        });
        let output = match operation {
            Ok(operation) => {
                let cancellation = operation.cancellation();
                let wait = operation.wait();
                tokio::pin!(wait);
                let output = tokio::select! { biased;
                    _ = tx.closed() => { cancellation.cancel(); wait.await },
                    _ = shutdown.changed() => { cancellation.cancel(); wait.await },
                    _ = tokio::time::sleep_until(deadline.into()) => { cancellation.cancel(); wait.await },
                    result = &mut wait => result,
                };
                let result = match output {
                    Outcome::Finished(Ok((scan, identity, result))) => {
                        Some((scan, identity, result.map_err(persist_failure)))
                    }
                    Outcome::Finished(Err(_)) | Outcome::Cancelled(_) | Outcome::TimedOut(_) => {
                        None
                    }
                    Outcome::CommitInProgress(pending) => {
                        let _ = pending.wait().await;
                        None
                    }
                };
                cancellation.settled().await;
                result
            }
            Err(_) => None,
        };
        let now = now_ms();
        let result = if let Ok(mut state) = self.accounts.state.lock() {
            let result = if self.clients.status() != Status::Running
                || Instant::now() >= deadline
                || tx.receiver_count() == 0
            {
                state.scan = Some(CodexAccountsScan::default());
                Err(Failure::Cancelled)
            } else if let Some(now) = now {
                match output {
                    Some((scan, identity, Ok(value))) => {
                        state.scan = Some(scan);
                        let previous = state.cached.as_ref().map(|(_, snapshot)| snapshot.as_ref());
                        let snapshot = Arc::new(project(value, identity, previous, now));
                        let lifetime = cache_lifetime(&snapshot);
                        state.cached = Some((Instant::now() + lifetime, snapshot.clone()));
                        Ok(snapshot)
                    }
                    Some((scan, identity, Err(_))) => {
                        state.scan = Some(scan);
                        let mut snapshot = state
                            .cached
                            .as_ref()
                            .map(|(_, old)| (**old).clone())
                            .unwrap_or(Snapshot {
                                version: 1,
                                accounts: Vec::new(),
                                partial: true,
                                scanning: false,
                                observed_at_ms: now,
                            });
                        snapshot
                            .accounts
                            .retain(|account| identity.as_deref() == Some(account.key.as_str()));
                        snapshot.partial = true;
                        snapshot.scanning = false;
                        snapshot.observed_at_ms = now;
                        let snapshot = Arc::new(snapshot);
                        state.cached = Some((Instant::now() + ERROR, snapshot.clone()));
                        Ok(snapshot)
                    }
                    None => {
                        state.scan = Some(CodexAccountsScan::default());
                        let mut snapshot = Snapshot {
                            version: 1,
                            accounts: Vec::new(),
                            partial: true,
                            scanning: false,
                            observed_at_ms: now,
                        };
                        snapshot.partial = true;
                        snapshot.scanning = false;
                        snapshot.observed_at_ms = now;
                        let snapshot = Arc::new(snapshot);
                        state.cached = Some((Instant::now() + ERROR, snapshot.clone()));
                        Ok(snapshot)
                    }
                }
            } else {
                state.scan = Some(CodexAccountsScan::default());
                Err(Failure::Internal)
            };
            state.running = None;
            result
        } else {
            Err(Failure::Internal)
        };
        tx.send_replace(Some(result));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_agent_usage::codex_accounts::CodexAccountLimits;
    #[test]
    fn projection_preserves_known_identity_and_never_publishes_partial_new_data() {
        let limits = CodexAccountLimits {
            primary: Some(CodexLimitWindow {
                used_percent: 0.0,
                resets_at_ms: None,
                window_minutes: Some(300.0),
            }),
            secondary: None,
            plan_type: Some("plus".into()),
            recorded_at_ms: None,
        };
        let pending = project(
            CodexAccountsObservation {
                limits: Some(limits.clone()),
                scanning: true,
                partial: true,
            },
            Some("0123456789abcdef".into()),
            None,
            100,
        );
        assert!(pending.accounts.is_empty());
        assert!(pending.scanning);
        let ready = project(
            CodexAccountsObservation {
                limits: Some(limits),
                scanning: false,
                partial: false,
            },
            Some("0123456789abcdef".into()),
            None,
            120,
        );
        assert_eq!(ready.accounts[0].windows[0].used_percent, 0.0);
        assert_eq!(ready.accounts[0].recorded_at_ms, None);
        assert_eq!(ready.accounts[0].observed_at_ms, 120);
        assert_eq!(ready.accounts[0].windows[0].label, "5 時間");
        let refreshing = project(
            CodexAccountsObservation {
                limits: None,
                scanning: true,
                partial: false,
            },
            Some("0123456789abcdef".into()),
            Some(&ready),
            500,
        );
        assert_eq!(refreshing.accounts, ready.accounts);
        assert_eq!(refreshing.accounts[0].observed_at_ms, 120);
        assert_eq!(refreshing.observed_at_ms, 500);
        assert_eq!(cache_lifetime(&refreshing), Duration::ZERO);
        let changed = project(
            CodexAccountsObservation {
                limits: None,
                scanning: true,
                partial: false,
            },
            Some("fedcba9876543210".into()),
            Some(&ready),
            500,
        );
        assert!(changed.accounts.is_empty());
        let unavailable = project(
            CodexAccountsObservation {
                limits: None,
                scanning: false,
                partial: true,
            },
            Some("0123456789abcdef".into()),
            Some(&ready),
            500,
        );
        assert!(unavailable.accounts.is_empty());
        assert_eq!(cache_lifetime(&unavailable), ERROR);
        assert_eq!(cache_lifetime(&ready), GOOD);
        assert_eq!(
            window(
                CodexLimitWindow {
                    used_percent: 1.0,
                    resets_at_ms: None,
                    window_minutes: None
                },
                true
            )
            .label,
            "主の枠"
        );
        assert_eq!(
            window(
                CodexLimitWindow {
                    used_percent: 1.0,
                    resets_at_ms: None,
                    window_minutes: None
                },
                false
            )
            .label,
            "副の枠"
        );
        assert_eq!(
            window(
                CodexLimitWindow {
                    used_percent: 1.0,
                    resets_at_ms: None,
                    window_minutes: Some(30.5)
                },
                true
            )
            .label,
            "31 分"
        );
        assert_eq!(
            window(
                CodexLimitWindow {
                    used_percent: 1.0,
                    resets_at_ms: None,
                    window_minutes: Some(10080.0)
                },
                false
            )
            .label,
            "週"
        );
        let huge = window(
            CodexLimitWindow {
                used_percent: 1.0,
                resets_at_ms: None,
                window_minutes: Some(f64::MAX),
            },
            false,
        );
        assert_eq!(huge.label, "副の枠");
        assert!(huge.window_minutes.is_none());
    }
}

#[cfg(test)]
mod claude_tests {
    use super::*;
    use sodashitsu_protocol::agent_usage_report::{Report, Window};
    #[test]
    fn unrelated_account_lifetime_does_not_revoke_current_account() {
        let store = ClaudeStore::default();
        let a = uuid::Uuid::from_u128(1);
        let b = uuid::Uuid::from_u128(2);
        let mut first = report("1111111111111111".into());
        first.cost_usd = Some(1.0);
        store.note(a, &first);
        let key = claude_account_key(&first.config_key);
        let generation = store.cost_selection(&key).unwrap().1;
        let mut second = report("2222222222222222".into());
        second.cost_usd = Some(2.0);
        store.note(b, &second);
        store.retire_pane(b);
        assert_eq!(store.cost_selection(&key).unwrap().1, generation);
        assert_eq!(store.publish_cost(&key, generation, || 42), Some(42));
        store.retire_pane(a);
        assert!(store.publish_cost(&key, generation, || 42).is_none());
    }
    #[test]
    fn expired_codex_cache_retains_last_listed_account_until_replaced() {
        let cache = Cache::new();
        let key = "0123456789abcdef";
        let account = Account {
            key: key.into(),
            kind: "codex",
            label: "codex".into(),
            plan: None,
            source: "rollout",
            recorded_at_ms: None,
            observed_at_ms: 1,
            windows: vec![],
        };
        cache.state.lock().unwrap().cached = Some((
            Instant::now(),
            Arc::new(Snapshot {
                version: 1,
                accounts: vec![account],
                partial: false,
                scanning: true,
                observed_at_ms: 1,
            }),
        ));
        assert_eq!(cache.publish_codex(key, || 42), Some(42));
        cache.state.lock().unwrap().cached = Some((
            Instant::now(),
            Arc::new(Snapshot {
                version: 1,
                accounts: vec![],
                partial: false,
                scanning: false,
                observed_at_ms: 2,
            }),
        ));
        assert!(cache.publish_codex(key, || 42).is_none());
    }
    #[test]
    fn cost_only_keeps_quota_timestamp_and_retires_live_without_losing_quota() {
        let store = ClaudeStore::default();
        let pane = uuid::Uuid::from_u128(7);
        let mut value = report("1234567890abcdef".into());
        value.five_hour = None;
        value.cost_usd = Some(0.0);
        store.note(pane, &value);
        assert!(store.state.lock().unwrap().accounts.is_empty());
        value.five_hour = Some(Window {
            used_percent: 10.0,
            resets_at_ms: None,
        });
        value.cost_usd = None;
        store.note(pane, &value);
        let key = claude_account_key(&value.config_key);
        let (_, _, live) = store.cost_selection(&key).unwrap();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].usd, 0.0);
        let timestamp = store.state.lock().unwrap().accounts[0]
            .account
            .observed_at_ms;
        value.five_hour = None;
        value.cost_usd = Some(3.0);
        store.note(pane, &value);
        assert_eq!(
            store.state.lock().unwrap().accounts[0]
                .account
                .observed_at_ms,
            timestamp
        );
        let generation = store.cost_selection(&key).unwrap().1;
        store.retire_pane(pane);
        let (_, after, live) = store.cost_selection(&key).unwrap();
        assert!(live.is_empty());
        assert_ne!(after, generation);
    }
    fn report(key: String) -> Report {
        Report {
            session_id: uuid::Uuid::from_u128(123),
            config_key: key,
            cost_usd: None,
            config_name: Some("profile".into()),
            five_hour: Some(Window {
                used_percent: 0.0,
                resets_at_ms: None,
            }),
            seven_day: None,
            spend_limit: None,
        }
    }
    #[test]
    fn bounded_first_in_eviction_empty_reports_and_pane_retirement() {
        let store = ClaudeStore::default();
        for number in 0..16 {
            store.note(
                uuid::Uuid::from_u128(number + 1),
                &report(format!("{number:016x}")),
            );
        }
        // Updating a current key does not change its insertion order.
        store.note(uuid::Uuid::from_u128(1), &report(format!("{:016x}", 0)));
        store.note(uuid::Uuid::from_u128(17), &report(format!("{:016x}", 16)));
        let state = store.state.lock().unwrap();
        assert_eq!(state.accounts.len(), 16);
        assert!(
            state
                .accounts
                .iter()
                .all(|item| item.key != format!("{:016x}", 0))
        );
        assert_eq!(
            state.accounts.back().unwrap().account.key,
            claude_account_key(&format!("{:016x}", 16))
        );
        assert_ne!(
            state.accounts.back().unwrap().account.key,
            format!("{:016x}", 16)
        );
        let before = state.accounts.back().unwrap().account.clone();
        drop(state);
        let mut empty = report(format!("{:016x}", 16));
        empty.five_hour = None;
        store.note(uuid::Uuid::from_u128(17), &empty);
        assert_eq!(
            store.state.lock().unwrap().accounts.back().unwrap().account,
            before
        );
        store.retire_pane(uuid::Uuid::from_u128(17));
        assert_eq!(
            store.state.lock().unwrap().accounts.back().unwrap().account,
            before
        );
    }
    #[test]
    fn merge_preserves_codex_observation_and_marks_a_full_snapshot_partial() {
        let store = ClaudeStore::default();
        store.note(uuid::Uuid::from_u128(1), &report("1234567890abcdef".into()));
        assert_eq!(
            store.state.lock().unwrap().accounts[0].account.label,
            "Claude Code"
        );
        let mut unnamed = report("fedcba9876543210".into());
        unnamed.config_name = None;
        store.note(uuid::Uuid::from_u128(2), &unnamed);
        let codex = Account {
            key: "aaaaaaaaaaaaaaaa".into(),
            kind: "codex",
            label: "codex".into(),
            plan: None,
            source: "rollout",
            recorded_at_ms: Some(10),
            observed_at_ms: 20,
            windows: Vec::new(),
        };
        let base = Snapshot {
            version: 1,
            accounts: vec![codex.clone()],
            partial: false,
            scanning: false,
            observed_at_ms: 20,
        };
        let merged = store.merge(&base);
        assert_eq!(merged.accounts.len(), 3);
        assert_eq!(merged.accounts[0], codex);
        assert_eq!(merged.accounts[1].label, "Claude Code (profile)");
        assert_eq!(merged.accounts[2].label, "Claude Code (既定)");
        let full = Snapshot {
            accounts: vec![codex; sodashitsu_protocol::agent_usage_accounts::MAX_ACCOUNTS],
            ..base
        };
        let merged = store.merge(&full);
        assert!(merged.partial);
        assert_eq!(
            merged.accounts.len(),
            sodashitsu_protocol::agent_usage_accounts::MAX_ACCOUNTS
        );
    }
    #[test]
    fn partial_report_preserves_week_spend_and_previous_name() {
        use sodashitsu_protocol::agent_usage_report::Spend;
        let store = ClaudeStore::default();
        let pane = uuid::Uuid::from_u128(1);
        let mut full = report("1234567890abcdef".into());
        full.seven_day = Some(Window {
            used_percent: 70.0,
            resets_at_ms: Some(7000),
        });
        full.spend_limit = Some(Spend {
            used_percent: 35.0,
            resets_at_ms: Some(8000),
            used_usd: Some(3.5),
            limit_usd: Some(10.0),
        });
        store.note(pane, &full);
        let mut update = report("1234567890abcdef".into());
        update.config_name = None;
        update.five_hour.as_mut().unwrap().used_percent = 22.0;
        store.note(pane, &update);
        let state = store.state.lock().unwrap();
        let entry = state.accounts.front().unwrap();
        assert_eq!(entry.config_name.as_deref(), Some("profile"));
        assert_eq!(entry.account.windows.len(), 3);
        assert_eq!(entry.account.windows[0].used_percent, 22.0);
        assert_eq!(entry.account.windows[1].used_percent, 70.0);
        assert_eq!(entry.account.windows[2].used_usd, Some(3.5));
        assert_eq!(entry.account.windows[2].limit_usd, Some(10.0));
    }
    #[test]
    fn each_account_keeps_only_sixteen_distinct_panes() {
        let store = ClaudeStore::default();
        let report = report("1234567890abcdef".into());
        for number in 1..=17 {
            store.note(uuid::Uuid::from_u128(number), &report);
        }
        let state = store.state.lock().unwrap();
        assert_eq!(state.accounts[0].panes.len(), 16);
        assert_eq!(state.panes.len(), 16);
        assert!(!state.accounts[0].panes.contains(&uuid::Uuid::from_u128(1)));
    }
}
