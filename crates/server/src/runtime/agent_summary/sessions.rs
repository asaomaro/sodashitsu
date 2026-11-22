//! Only IDs issued by the native summary runners may be explicitly resumed.
use super::record::Key;
use crate::runtime::{Error, Result, storage::StateFiles};
use serde::{Deserialize, Serialize};
use sodashitsu_protocol::{
    agent_report::{Engine, SessionId},
    json::{Limits, encode, parse},
};
use std::sync::{Arc, Mutex};

pub(in crate::runtime) const FILE: &str = "summary-session-registry.json";
pub(in crate::runtime) const FILE_LIMIT: usize = 64 * 1024;
const MAX_SESSIONS: usize = 300;
const LIMITS: Limits = Limits {
    input_bytes: FILE_LIMIT,
    output_bytes: FILE_LIMIT,
    max_depth: 6,
    max_nodes: MAX_SESSIONS * 4 + 12,
};

#[derive(Default, Clone, PartialEq, Eq)]
pub(in crate::runtime) struct Registry {
    issued: Vec<Key>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    schema_version: u32,
    sessions: Vec<WireKey>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WireKey {
    engine: String,
    session_id: String,
}

impl Registry {
    pub(in crate::runtime) fn parse(bytes: &[u8]) -> Result<Self> {
        let parsed = parse(bytes, LIMITS).map_err(|_| Error::InvalidState)?;
        let wire: Wire = serde_json::from_value(parsed).map_err(|_| Error::InvalidState)?;
        if wire.schema_version != 1 || wire.sessions.len() > MAX_SESSIONS {
            return Err(Error::InvalidState);
        }
        let mut issued = Vec::with_capacity(wire.sessions.len());
        for raw in wire.sessions {
            let key = Key {
                engine: Engine::parse(&raw.engine).ok_or(Error::InvalidState)?,
                session: SessionId::parse(&raw.session_id).ok_or(Error::InvalidState)?,
            };
            if !valid(&key) || issued.contains(&key) {
                return Err(Error::InvalidState);
            }
            issued.push(key);
        }
        Ok(Self { issued })
    }

    pub(in crate::runtime) fn encode(&self) -> Result<String> {
        let wire = Wire {
            schema_version: 1,
            sessions: self
                .issued
                .iter()
                .map(|key| WireKey {
                    engine: key.engine.as_str().to_owned(),
                    session_id: key.session.as_str().to_owned(),
                })
                .collect(),
        };
        let value = serde_json::to_value(wire).map_err(|_| Error::Persistence)?;
        encode(&value, LIMITS).map_err(|_| Error::Persistence)
    }

    pub(in crate::runtime) fn contains(&self, key: &Key) -> bool {
        self.issued.contains(key)
    }

    pub(in crate::runtime) fn issue(&mut self, key: Key, active: &[Key]) -> Result<()> {
        if !valid(&key) || self.contains(&key) || active.contains(&key) {
            return Err(Error::InvalidInput);
        }
        if self.issued.len() == MAX_SESSIONS {
            let retired = self
                .issued
                .iter()
                .position(|entry| !active.contains(entry))
                .ok_or(Error::Busy)?;
            self.issued.remove(retired);
        }
        self.issued.push(key);
        Ok(())
    }
}

fn valid(key: &Key) -> bool {
    valid_dedicated_id(key.engine, &key.session)
}

pub(super) fn valid_dedicated_id(engine: Engine, id: &SessionId) -> bool {
    match engine {
        Engine::Claude => sodashitsu_protocol::pane_invocation::parse_id(id.as_str()).is_some(),
        Engine::Codex => id.as_str().as_bytes()[0].is_ascii_alphanumeric(),
    }
}

#[derive(Default)]
pub(super) struct Sessions {
    active: Mutex<Vec<Key>>,
    changes: Arc<tokio::sync::Mutex<()>>,
}

pub(super) struct Lease {
    sessions: Arc<Sessions>,
    key: Key,
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut active = self
            .sessions
            .active
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        active.retain(|key| key != &self.key);
    }
}

impl Sessions {
    pub(super) async fn claim(
        self: &Arc<Self>,
        files: &StateFiles,
        requested: Key,
        source: &Key,
        in_use: bool,
    ) -> Result<Lease> {
        if &requested == source || !valid(&requested) || in_use {
            return Err(Error::InvalidInput);
        }
        let _changes = self.changes.lock().await;
        if !files.load_summary_sessions().await?.contains(&requested) {
            return Err(Error::InvalidInput);
        }
        let mut active = self.active.lock().map_err(|_| Error::Internal)?;
        if active.contains(&requested) {
            return Err(Error::Busy);
        }
        active.push(requested.clone());
        Ok(Lease {
            sessions: self.clone(),
            key: requested,
        })
    }

    #[cfg(test)]
    pub(super) async fn record(
        self: &Arc<Self>,
        files: &StateFiles,
        issued: Key,
        admit: impl FnOnce() -> Result<()> + Send + 'static,
    ) -> Result<()> {
        self.record_current(files, issued, None, None, admit).await
    }

    pub(super) async fn record_current(
        self: &Arc<Self>,
        files: &StateFiles,
        issued: Key,
        resumed: Option<&Lease>,
        idle: Option<Arc<crate::runtime::lifecycle::RunSendGate>>,
        admit: impl FnOnce() -> Result<()> + Send + 'static,
    ) -> Result<()> {
        let changes = self.changes.clone().lock_owned().await;
        if let Some(lease) = resumed
            && (!Arc::ptr_eq(self, &lease.sessions) || lease.key != issued)
        {
            return Err(Error::InvalidInput);
        }
        let active = self.active.lock().map_err(|_| Error::Internal)?.clone();
        files
            .record_summary_session(issued, active, resumed.is_some(), changes, idle, admit)
            .await
    }
}

#[cfg(test)]
mod tests;
