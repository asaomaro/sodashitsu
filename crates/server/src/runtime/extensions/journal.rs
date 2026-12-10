//! Bounded, in-memory observations of accepted current management intents.
//! The core tracker owns IO; this journal never cancels or replays it.
use super::super::{Error, Result};
use super::{Change, package_management, registration};
use crate::auth::{Secret, Verifier, verifier};
use serde_json::{Value, json};
use sodashitsu_extension_host::{
    controller::actions::{WriteProgress, WriteTicket},
    store::StoreError,
};
use sodashitsu_extension_package::managed::{PackageMonitor, PackageResult};
use sodashitsu_persist::TargetEffect;
use std::{
    collections::BTreeMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use uuid::Uuid;
const RECORDS: usize = 32;
const RETENTION: Duration = Duration::from_secs(300);
enum State {
    Queued,
    Starting,
    Interrupted,
    Rejected {
        error: Error,
        at: Instant,
    },
    Write(WriteTicket),
    Package {
        ticket: WriteTicket,
        monitor: PackageMonitor,
    },
}
enum Intent {
    Control(Change),
    Registration(registration::Descriptor),
    Package(package_management::Descriptor),
}
impl Intent {
    fn value(&self) -> Value {
        match self {
            Self::Control(change) => serde_json::to_value(change).expect("control serialization"),
            Self::Registration(descriptor) => descriptor.value(),
            Self::Package(descriptor) => descriptor.value(),
        }
    }
    fn is_registration(&self) -> bool {
        matches!(self, Self::Registration(_))
    }
}
struct Record {
    owner: Verifier,
    key: String,
    digest: String,
    change: Intent,
    state: State,
}
#[derive(Default)]
pub(super) struct Journal {
    records: Mutex<BTreeMap<Uuid, Record>>,
}
impl Record {
    fn terminal_at(&self) -> Option<Instant> {
        match &self.state {
            State::Rejected { at, .. } => Some(*at),
            State::Write(ticket) | State::Package { ticket, .. }
                if ticket.progress().is_final() =>
            {
                ticket.completed_at()
            }
            _ => None,
        }
    }
    fn value(&self, id: Uuid) -> Value {
        let (status, changed, error, effect, cleanup) = match &self.state {
            State::Queued => ("queued", None, None, TargetEffect::None, false),
            State::Starting => ("running", None, None, TargetEffect::Unknown, false),
            State::Interrupted => ("uncertain", None, None, TargetEffect::Unknown, false),
            State::Rejected { error, .. } => (
                "rejected",
                None,
                Some(error_code(*error)),
                TargetEffect::None,
                false,
            ),
            State::Write(ticket) | State::Package { ticket, .. } => match ticket.progress() {
                WriteProgress::Running => ("running", None, None, TargetEffect::Unknown, false),
                WriteProgress::Uncertain => ("uncertain", None, None, TargetEffect::Unknown, false),
                WriteProgress::Finished(Ok(report)) => (
                    "succeeded",
                    Some(report.changed),
                    None,
                    if report.changed {
                        TargetEffect::Replaced
                    } else {
                        TargetEffect::None
                    },
                    false,
                ),
                WriteProgress::Finished(Err(error)) => {
                    let (code, effect, cleanup) = store_error(error);
                    ("failed", None, Some(code), effect, cleanup)
                }
                WriteProgress::Cancelled(settled) => (
                    "cancelled",
                    None,
                    Some("cancelled"),
                    settled.effect,
                    settled.cleanup_incomplete,
                ),
                WriteProgress::TimedOut(settled) => (
                    "timed_out",
                    None,
                    Some("timed_out"),
                    settled.effect,
                    settled.cleanup_incomplete,
                ),
            },
        };
        let write_id = match &self.state {
            State::Write(ticket) | State::Package { ticket, .. } => Some(ticket.id().as_str()),
            _ => None,
        };
        let effect = match effect {
            TargetEffect::None => "none",
            TargetEffect::Unknown => "unknown",
            TargetEffect::Replaced => "replaced",
        };
        let mut value = json!({"operation_id":id,"write_id":write_id,"key":self.key,"digest":self.digest,"change":self.change.value(),
            "status":status,"changed":changed,"error":error,"effect":effect,"cleanup_incomplete":cleanup});
        if matches!(&self.change, Intent::Package(_)) {
            let (artifact, result) = match &self.state {
                State::Package { monitor, .. } => {
                    let artifact = monitor.artifact.as_ref().map(|a| a.snapshot());
                    let result = if status == "succeeded" {
                        monitor.result().map(|r| match r {
                            PackageResult::Install(report) => {
                                serde_json::to_value(report).expect("report")
                            }
                            PackageResult::Change(report) => {
                                serde_json::to_value(report).expect("report")
                            }
                        })
                    } else {
                        None
                    };
                    (artifact, result)
                }
                _ => (None, None),
            };
            value["artifact"] = json!(artifact);
            value["result"] = json!(result);
        }
        value
    }
}
fn store_error(error: StoreError) -> (&'static str, TargetEffect, bool) {
    let code = match error {
        StoreError::Persistence(error) => {
            let code = if error.kind == sodashitsu_persist::Kind::ConditionChanged {
                "configuration_changed"
            } else {
                "persistence_failed"
            };
            return (code, error.effect, error.cleanup_incomplete);
        }
        StoreError::Busy => "busy",
        StoreError::ApprovalUnreadable => "approval_unreadable",
        StoreError::ApprovalInvalid => "approval_invalid",
        StoreError::ApprovalChanged => "approval_changed",
        StoreError::StateUnreadable => "state_unreadable",
        StoreError::StateInvalid => "state_invalid",
        StoreError::InvalidInput => "invalid_input",
        StoreError::TooLarge => "input_limit",
        StoreError::StateLimit => "state_limit",
        StoreError::ConfigurationInvalid => "configuration_invalid",
        StoreError::ConfigurationUnreadable => "configuration_unreadable",
        StoreError::ConfigurationUnsafe => "configuration_unsafe",
        StoreError::ConfigurationChanged => "configuration_changed",
        StoreError::EntryExists => "entry_exists",
        StoreError::EntryMissing => "entry_missing",
    };
    (code, TargetEffect::None, false)
}
fn error_code(error: Error) -> &'static str {
    match error {
        Error::Busy => "busy",
        Error::Closed => "closed",
        Error::Unauthorized => "unauthorized",
        Error::Conflict => "conflict",
        Error::NotFound => "not_found",
        Error::InvalidInput => "invalid_input",
        Error::Unavailable => "unavailable",
        _ => "internal",
    }
}
impl Journal {
    fn prune(records: &mut BTreeMap<Uuid, Record>, now: Instant) {
        records.retain(|_, r| {
            r.terminal_at()
                .is_none_or(|at| now.saturating_duration_since(at) < RETENTION)
        });
    }
    pub fn reserve(
        &self,
        secret: &Secret,
        id: Uuid,
        key: &str,
        digest: sodashitsu_extension_host::trust::Digest,
        change: Change,
    ) -> Result<()> {
        self.reserve_intent(secret, id, key, digest.to_hex(), Intent::Control(change))
    }
    pub fn reserve_registration(
        &self,
        secret: &Secret,
        request: &registration::EditRequest,
    ) -> Result<()> {
        let descriptor = request.descriptor()?;
        let key = descriptor.key();
        self.reserve_intent(
            secret,
            request.operation_id,
            &key,
            request.version.as_hex().to_owned(),
            Intent::Registration(descriptor),
        )
    }
    pub fn reserve_package(
        &self,
        secret: &Secret,
        request: &package_management::Request,
        descriptor: package_management::Descriptor,
    ) -> Result<()> {
        self.reserve_intent(
            secret,
            request.operation_id,
            &request.key,
            request.digest.to_hex(),
            Intent::Package(descriptor),
        )
    }
    fn reserve_intent(
        &self,
        secret: &Secret,
        id: Uuid,
        key: &str,
        digest: String,
        change: Intent,
    ) -> Result<()> {
        let mut records = self.records.lock().unwrap_or_else(|p| p.into_inner());
        Self::prune(&mut records, Instant::now());
        if records.contains_key(&id) {
            return Err(Error::Conflict);
        }
        if records.len() >= RECORDS {
            let oldest = records
                .iter()
                .filter_map(|(id, r)| r.terminal_at().map(|at| (*id, at)))
                .min_by_key(|(_, at)| *at)
                .map(|(id, _)| id);
            if let Some(id) = oldest {
                records.remove(&id);
            } else {
                return Err(Error::Busy);
            }
        }
        records.insert(
            id,
            Record {
                owner: verifier(secret),
                key: key.to_owned(),
                digest,
                change,
                state: State::Queued,
            },
        );
        Ok(())
    }
    pub fn begin(&self, id: Uuid) -> Result<()> {
        let mut records = self.records.lock().unwrap_or_else(|p| p.into_inner());
        let record = records.get_mut(&id).ok_or(Error::OutcomeUnknown)?;
        if !matches!(record.state, State::Queued) {
            return Err(Error::OutcomeUnknown);
        }
        record.state = State::Starting;
        Ok(())
    }
    pub fn attach(&self, id: Uuid, ticket: WriteTicket) -> Result<()> {
        let mut records = self.records.lock().unwrap_or_else(|p| p.into_inner());
        let record = records.get_mut(&id).ok_or(Error::OutcomeUnknown)?;
        if !matches!(record.state, State::Starting) {
            return Err(Error::OutcomeUnknown);
        }
        record.state = State::Write(ticket);
        Ok(())
    }
    pub fn attach_package(
        &self,
        id: Uuid,
        ticket: WriteTicket,
        monitor: PackageMonitor,
    ) -> Result<()> {
        let mut records = self.records.lock().unwrap_or_else(|p| p.into_inner());
        let record = records.get_mut(&id).ok_or(Error::OutcomeUnknown)?;
        if !matches!(record.state, State::Starting) {
            return Err(Error::OutcomeUnknown);
        }
        record.state = State::Package { ticket, monitor };
        Ok(())
    }
    /// Only callers which know no core write was admitted may reject Starting.
    pub fn reject_before_write(&self, id: Uuid, error: Error) {
        let mut records = self.records.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(record) = records.get_mut(&id)
            && matches!(record.state, State::Queued | State::Starting)
        {
            record.state = State::Rejected {
                error,
                at: Instant::now(),
            };
        }
    }
    pub fn reject_queued(&self, id: Uuid, error: Error) {
        let mut records = self.records.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(record) = records.get_mut(&id)
            && matches!(record.state, State::Queued)
        {
            record.state = State::Rejected {
                error,
                at: Instant::now(),
            };
        }
    }
    pub fn interrupt(&self) {
        let mut records = self.records.lock().unwrap_or_else(|p| p.into_inner());
        for record in records.values_mut() {
            match record.state {
                State::Queued => {
                    record.state = State::Rejected {
                        error: Error::Closed,
                        at: Instant::now(),
                    }
                }
                State::Starting => record.state = State::Interrupted,
                _ => {}
            }
        }
    }
    pub fn get(&self, secret: &Secret, id: Uuid) -> Result<Value> {
        self.get_domain(secret, id, false)
    }
    pub fn get_registration(&self, secret: &Secret, id: Uuid) -> Result<Value> {
        self.get_domain(secret, id, true)
    }
    fn get_domain(&self, secret: &Secret, id: Uuid, registration: bool) -> Result<Value> {
        let mut records = self.records.lock().unwrap_or_else(|p| p.into_inner());
        Self::prune(&mut records, Instant::now());
        let record = records
            .get(&id)
            .filter(|r| r.owner == verifier(secret) && r.change.is_registration() == registration)
            .ok_or(Error::NotFound)?;
        let value = record.value(id);
        if matches!(&record.change, Intent::Package(_))
            && serde_json::to_vec(&value)
                .map_err(|_| Error::Internal)?
                .len()
                > 16 * 1024
        {
            return Err(Error::ObservationLimit);
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_extension_host::trust::Digest;
    fn id(n: u128) -> Uuid {
        Uuid::from_u128(0x00000000000040008000000000000000 + n)
    }
    fn digest() -> Digest {
        Digest::from_hex(&"1".repeat(64)).unwrap()
    }
    fn reserve(journal: &Journal, secret: &Secret, n: u128) -> Result<()> {
        journal.reserve(
            secret,
            id(n),
            "user:fixture",
            digest(),
            Change::Enabled { enabled: false },
        )
    }
    #[test]
    fn registration_metadata_is_bounded_and_results_are_separate_domains_with_shared_capacity() {
        use sodashitsu_extension_host::registration::RegistrationEditKind;
        let journal = Journal::default();
        let owner = Secret::from_bytes([8; 32]);
        let other = Secret::from_bytes([9; 32]);
        let descriptor = registration::Descriptor {
            kind: RegistrationEditKind::Replace,
            target: registration::Target::Project {
                workspace_id: id(99),
            },
            id: "a".repeat(64),
        };
        let key = descriptor.key();
        let metadata = descriptor.value();
        assert!(serde_json::to_vec(&metadata).unwrap().len() <= 1024);
        assert_eq!(metadata["kind"], "registration_replace");
        assert_eq!(metadata["may_stop_run"], true);
        for n in 1..=32 {
            journal
                .reserve_intent(
                    &owner,
                    id(n),
                    &key,
                    "1".repeat(64),
                    Intent::Registration(descriptor.clone()),
                )
                .unwrap();
        }
        assert_eq!(journal.get(&owner, id(1)), Err(Error::NotFound));
        assert_eq!(
            journal.get_registration(&other, id(1)),
            Err(Error::NotFound)
        );
        let value = journal.get_registration(&owner, id(1)).unwrap();
        assert_eq!(value["change"], metadata);
        assert_eq!(value["key"], key);
        assert_eq!(value.as_object().unwrap().len(), 10);
        assert!(value["change"].get("entry").is_none());
        assert!(value["change"].get("path").is_none());
        assert_eq!(reserve(&journal, &owner, 1), Err(Error::Conflict));
        assert_eq!(reserve(&journal, &owner, 33), Err(Error::Busy));
        journal.reject_before_write(id(1), Error::Unavailable);
        assert_eq!(
            journal.get_registration(&owner, id(1)).unwrap()["error"],
            "unavailable"
        );
        reserve(&journal, &owner, 33).unwrap();
        assert_eq!(
            journal.get_registration(&owner, id(1)),
            Err(Error::NotFound)
        );
        assert_eq!(
            journal.get_registration(&owner, id(33)),
            Err(Error::NotFound)
        );
        assert!(journal.get(&owner, id(33)).is_ok());
        journal.begin(id(2)).unwrap();
        journal.interrupt();
        let uncertain = journal.get_registration(&owner, id(2)).unwrap();
        assert_eq!(uncertain["status"], "uncertain");
        assert_eq!(uncertain["effect"], "unknown");
        assert_eq!(
            journal.get_registration(&owner, id(3)).unwrap()["status"],
            "rejected"
        );
    }
    #[test]
    fn package_receipt_is_session_bound_and_shares_deduplication() {
        let journal = Journal::default();
        let owner = Secret::from_bytes([8; 32]);
        let other = Secret::from_bytes([9; 32]);
        let descriptor = package_management::Descriptor {
            kind: "package_install",
            target: registration::Target::User {},
        };
        journal
            .reserve_intent(
                &owner,
                id(4),
                &id(5).to_string(),
                digest().to_hex(),
                Intent::Package(descriptor),
            )
            .unwrap();
        assert_eq!(journal.get(&other, id(4)), Err(Error::NotFound));
        let value = journal.get(&owner, id(4)).unwrap();
        assert_eq!(
            value["change"],
            json!({"kind":"package_install","target":{"scope":"user"}})
        );
        assert!(value["artifact"].is_null());
        assert!(value["result"].is_null());
        assert_eq!(reserve(&journal, &owner, 4), Err(Error::Conflict));
        journal.begin(id(4)).unwrap();
        journal.reject_before_write(id(4), Error::Conflict);
        let value = journal.get(&owner, id(4)).unwrap();
        assert_eq!(value["status"], "rejected");
        assert_eq!(value["effect"], "none");
        assert!(serde_json::to_vec(&value).unwrap().len() < 16 * 1024);
    }
    #[test]
    fn queued_intents_are_session_bound_and_duplicate_ids_never_retarget() {
        let journal = Journal::default();
        let a = Secret::from_bytes([1; 32]);
        let b = Secret::from_bytes([2; 32]);
        reserve(&journal, &a, 1).unwrap();
        assert_eq!(journal.get(&b, id(1)), Err(Error::NotFound));
        assert_eq!(
            journal.reserve(&a, id(1), "user:other", digest(), Change::Approve {}),
            Err(Error::Conflict)
        );
        let value = journal.get(&a, id(1)).unwrap();
        assert_eq!(value["key"], "user:fixture");
        assert_eq!(value["status"], "queued");
        assert_eq!(value["change"], json!({"kind":"enabled","enabled":false}));
        journal.reject_before_write(id(1), Error::Busy);
        let value = journal.get(&a, id(1)).unwrap();
        assert_eq!(value["status"], "rejected");
        assert_eq!(value["effect"], "none");
        assert_eq!(value["error"], "busy");
        assert!(value["changed"].is_null());
        assert!(value["write_id"].is_null());
    }
    #[test]
    fn capacity_preserves_in_progress_and_evicts_only_old_terminal_results() {
        let journal = Journal::default();
        let secret = Secret::from_bytes([3; 32]);
        for n in 1..=32 {
            reserve(&journal, &secret, n).unwrap();
        }
        assert_eq!(reserve(&journal, &secret, 33), Err(Error::Busy));
        journal.begin(id(1)).unwrap();
        assert_eq!(journal.begin(id(1)), Err(Error::OutcomeUnknown));
        for n in 2..=32 {
            journal.reject_before_write(id(n), Error::Conflict);
        }
        reserve(&journal, &secret, 33).unwrap();
        assert_eq!(journal.get(&secret, id(2)), Err(Error::NotFound));
        assert_eq!(journal.get(&secret, id(1)).unwrap()["status"], "running");
        assert_eq!(journal.records.lock().unwrap().len(), 32);
    }
    #[test]
    fn retention_expires_terminal_results_but_never_turns_an_interrupted_start_into_rejection() {
        let journal = Journal::default();
        let secret = Secret::from_bytes([4; 32]);
        for n in 1..=3 {
            reserve(&journal, &secret, n).unwrap();
        }
        journal.begin(id(1)).unwrap();
        journal.interrupt();
        journal.reject_before_write(id(1), Error::Closed);
        let value = journal.get(&secret, id(1)).unwrap();
        assert_eq!(value["status"], "uncertain");
        assert_eq!(value["effect"], "unknown");
        assert!(value["changed"].is_null());
        let mut records = journal.records.lock().unwrap();
        let after = records.get(&id(3)).unwrap().terminal_at().unwrap() + RETENTION;
        Journal::prune(&mut records, after);
        assert_eq!(records.len(), 1);
        assert!(records.contains_key(&id(1)));
        drop(records);
        // The bounded deduplication window ends when the terminal record expires.
        reserve(&journal, &secret, 2).unwrap();
    }
    #[test]
    fn registration_condition_errors_keep_effect_and_cleanup_information() {
        for effect in [
            TargetEffect::None,
            TargetEffect::Unknown,
            TargetEffect::Replaced,
        ] {
            let error = sodashitsu_persist::Error {
                kind: sodashitsu_persist::Kind::ConditionChanged,
                stage: sodashitsu_persist::Stage::Commit,
                os_code: None,
                effect,
                cleanup_incomplete: true,
            };
            assert_eq!(
                store_error(StoreError::Persistence(error)),
                ("configuration_changed", effect, true)
            );
        }
        for (error, code) in [
            (StoreError::ApprovalChanged, "approval_changed"),
            (StoreError::ConfigurationInvalid, "configuration_invalid"),
            (
                StoreError::ConfigurationUnreadable,
                "configuration_unreadable",
            ),
            (StoreError::ConfigurationUnsafe, "configuration_unsafe"),
            (StoreError::ConfigurationChanged, "configuration_changed"),
            (StoreError::EntryExists, "entry_exists"),
            (StoreError::EntryMissing, "entry_missing"),
        ] {
            assert_eq!(store_error(error), (code, TargetEffect::None, false));
        }
    }
    #[test]
    fn persistence_errors_keep_replaced_unknown_and_cleanup_information() {
        for effect in [
            TargetEffect::None,
            TargetEffect::Unknown,
            TargetEffect::Replaced,
        ] {
            let error = sodashitsu_persist::Error {
                kind: sodashitsu_persist::Kind::WorkerLost,
                stage: sodashitsu_persist::Stage::Commit,
                os_code: None,
                effect,
                cleanup_incomplete: true,
            };
            assert_eq!(
                store_error(StoreError::Persistence(error)),
                ("persistence_failed", effect, true)
            );
        }
        assert_eq!(
            store_error(StoreError::StateInvalid),
            ("state_invalid", TargetEffect::None, false)
        );
    }
}
