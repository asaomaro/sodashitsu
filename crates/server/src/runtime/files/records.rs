use super::*;
use std::collections::BTreeMap;
pub(super) struct Scope {
    pub id: Id,
    pub owner: Verifier,
    pub binding: Binding,
    pub project: core::ProjectSpec,
    pub expires: u64,
    pub expires_utc: Expiry,
}
impl Scope {
    pub fn reply(&self) -> Result<ScopeReply> {
        ScopeReply::new(
            self.id,
            Id::parse(&self.binding.workspace.to_string()).map_err(core_error)?,
            core::ProjectDirectory::parse(&self.binding.project).map_err(core_error)?,
            self.expires_utc,
        )
        .map_err(core_error)
    }
}
pub(super) struct Document {
    pub id: Id,
    pub scope: Arc<Scope>,
    pub ticket: core::ReadTicket,
    pub expires: u64,
    pub state: core::State,
    pub effect: core::Effect,
    pub cleanup: bool,
    pub error: Option<core::ErrorCode>,
    pub version: Option<core::Version>,
    pub monitor: Option<sodashitsu_persist::operation::Cancellation>,
}
impl Document {
    pub fn new(id: Id, scope: Arc<Scope>, ticket: core::ReadTicket, expires: u64) -> Self {
        Self {
            id,
            scope,
            ticket,
            expires,
            state: core::State::Idle,
            effect: core::Effect::None,
            cleanup: false,
            error: None,
            version: None,
            monitor: None,
        }
    }
    pub fn status(&self) -> Result<WriteStatus> {
        WriteStatus::new(
            self.id,
            self.ticket.path().clone(),
            self.state,
            self.effect,
            self.cleanup,
            self.error,
            self.version.clone(),
        )
        .map_err(core_error)
    }
}
#[derive(Default)]
pub(super) struct Records {
    pub scopes: BTreeMap<uuid::Uuid, Arc<Scope>>,
    pub documents: BTreeMap<uuid::Uuid, Document>,
    pub closed: bool,
}
pub(super) struct Retired {
    pub _scopes: Vec<Arc<Scope>>,
    pub _documents: Vec<Document>,
}
impl Records {
    pub fn prune(&mut self, now: u64) -> Retired {
        let scope_ids: Vec<_> = self
            .scopes
            .iter()
            .filter(|(_, s)| s.expires <= now)
            .map(|(id, _)| *id)
            .collect();
        let document_ids: Vec<_> = self
            .documents
            .iter()
            .filter(|(_, d)| {
                d.expires <= now && (d.state == core::State::Idle || d.state.terminal())
            })
            .map(|(id, _)| *id)
            .collect();
        Retired {
            _scopes: scope_ids
                .into_iter()
                .filter_map(|id| self.scopes.remove(&id))
                .collect(),
            _documents: document_ids
                .into_iter()
                .filter_map(|id| self.documents.remove(&id))
                .collect(),
        }
    }
}
