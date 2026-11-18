//! Fifteen-minute observation/dedup window. Host still validates actual caller/current IO.
use crate::{Change, ChangeRequest, Error, OperationRef, Result, codec, id, limits, nonnil};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Accepted,
    Checking,
    Saving,
    Publishing,
    Succeeded,
    Failed,
    Cancelled,
    Unknown,
}
impl Status {
    fn terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Failed | Self::Cancelled | Self::Unknown
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveEffect {
    None,
    Replaced,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    Invalid,
    Changed,
    Busy,
    Unavailable,
    Expired,
    Unauthorized,
    SaveUnknown,
    CleanupIncomplete,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Record {
    runtime_id: Uuid,
    operation_id: Uuid,
    machine_id: Option<Uuid>,
    status: Status,
    error: Option<Failure>,
    save_effect: SaveEffect,
    cleanup_incomplete: bool,
    cancel_allowed: bool,
}
impl Record {
    pub fn reference(&self) -> OperationRef {
        OperationRef::new(self.runtime_id, self.operation_id).expect("validated reference")
    }
    pub fn machine_id(&self) -> Option<Uuid> {
        self.machine_id
    }
    pub fn status(&self) -> Status {
        self.status
    }
    pub fn error(&self) -> Option<Failure> {
        self.error
    }
    pub fn save_effect(&self) -> SaveEffect {
        self.save_effect
    }
    pub fn cleanup_incomplete(&self) -> bool {
        self.cleanup_incomplete
    }
    pub fn cancel_allowed(&self) -> bool {
        self.cancel_allowed
    }
    fn validate(&self) -> Result<()> {
        OperationRef::new(self.runtime_id, self.operation_id)?;
        if let Some(machine) = self.machine_id {
            nonnil(machine)?;
            if [self.runtime_id, self.operation_id].contains(&machine) {
                return Err(Error::Invalid);
            }
        }
        if self.cancel_allowed != matches!(self.status, Status::Accepted | Status::Checking) {
            return Err(Error::Invalid);
        }
        let valid = match self.status {
            Status::Accepted | Status::Checking | Status::Saving => {
                self.error.is_none()
                    && self.save_effect == SaveEffect::None
                    && !self.cleanup_incomplete
            }
            Status::Publishing | Status::Succeeded => {
                self.error.is_none()
                    && self.save_effect != SaveEffect::Unknown
                    && !self.cleanup_incomplete
            }
            Status::Failed => {
                self.error.is_some()
                    && self.save_effect == SaveEffect::None
                    && !self.cleanup_incomplete
            }
            Status::Cancelled => {
                self.error.is_none()
                    && self.save_effect == SaveEffect::None
                    && !self.cleanup_incomplete
            }
            Status::Unknown => self.error.is_some(),
        };
        if !valid {
            return Err(Error::Invalid);
        }
        Ok(())
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        self.validate()?;
        codec::encode(self, codec::budget(32 * 1024, 4, 64))
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            runtime_id: String,
            operation_id: String,
            machine_id: Option<String>,
            status: Status,
            error: Option<Failure>,
            save_effect: SaveEffect,
            cleanup_incomplete: bool,
            cancel_allowed: bool,
        }
        // Option fields are nullable but still required in the exact public shape.
        let v: serde_json::Value = codec::parse(bytes, codec::budget(32 * 1024, 4, 64))?;
        codec::keys(
            &v,
            &[
                "runtime_id",
                "operation_id",
                "machine_id",
                "status",
                "error",
                "save_effect",
                "cleanup_incomplete",
                "cancel_allowed",
            ],
        )?;
        let raw: Raw = serde_json::from_value(v).map_err(|_| Error::Invalid)?;
        let result = Self {
            runtime_id: id(&raw.runtime_id)?,
            operation_id: id(&raw.operation_id)?,
            machine_id: raw.machine_id.as_deref().map(id).transpose()?,
            status: raw.status,
            error: raw.error,
            save_effect: raw.save_effect,
            cleanup_incomplete: raw.cleanup_incomplete,
            cancel_allowed: raw.cancel_allowed,
        };
        result.validate()?;
        Ok(result)
    }
}
struct Entry {
    owner: [u8; 32],
    request: ChangeRequest,
    record: Record,
    expires: u64,
    cancel_requested: bool,
    settled: bool,
}
/// An identity key is not a grant. Call only after the host's actual Auth/CallerGrant check.
pub struct Book {
    runtime_id: Uuid,
    entries: Vec<Entry>,
}
pub struct Admission {
    pub record: Record,
    pub fresh: bool,
}
impl Book {
    pub fn new(runtime_id: Uuid) -> Result<Self> {
        nonnil(runtime_id)?;
        Ok(Self {
            runtime_id,
            entries: Vec::new(),
        })
    }
    fn current(&self, reference: OperationRef) -> Result<()> {
        if reference.runtime_id() != self.runtime_id {
            return Err(Error::Changed);
        }
        Ok(())
    }
    fn entry(&mut self, owner: &[u8; 32], reference: OperationRef) -> Result<&mut Entry> {
        self.current(reference)?;
        self.entries
            .iter_mut()
            .find(|e| &e.owner == owner && e.request.reference() == reference)
            .ok_or(Error::Changed)
    }
    /// Reap only terminal jobs whose real resources have settled. Active jobs pin capacity.
    pub fn reap(&mut self, now: u64) {
        self.entries
            .retain(|e| !(now >= e.expires && e.record.status.terminal() && e.settled));
    }
    pub fn accept(
        &mut self,
        owner: [u8; 32],
        request: ChangeRequest,
        add_machine_id: Option<Uuid>,
        now: u64,
    ) -> Result<Admission> {
        self.current(request.reference())?;
        if let Some(entry) = self
            .entries
            .iter()
            .find(|e| e.owner == owner && e.request.reference() == request.reference())
        {
            if now >= entry.expires {
                return Err(Error::Changed);
            }
            if entry.request != request {
                return Err(Error::Conflict);
            }
            return Ok(Admission {
                record: entry.record.clone(),
                fresh: false,
            });
        }
        self.reap(now);
        if self.entries.len() >= limits::RECORDS
            || self.entries.iter().filter(|e| e.owner == owner).count() >= limits::OWNER_RECORDS
        {
            return Err(Error::Limit);
        }
        let machine_id = match request.change() {
            Change::Add { .. } => Some(nonnil(add_machine_id.ok_or(Error::Invalid)?)?),
            _ => {
                if add_machine_id.is_some() {
                    return Err(Error::Invalid);
                }
                request.change().machine_id()
            }
        };
        if machine_id == Some(request.expected_revision()) {
            return Err(Error::Invalid);
        }
        let reference = request.reference();
        let record = Record {
            runtime_id: reference.runtime_id(),
            operation_id: reference.operation_id(),
            machine_id,
            status: Status::Accepted,
            error: None,
            save_effect: SaveEffect::None,
            cleanup_incomplete: false,
            cancel_allowed: true,
        };
        record.validate()?;
        let expires = now.checked_add(limits::RECEIPT_MS).ok_or(Error::Limit)?;
        self.entries.push(Entry {
            owner,
            request,
            record: record.clone(),
            expires,
            cancel_requested: false,
            settled: false,
        });
        Ok(Admission {
            record,
            fresh: true,
        })
    }
    pub fn observe(
        &mut self,
        owner: &[u8; 32],
        reference: OperationRef,
        now: u64,
    ) -> Result<Record> {
        let e = self.entry(owner, reference)?;
        if now >= e.expires {
            return Err(Error::Changed);
        }
        Ok(e.record.clone())
    }
    pub fn request_cancel(
        &mut self,
        owner: &[u8; 32],
        reference: OperationRef,
        now: u64,
    ) -> Result<Record> {
        let e = self.entry(owner, reference)?;
        if now >= e.expires || !e.record.cancel_allowed {
            return Err(Error::Changed);
        }
        e.cancel_requested = true;
        Ok(e.record.clone())
    }
    pub fn cancellation_requested(
        &mut self,
        owner: &[u8; 32],
        reference: OperationRef,
    ) -> Result<bool> {
        Ok(self.entry(owner, reference)?.cancel_requested)
    }
    pub fn checking(&mut self, owner: &[u8; 32], reference: OperationRef) -> Result<()> {
        let e = self.entry(owner, reference)?;
        if e.record.status != Status::Accepted || e.cancel_requested {
            return Err(Error::Changed);
        }
        e.record.status = Status::Checking;
        Ok(())
    }
    /// Seal cancellation before starting actual save IO. Its result must still be adopted.
    pub fn saving(&mut self, owner: &[u8; 32], reference: OperationRef) -> Result<()> {
        let e = self.entry(owner, reference)?;
        if e.record.status != Status::Checking || e.cancel_requested {
            return Err(Error::Changed);
        }
        e.record.status = Status::Saving;
        e.record.cancel_allowed = false;
        Ok(())
    }
    /// Host publishes known replaced bytes even when caller/logout races after commit.
    pub fn publish(
        &mut self,
        owner: &[u8; 32],
        reference: OperationRef,
        effect: SaveEffect,
    ) -> Result<()> {
        let e = self.entry(owner, reference)?;
        if e.record.status != Status::Saving
            && !(e.record.status == Status::Checking
                && effect == SaveEffect::None
                && !e.cancel_requested)
        {
            return Err(Error::Changed);
        }
        e.record.cancel_allowed = false;
        e.record.save_effect = effect;
        if effect == SaveEffect::Unknown {
            e.record.status = Status::Unknown;
            e.record.error = Some(Failure::SaveUnknown);
        } else {
            e.record.status = Status::Publishing;
        }
        Ok(())
    }
    pub fn cancelled(&mut self, owner: &[u8; 32], reference: OperationRef) -> Result<()> {
        let e = self.entry(owner, reference)?;
        if !matches!(e.record.status, Status::Accepted | Status::Checking) || !e.cancel_requested {
            return Err(Error::Changed);
        }
        e.record.status = Status::Cancelled;
        e.record.cancel_allowed = false;
        Ok(())
    }
    pub fn succeed(&mut self, owner: &[u8; 32], reference: OperationRef) -> Result<()> {
        let e = self.entry(owner, reference)?;
        if e.record.status != Status::Publishing {
            return Err(Error::Changed);
        }
        e.record.status = Status::Succeeded;
        Ok(())
    }
    pub fn fail(
        &mut self,
        owner: &[u8; 32],
        reference: OperationRef,
        error: Failure,
        effect: SaveEffect,
        cleanup_incomplete: bool,
    ) -> Result<()> {
        let e = self.entry(owner, reference)?;
        if e.record.status.terminal() {
            return Err(Error::Changed);
        }
        // Known persistence is irreversible; a later failure cannot erase that effect.
        if e.record.save_effect != SaveEffect::None && effect != e.record.save_effect {
            return Err(Error::Invalid);
        }
        e.record.status =
            if error == Failure::SaveUnknown || effect != SaveEffect::None || cleanup_incomplete {
                Status::Unknown
            } else {
                Status::Failed
            };
        e.record.error = Some(error);
        e.record.save_effect = effect;
        e.record.cleanup_incomplete = cleanup_incomplete;
        e.record.cancel_allowed = false;
        Ok(())
    }
    pub fn settled(&mut self, owner: &[u8; 32], reference: OperationRef) -> Result<()> {
        let e = self.entry(owner, reference)?;
        if !e.record.status.terminal() {
            return Err(Error::Changed);
        }
        e.settled = true;
        Ok(())
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
