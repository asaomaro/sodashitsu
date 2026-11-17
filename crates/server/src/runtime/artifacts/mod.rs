//! Transient artifact references. Only real current run/binding guards admit IO.
mod body;
mod open;
mod owner;
mod targets;
use super::{
    Error, Result, displays,
    lifecycle::{Clients, Status},
    panes::Source,
    storage::StateFiles,
};
use serde_json::{Value, json};
use sodashitsu_artifacts::{Close, Id, IoOwner, Open, SelectedFile, Token, limits};
use sodashitsu_extension_host::{
    controller::{
        ports::{BusinessError, RunContext},
        runtime::Clock,
    },
    registration::Allow,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
use targets::Target;
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;
struct Entry {
    id: Uuid,
    target: Target,
    file: Arc<SelectedFile>,
    expires: u64,
    kind: sodashitsu_artifacts::Kind,
    stamp: sodashitsu_artifacts::Stamp,
}
struct Reservation {
    target: Target,
    cancelled: bool,
    deadline: u64,
}
struct Rate {
    since: u64,
    count: u32,
}
#[derive(Default)]
struct State {
    entries: BTreeMap<Token, Entry>,
    pending: BTreeMap<Uuid, Reservation>,
    rates: BTreeMap<String, Rate>,
    closed: bool,
    streams: BTreeMap<Uuid, body::Slot>,
}
impl State {
    fn retire(&mut self, token: &Token) -> Option<Entry> {
        let entry = self.entries.remove(token)?;
        self.streams.retain(|_, slot| slot.entry != entry.id);
        Some(entry)
    }
}
pub(super) struct Broker {
    source: Source,
    clients: Arc<Clients>,
    displays: Arc<displays::Broker>,
    clock: Arc<dyn Clock>,
    state: Mutex<State>,
    io: Arc<IoOwner>,
    send: mpsc::Sender<open::Job>,
    worker: OnceLock<owner::Owner>,
    // Started IO retains the same server lease even if its caller vanishes.
    _files: Arc<StateFiles>,
    #[cfg(all(test, target_os = "linux"))]
    gate: Mutex<Option<Arc<tests::Gate>>>,
    #[cfg(all(test, target_os = "linux"))]
    head_gate: Mutex<Option<Arc<tests::Gate>>>,
    #[cfg(all(test, target_os = "linux"))]
    read_gate: Mutex<Option<Arc<tests::Gate>>>,
}
fn business(error: Error) -> BusinessError {
    let (code, message) = match error {
        Error::InvalidInput => ("invalid_params", "成果物の指定が不正です"),
        Error::Busy => ("display_busy", "成果物の処理が混雑しています"),
        Error::Unsupported => ("unsupported", "成果物の配信はこの環境で使えません"),
        Error::Internal | Error::ShutdownIncomplete => ("internal", "成果物の処理に失敗しました"),
        _ => ("not_found", "成果物または現在の表示対象が利用できません"),
    };
    BusinessError::new(code, message)
}
fn core(error: sodashitsu_artifacts::Error) -> Error {
    use sodashitsu_artifacts::Error as E;
    match error {
        E::Invalid | E::Limit => Error::InvalidInput,
        E::Busy => Error::Busy,
        E::Unsupported => Error::Unsupported,
        E::Internal => Error::Internal,
        E::Entropy => Error::Internal,
        _ => Error::NotFound,
    }
}
impl Broker {
    pub fn new(
        source: Source,
        clients: Arc<Clients>,
        displays: Arc<displays::Broker>,
        clock: Arc<dyn Clock>,
        files: Arc<StateFiles>,
    ) -> Result<Arc<Self>> {
        let (send, receive) = mpsc::channel(limits::OPEN_ACTIVE);
        let broker = Arc::new(Self {
            source,
            clients,
            displays,
            clock,
            state: Mutex::new(State::default()),
            io: IoOwner::new().map_err(core)?,
            send,
            worker: OnceLock::new(),
            _files: files,
            #[cfg(all(test, target_os = "linux"))]
            gate: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            head_gate: Mutex::new(None),
            #[cfg(all(test, target_os = "linux"))]
            read_gate: Mutex::new(None),
        });
        broker
            .worker
            .set(owner::Owner::start(&broker, receive))
            .map_err(|_| Error::Internal)?;
        Ok(broker)
    }
    fn now(&self) -> u64 {
        self.clock.monotonic_ms()
    }
    pub async fn handle(
        self: &Arc<Self>,
        context: &RunContext,
        request: &sodashitsu_extension_host::request::Request,
    ) -> std::result::Result<Option<Value>, BusinessError> {
        match request.method() {
            "artifact.open" => {
                if !cfg!(target_os = "linux") {
                    return Err(business(Error::Unsupported));
                }
                let input = Open::from_value(request.params().cloned().unwrap_or(Value::Null))
                    .map_err(|e| business(core(e)))?;
                self.open(context, input).await.map(Some).map_err(business)
            }
            "artifact.close" => {
                let input = Close::from_value(request.params().cloned().unwrap_or(Value::Null))
                    .map_err(|e| business(core(e)))?;
                self.close(context, input.token())
                    .map(|()| Some(json!({})))
                    .map_err(business)
            }
            _ => Ok(None),
        }
    }
    fn close(&self, context: &RunContext, token: &Token) -> Result<()> {
        let retired = context
            .authority
            .with_scoped_panes(|_| {
                let mut state = self.state.lock().map_err(|_| Error::Internal)?;
                Ok::<_, Error>(
                    if state
                        .entries
                        .get(token)
                        .is_some_and(|e| e.target.run() == context.authority.run_id().as_str())
                    {
                        state.retire(token)
                    } else {
                        None
                    },
                )
            })
            .map_err(|_| Error::Unauthorized)??;
        drop(retired);
        Ok(())
    }
    pub fn stopped(&self, context: &RunContext) {
        let retired = (|| -> Result<Vec<Entry>> {
            let mut state = self.state.lock().map_err(|_| Error::Internal)?;
            let run = context.authority.run_id().as_str();
            let keys: Vec<_> = state
                .entries
                .iter()
                .filter(|(_, v)| v.target.run() == run)
                .map(|(k, _)| k.clone())
                .collect();
            let retired = keys
                .into_iter()
                .filter_map(|key| state.retire(&key))
                .collect();
            for pending in state.pending.values_mut().filter(|p| p.target.run() == run) {
                pending.cancelled = true;
            }
            state.rates.remove(run);
            Ok(retired)
        })();
        match retired {
            Ok(retired) => drop(retired),
            Err(_) => self.clients.fault(),
        }
    }
    pub async fn shutdown(&self) -> Result<()> {
        let worker = match self.worker.get() {
            Some(worker) => worker.shutdown().await,
            None => Ok(()),
        };
        let io = self
            .io
            .shutdown()
            .await
            .map_err(|_| Error::ShutdownIncomplete);
        worker.and(io)
    }
    fn cancel_all(&self) -> Result<()> {
        let retired = {
            let mut state = self.state.lock().map_err(|_| Error::Internal)?;
            state.closed = true;
            for p in state.pending.values_mut() {
                p.cancelled = true;
            }
            state.rates.clear();
            state.streams.clear();
            std::mem::take(&mut state.entries)
        };
        drop(retired);
        Ok(())
    }
    fn sweep(&self) -> Result<()> {
        let (entries, pending) = {
            let state = self.state.lock().map_err(|_| Error::Internal)?;
            (
                state
                    .entries
                    .iter()
                    .map(|(key, entry)| (key.clone(), entry.target.clone(), entry.expires))
                    .collect::<Vec<_>>(),
                state
                    .pending
                    .iter()
                    .map(|(id, p)| (*id, p.target.clone(), p.deadline))
                    .collect::<Vec<_>>(),
            )
        };
        for (token, target, expires) in entries {
            if expires <= self.now() || self.with_target(&target, |_| Ok(())).is_err() {
                let retired = self
                    .state
                    .lock()
                    .map_err(|_| Error::Internal)?
                    .retire(&token);
                drop(retired);
            }
        }
        for (id, target, deadline) in pending {
            if (deadline <= self.now() || self.with_target(&target, |_| Ok(())).is_err())
                && let Some(p) = self
                    .state
                    .lock()
                    .map_err(|_| Error::Internal)?
                    .pending
                    .get_mut(&id)
            {
                p.cancelled = true;
            }
        }
        self.state
            .lock()
            .map_err(|_| Error::Internal)?
            .rates
            .retain(|_, r| self.now().saturating_sub(r.since) < 1000);
        let now = self.now();
        self.state
            .lock()
            .map_err(|_| Error::Internal)?
            .streams
            .retain(|_, slot| {
                now.saturating_sub(slot.started) < limits::STREAM_TIMEOUT_MS
                    && now.saturating_sub(slot.progress) < limits::IO_TIMEOUT_MS
            });
        Ok(())
    }
}
#[cfg(all(test, target_os = "linux"))]
mod tests;
