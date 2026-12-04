//! Project operation journal and the separate authority to adopt its result.
use crate::connection::machine::MachineRealm;
use sodashitsu_apps::{ConfigOperation, Id, ProjectCatalog};
use std::time::Duration;
use tokio::time::Instant;
use uuid::Uuid;

pub(super) const OPERATION_TIMEOUT: Duration = Duration::from_secs(15);
pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(200);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ProjectOwner {
    pub auth: Uuid,
    pub realm: Option<MachineRealm>,
    pub connection_epoch: Uuid,
    pub connection_id: Uuid,
    pub workspace: Uuid,
    pub tab: Uuid,
    pub pane: Uuid,
    pub run: Option<Uuid>,
    pub project: Option<String>,
    pub project_generation: u64,
}

impl ProjectOwner {
    fn same_identity(&self, other: &Self) -> bool {
        self.auth == other.auth
            && self.realm == other.realm
            && self.connection_epoch == other.connection_epoch
            && self.connection_id == other.connection_id
            && self.workspace == other.workspace
            && self.tab == other.tab
            && self.pane == other.pane
            && self.run == other.run
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ProjectPhase {
    NotSent,
    Submitting,
    Pending,
    Known,
    Unknown,
}

#[derive(Clone, Debug)]
pub(super) struct ProjectRecord {
    pub generation: u64,
    pub operation: Id,
    pub old: ProjectOwner,
    pub desired: Option<String>,
    pub journal: Option<ConfigOperation>,
    pub phase: ProjectPhase,
    pub rejection: Option<String>,
    epoch: Id,
    candidate: Option<u64>,
    retired: bool,
    deadline: Instant,
    next_poll: Instant,
}

impl ProjectRecord {
    /// Start the overall deadline before any catalog/connection setup begins.
    pub fn new(
        generation: u64,
        operation: Id,
        old: ProjectOwner,
        desired: Option<String>,
        catalog: &ProjectCatalog,
        started: Instant,
    ) -> Option<Self> {
        if catalog.workspace_id().as_uuid() != old.workspace || old.project == desired {
            return None;
        }
        Some(Self {
            generation,
            operation,
            old,
            desired,
            journal: None,
            phase: ProjectPhase::NotSent,
            rejection: None,
            epoch: catalog.epoch(),
            candidate: None,
            retired: false,
            deadline: started + OPERATION_TIMEOUT,
            next_poll: started,
        })
    }

    /// Recheck the complete old owner immediately before the single POST.
    pub fn preflight(&self, owner: &ProjectOwner, now: Instant) -> bool {
        self.phase == ProjectPhase::NotSent
            && !self.retired
            && now < self.deadline
            && self.old == *owner
    }

    pub fn mark_sent(&mut self) -> bool {
        if self.phase != ProjectPhase::NotSent || self.retired {
            return false;
        }
        self.phase = ProjectPhase::Submitting;
        true
    }

    /// Each event must be observed, including owner loss; retirement is permanent.
    pub fn observe_owner(&mut self, owner: Option<&ProjectOwner>) {
        if self.retired {
            return;
        }
        let Some(owner) = owner else {
            self.retired = true;
            return;
        };
        if !self.old.same_identity(owner) {
            self.retired = true;
            return;
        }
        if self.phase == ProjectPhase::NotSent {
            if *owner != self.old {
                self.retired = true;
            }
            return;
        }
        if let Some(candidate) = self.candidate {
            if owner.project_generation != candidate || owner.project != self.desired {
                self.retired = true;
            }
        } else if owner.project == self.desired {
            self.candidate = Some(owner.project_generation);
        } else if owner.project_generation != self.old.project_generation
            || owner.project != self.old.project
        {
            self.retired = true;
        }
    }

    /// Journal observations update only their originating record and operation.
    pub fn accept(&mut self, generation: u64, journal: ConfigOperation, now: Instant) -> bool {
        if generation != self.generation
            || self.phase == ProjectPhase::NotSent
            || journal.value()["operation_id"].as_str() != Some(self.operation.to_string().as_str())
        {
            return false;
        }
        let status = journal.value()["status"].as_str().unwrap_or("");
        let old_terminal = self.journal.as_ref().is_some_and(|old| {
            matches!(
                old.value()["status"].as_str(),
                Some("succeeded" | "rejected")
            )
        });
        if old_terminal {
            return false;
        }
        self.phase = match status {
            "queued" | "running" => ProjectPhase::Pending,
            "uncertain" => ProjectPhase::Unknown,
            _ => ProjectPhase::Known,
        };
        self.journal = Some(journal);
        self.next_poll = now + POLL_INTERVAL;
        true
    }

    pub fn mark_unknown(&mut self) {
        if matches!(self.phase, ProjectPhase::Submitting | ProjectPhase::Pending) {
            self.phase = if self.journal.is_some() {
                ProjectPhase::Pending
            } else {
                ProjectPhase::Unknown
            };
        }
    }

    pub fn deadline(&self) -> Instant {
        self.deadline
    }
    pub fn poll_due(&self, now: Instant) -> bool {
        now < self.deadline
            && now >= self.next_poll
            && matches!(
                self.phase,
                ProjectPhase::Submitting | ProjectPhase::Pending | ProjectPhase::Unknown
            )
    }
    pub fn record_poll(&mut self, now: Instant) {
        self.next_poll = now + POLL_INTERVAL;
    }
    pub fn unresolved(&self) -> bool {
        matches!(
            self.phase,
            ProjectPhase::Submitting | ProjectPhase::Pending | ProjectPhase::Unknown
        )
    }

    /// Caller first processes queued owner events, then reads current state and
    /// fetches this catalog for that state. This method never restores file authority.
    pub fn may_adopt(&self, current: &ProjectOwner, catalog: &ProjectCatalog) -> bool {
        !self.retired
            && self.old.same_identity(current)
            && current.project == self.desired
            && self.candidate == Some(current.project_generation)
            && catalog.workspace_id().as_uuid() == self.old.workspace
            && catalog.epoch() == self.epoch
            && self
                .journal
                .as_ref()
                .and_then(ConfigOperation::project_completion)
                .is_some_and(|completion| completion.source_revision == catalog.source_revision())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }
    fn owner() -> ProjectOwner {
        ProjectOwner {
            auth: id(1),
            realm: None,
            connection_epoch: id(2),
            connection_id: id(3),
            workspace: id(4),
            tab: id(5),
            pane: id(6),
            run: Some(id(7)),
            project: Some("/old".into()),
            project_generation: 1,
        }
    }
    fn catalog(rev: u64) -> ProjectCatalog {
        let bytes = serde_json::to_vec(&json!({"epoch":id(8),"workspace_id":id(4),"source_revision":rev,"candidates":[],"instances":[]})).unwrap();
        ProjectCatalog::parse(&bytes, Id::from_uuid(id(4)).unwrap()).unwrap()
    }
    fn journal(op: Id, status: &str) -> ConfigOperation {
        let result =
            json!({"outcome":{"updated":true},"published":true,"source_revision":2}).to_string();
        let (effect, delivery, result) = if status == "succeeded" {
            ("applied", "unknown", Some(result))
        } else {
            ("unknown", "unknown", None)
        };
        let bytes = serde_json::to_vec(&json!({"operation_id":op,"domain":"config","status":status,"effect":effect,"delivery":delivery,"cleanup_incomplete":false,"error":null,"result_json":result,"author_error":null})).unwrap();
        ConfigOperation::parse(&bytes, op).unwrap()
    }
    fn setup() -> (ProjectRecord, ProjectOwner, Instant) {
        let now = Instant::now();
        let old = owner();
        let mut record = ProjectRecord::new(
            9,
            Id::from_uuid(id(9)).unwrap(),
            old.clone(),
            Some("/new".into()),
            &catalog(1),
            now,
        )
        .unwrap();
        assert!(record.preflight(&old, now));
        assert!(record.mark_sent());
        (record, old, now)
    }
    fn desired(old: &ProjectOwner) -> ProjectOwner {
        let mut value = old.clone();
        value.project = Some("/new".into());
        value.project_generation = 2;
        value
    }
    #[test]
    fn own_generation_change_and_matching_publication_can_be_adopted() {
        let (mut record, old, now) = setup();
        let current = desired(&old);
        record.observe_owner(Some(&current));
        let op = record.operation;
        assert!(record.accept(9, journal(op, "succeeded"), now));
        assert!(record.may_adopt(&current, &catalog(2)));
        assert!(!record.may_adopt(&current, &catalog(3)));
    }
    #[test]
    fn aba_and_owner_loss_are_permanent_but_old_journal_is_retained() {
        for lose_owner in [false, true] {
            let (mut record, old, now) = setup();
            let current = desired(&old);
            record.observe_owner(Some(&current));
            if lose_owner {
                record.observe_owner(None);
            } else {
                let mut other = old.clone();
                other.project_generation = 3;
                record.observe_owner(Some(&other));
            }
            record.observe_owner(Some(&current));
            let op = record.operation;
            assert!(record.accept(9, journal(op, "succeeded"), now));
            assert!(!record.may_adopt(&current, &catalog(2)));
            assert!(record.journal.is_some());
        }
    }
    #[test]
    fn unknown_does_not_repost_and_generation_fences_journal() {
        let (mut record, _, now) = setup();
        record.mark_unknown();
        assert_eq!(record.phase, ProjectPhase::Unknown);
        assert!(!record.mark_sent());
        let op = record.operation;
        assert!(!record.accept(10, journal(op, "running"), now));
        assert!(record.accept(9, journal(op, "running"), now));
        record.mark_unknown();
        assert_eq!(record.phase, ProjectPhase::Pending);
        assert!(!record.poll_due(now));
        assert!(record.poll_due(now + POLL_INTERVAL));
        assert!(!record.poll_due(record.deadline()));
    }
    #[test]
    fn uncertain_remains_unresolved_until_the_same_operation_settles() {
        let (mut record, _, now) = setup();
        let op = record.operation;
        let bytes = serde_json::to_vec(&json!({"operation_id":op,"domain":"config","status":"uncertain","effect":"unknown","delivery":"unknown","cleanup_incomplete":false,"error":"deadline","result_json":null,"author_error":null})).unwrap();
        let uncertain = ConfigOperation::parse(&bytes, op).unwrap();
        assert!(record.accept(9, uncertain, now));
        assert_eq!(record.phase, ProjectPhase::Unknown);
        assert!(record.unresolved());
        assert!(!record.mark_sent());
        assert!(record.accept(9, journal(op, "succeeded"), now + OPERATION_TIMEOUT));
        assert_eq!(record.phase, ProjectPhase::Known);
        assert!(!record.unresolved());
        assert!(
            record
                .journal
                .as_ref()
                .unwrap()
                .project_completion()
                .is_some()
        );
    }

    #[test]
    fn preflight_rejects_project_generation_or_connection_change() {
        let now = Instant::now();
        let old = owner();
        let record = ProjectRecord::new(
            1,
            Id::from_uuid(id(9)).unwrap(),
            old.clone(),
            None,
            &catalog(1),
            now,
        )
        .unwrap();
        let mut changed = old.clone();
        changed.project_generation += 1;
        assert!(!record.preflight(&changed, now));
        changed = old.clone();
        changed.connection_epoch = id(100);
        assert!(!record.preflight(&changed, now));
        assert!(!record.preflight(&old, now + OPERATION_TIMEOUT));
    }
}
