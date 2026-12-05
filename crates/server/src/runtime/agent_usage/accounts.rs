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
    let mut bytes = Vec::new();
    File::open("/proc/sys/kernel/hostname")
        .ok()?
        .take(257)
        .read_to_end(&mut bytes)
        .ok()?;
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
fn window(raw: CodexLimitWindow, primary: bool) -> Window {
    let label = match raw.window_minutes {
        Some(value) if value == 300.0 => "5 時間".into(),
        Some(value) if value == 10080.0 => "週".into(),
        Some(value) if value <= 9_007_199_254_740_991.0 => format!("{} 分", value.round()),
        Some(_) if primary => "主の枠".into(),
        Some(_) => "副の枠".into(),
        None if primary => "主の枠".into(),
        None => "副の枠".into(),
    };
    Window {
        label,
        used_percent: raw.used_percent,
        resets_at_ms: raw.resets_at_ms.filter(|v| *v <= 9_007_199_254_740_991.0),
        window_minutes: raw.window_minutes.filter(|v| *v <= 9_007_199_254_740_991.0),
        used_usd: None,
        limit_usd: None,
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
                windows.push(window(primary, true));
            }
            if let Some(secondary) = limits.secondary {
                windows.push(window(secondary, false));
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
}
struct ClaudeAccount {
    key: String,
    config_name: Option<String>,
    account: Account,
    panes: std::collections::VecDeque<uuid::Uuid>,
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
        if !report.valid() || !report.has_quota() {
            return;
        }
        let Some(now) = now_ms() else {
            return;
        };
        let mut windows = Vec::new();
        let basic =
            |label: &str, minutes: f64, value: &sodashitsu_protocol::agent_usage_report::Window| {
                Window {
                    label: label.into(),
                    used_percent: value.used_percent,
                    resets_at_ms: value.resets_at_ms.map(|n| n as f64),
                    window_minutes: Some(minutes),
                    used_usd: None,
                    limit_usd: None,
                }
            };
        if let Some(value) = &report.five_hour {
            windows.push(basic("5 時間", 300.0, value));
        }
        if let Some(value) = &report.seven_day {
            windows.push(basic("週", 10080.0, value));
        }
        if let Some(value) = &report.spend_limit {
            windows.push(Window {
                label: "組織の枠".into(),
                used_percent: value.used_percent,
                resets_at_ms: value.resets_at_ms.map(|n| n as f64),
                window_minutes: None,
                used_usd: value.used_usd,
                limit_usd: value.limit_usd,
            });
        }
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        state.panes.retain(|(id, _)| *id != pane);
        for entry in &mut state.accounts {
            entry.panes.retain(|id| *id != pane);
        }
        if state.panes.len() >= 256 {
            if let Some((old, _)) = state.panes.pop_front() {
                for entry in &mut state.accounts {
                    entry.panes.retain(|id| *id != old);
                }
            }
        }
        state.panes.push_back((pane, report.config_key.clone()));
        if !state
            .accounts
            .iter()
            .any(|entry| entry.key == report.config_key)
        {
            if state.accounts.len() >= 16 {
                if let Some(old) = state.accounts.pop_front() {
                    state.panes.retain(|(_, key)| key != &old.key);
                }
            }
            state.accounts.push_back(ClaudeAccount {
                key: report.config_key.clone(),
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
            for entry in &mut state.accounts {
                entry.panes.retain(|id| *id != pane);
            }
        }
    }
    fn merge(&self, base: &Snapshot) -> Snapshot {
        let mut result = base.clone();
        let Ok(state) = self.state.lock() else {
            result.partial = true;
            return result;
        };
        let multiple = state.accounts.len() > 1;
        for entry in &state.accounts {
            if result.accounts.len() >= sodashitsu_protocol::agent_usage_accounts::MAX_ACCOUNTS {
                result.partial = true;
                break;
            }
            let mut account = entry.account.clone();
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
    fn report(key: String) -> Report {
        Report {
            session_id: uuid::Uuid::from_u128(123),
            config_key: key,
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
