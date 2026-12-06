//! Only IDs issued by the native summary runners may be explicitly resumed.
use super::record::{Key, SourceKey};
use crate::runtime::{Error, Result, storage::StateFiles};
use serde::{Deserialize, Serialize};
use sodashitsu_protocol::{
    agent_report::{Engine, SessionId},
    json::{Limits, encode, parse},
};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

pub(in crate::runtime) const FILE: &str = "summary-session-registry.json";
pub(in crate::runtime) const FILE_LIMIT: usize = 64 * 1024;
const MAX_SESSIONS: usize = 300;
const VERSION: u32 = 2;
const LIMITS: Limits = Limits {
    input_bytes: FILE_LIMIT,
    output_bytes: FILE_LIMIT,
    max_depth: 6,
    max_nodes: MAX_SESSIONS * 6 + 12,
};

#[derive(Default, Clone, PartialEq, Eq)]
pub(in crate::runtime) struct Registry {
    issued: Vec<Entry>,
}

#[derive(Clone, PartialEq, Eq)]
struct Entry {
    key: Key,
    generation: Uuid,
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
    generation: String,
}

impl Registry {
    pub(in crate::runtime) fn parse(bytes: &[u8]) -> Result<Self> {
        let parsed = parse(bytes, LIMITS).map_err(|_| Error::InvalidState)?;
        let wire: Wire = serde_json::from_value(parsed).map_err(|_| Error::InvalidState)?;
        if wire.schema_version != VERSION || wire.sessions.len() > MAX_SESSIONS {
            return Err(Error::InvalidState);
        }
        let mut issued = Vec::with_capacity(wire.sessions.len());
        for raw in wire.sessions {
            let key = Key {
                engine: Engine::parse(&raw.engine).ok_or(Error::InvalidState)?,
                session: SessionId::parse(&raw.session_id).ok_or(Error::InvalidState)?,
            };
            if !valid(&key) || issued.iter().any(|entry: &Entry| entry.key == key) {
                return Err(Error::InvalidState);
            }
            let generation = sodashitsu_protocol::pane_invocation::parse_id(&raw.generation)
                .ok_or(Error::InvalidState)?;
            issued.push(Entry { key, generation });
        }
        Ok(Self { issued })
    }

    pub(in crate::runtime) fn encode(&self) -> Result<String> {
        let wire = Wire {
            schema_version: VERSION,
            sessions: self
                .issued
                .iter()
                .map(|entry| WireKey {
                    engine: entry.key.engine.as_str().to_owned(),
                    session_id: entry.key.session.as_str().to_owned(),
                    generation: entry.generation.to_string(),
                })
                .collect(),
        };
        let value = serde_json::to_value(wire).map_err(|_| Error::Persistence)?;
        encode(&value, LIMITS).map_err(|_| Error::Persistence)
    }

    pub(in crate::runtime) fn generation(&self, key: &Key) -> Option<Uuid> {
        self.issued
            .iter()
            .find(|entry| &entry.key == key)
            .map(|entry| entry.generation)
    }

    pub(in crate::runtime) fn issue(
        &mut self,
        key: Key,
        generation: Uuid,
        active: &[Key],
    ) -> Result<()> {
        if !valid(&key)
            || generation.is_nil()
            || self.generation(&key).is_some()
            || active.contains(&key)
        {
            return Err(Error::InvalidInput);
        }
        if self.issued.len() == MAX_SESSIONS {
            let retired = self
                .issued
                .iter()
                .position(|entry| !active.contains(&entry.key))
                .ok_or(Error::Busy)?;
            self.issued.remove(retired);
        }
        self.issued.push(Entry { key, generation });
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
    generation: Uuid,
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
    pub(super) async fn confirm_issuance(
        &self,
        files: &StateFiles,
        key: &Key,
        generation: Uuid,
    ) -> Result<Option<tokio::sync::OwnedMutexGuard<()>>> {
        // Keep the registry stable until a response exposing this ID is flushed.
        let guard = self.changes.clone().lock_owned().await;
        let registry = files.load_summary_sessions().await?;
        Ok((registry.generation(key) == Some(generation)).then_some(guard))
    }

    pub(super) async fn claim(
        self: &Arc<Self>,
        files: &StateFiles,
        requested: Key,
        source: &SourceKey,
        in_use: bool,
    ) -> Result<Lease> {
        if source.matches_runner(&requested) || !valid(&requested) || in_use {
            return Err(Error::InvalidInput);
        }
        let _changes = self.changes.lock().await;
        let generation = files
            .load_summary_sessions()
            .await?
            .generation(&requested)
            .ok_or(Error::InvalidInput)?;
        let mut active = self.active.lock().map_err(|_| Error::Internal)?;
        if active.contains(&requested) {
            return Err(Error::Busy);
        }
        active.push(requested.clone());
        Ok(Lease {
            sessions: self.clone(),
            key: requested,
            generation,
        })
    }

    #[cfg(test)]
    pub(super) async fn record(
        self: &Arc<Self>,
        files: &StateFiles,
        issued: Key,
        admit: impl FnOnce() -> Result<()> + Send + 'static,
    ) -> Result<()> {
        self.record_current(files, issued, None, None, admit)
            .await
            .map(|_| ())
    }

    pub(super) async fn record_current(
        self: &Arc<Self>,
        files: &StateFiles,
        issued: Key,
        resumed: Option<&Lease>,
        idle: Option<Arc<crate::runtime::lifecycle::RunSendGate>>,
        admit: impl FnOnce() -> Result<()> + Send + 'static,
    ) -> Result<Uuid> {
        let changes = self.changes.clone().lock_owned().await;
        if let Some(lease) = resumed
            && (!Arc::ptr_eq(self, &lease.sessions) || lease.key != issued)
        {
            return Err(Error::InvalidInput);
        }
        let generation = match resumed {
            Some(lease) => lease.generation,
            None => sodashitsu_domain::new_id().map_err(|_| Error::Internal)?,
        };
        let active = self.active.lock().map_err(|_| Error::Internal)?.clone();
        files
            .record_summary_session(
                issued,
                generation,
                active,
                resumed.is_some(),
                changes,
                idle,
                admit,
            )
            .await?;
        Ok(generation)
    }
}

#[cfg(test)]
mod tests;
