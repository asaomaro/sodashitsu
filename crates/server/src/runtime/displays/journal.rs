//! One bounded journal for current display and Preferences intents. Never replays IO.
use super::{Error, Id, Result, settings};
use crate::auth::{Secret, Verifier, verifier};
use serde_json::{Value, json};
use sodashitsu_persist::TargetEffect;
use std::{
    collections::BTreeMap,
    sync::Mutex,
    time::{Duration, Instant},
};
const RECORDS: usize = 32;
const RETENTION: Duration = Duration::from_secs(300);
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::runtime) enum Domain {
    Display,
    Settings,
}
#[derive(Clone, Copy)]
pub(super) enum Effect {
    None,
    Applied,
    Enqueued,
    Unknown,
}
pub(super) struct Completion {
    pub effect: Effect,
    pub cleanup: bool,
    pub error: Option<Error>,
    pub result: Option<Value>,
}
impl Completion {
    pub fn success(effect: Effect, result: Value) -> Self {
        Self {
            effect,
            cleanup: false,
            error: None,
            result: Some(result),
        }
    }
    fn rejected(error: Error) -> Self {
        Self {
            effect: Effect::None,
            cleanup: false,
            error: Some(error),
            result: None,
        }
    }
}
enum State {
    Queued,
    Running,
    Uncertain,
    Settings(settings::Ticket),
    Terminal { completion: Completion, at: Instant },
}
struct Record {
    owner: Verifier,
    domain: Domain,
    _intent: Value,
    state: State,
}
impl Record {
    fn terminal_at(&self) -> Option<Instant> {
        match &self.state {
            State::Terminal { at, .. } => Some(*at),
            State::Settings(ticket)
                if matches!(ticket.current(), settings::Progress::Finished(_)) =>
            {
                ticket.completed_at()
            }
            _ => None,
        }
    }
    fn value(&self, id: Id) -> Value {
        let mut settings_result = None;
        let (status, effect, cleanup, error, result) = match &self.state {
            State::Queued => ("queued", Effect::None, false, None, None),
            State::Running => ("running", Effect::Unknown, false, None, None),
            State::Uncertain => ("uncertain", Effect::Unknown, false, None, None),
            State::Terminal { completion, .. } => (
                if completion.error.is_some() {
                    "rejected"
                } else {
                    "succeeded"
                },
                completion.effect,
                completion.cleanup,
                completion.error,
                completion.result.as_ref(),
            ),
            State::Settings(ticket) => match ticket.current() {
                settings::Progress::Queued => ("queued", Effect::None, false, None, None),
                settings::Progress::Running => ("running", Effect::Unknown, false, None, None),
                settings::Progress::Uncertain => ("uncertain", Effect::Unknown, false, None, None),
                settings::Progress::Finished(report) => {
                    settings_result =
                        Some(json!({"preferences":report.document,"changed":report.changed}));
                    let effect = match report.effect {
                        TargetEffect::None => Effect::None,
                        TargetEffect::Replaced => Effect::Applied,
                        TargetEffect::Unknown => Effect::Unknown,
                    };
                    (
                        if report.error.is_none() {
                            "succeeded"
                        } else if report.effect == TargetEffect::None {
                            "rejected"
                        } else {
                            "uncertain"
                        },
                        effect,
                        report.cleanup_incomplete,
                        report.error,
                        None,
                    )
                }
            },
        };
        let effect = match effect {
            Effect::None => "none",
            Effect::Applied => "applied",
            Effect::Enqueued => "enqueued",
            Effect::Unknown => "unknown",
        };
        json!({"operation_id":id,"status":status,"effect":effect,"cleanup_incomplete":cleanup,"error":error.map(error_code),"result":result.or(settings_result.as_ref())})
    }
}
pub(super) fn error_code(error: Error) -> &'static str {
    match error {
        Error::Unauthorized => "unauthorized",
        Error::NotFound => "not_found",
        Error::Conflict => "conflict",
        Error::Busy => "busy",
        Error::Closed => "closed",
        Error::InvalidInput => "invalid_input",
        Error::ObservationLimit => "rate_limit",
        Error::Persistence => "persistence_failed",
        Error::Unavailable => "unavailable",
        _ => "internal",
    }
}
#[derive(Default)]
pub(super) struct Journal {
    records: Mutex<BTreeMap<Id, Record>>,
}
pub(super) struct Owner<'a> {
    journal: &'a Journal,
    id: Id,
    finished: bool,
}
impl Drop for Owner<'_> {
    fn drop(&mut self) {
        if !self.finished {
            let mut records = self
                .journal
                .records
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            if let Some(record) = records.get_mut(&self.id) {
                record.state = State::Uncertain;
            }
        }
    }
}
impl Journal {
    fn prune(records: &mut BTreeMap<Id, Record>, now: Instant) {
        records.retain(|_, record| {
            record
                .terminal_at()
                .is_none_or(|at| now.saturating_duration_since(at) < RETENTION)
        });
    }
    pub fn reserve(
        &self,
        secret: &Secret,
        id: Id,
        domain: Domain,
        intent: Value,
    ) -> Result<Owner<'_>> {
        let mut records = self.records.lock().unwrap_or_else(|p| p.into_inner());
        Self::prune(&mut records, Instant::now());
        // 同ID/同intentであっても再実行しない。完全intentはこの予約から不変。
        if records.contains_key(&id) {
            return Err(Error::Conflict);
        }
        if records.len() >= RECORDS {
            let old = records
                .iter()
                .filter_map(|(id, record)| record.terminal_at().map(|at| (*id, at)))
                .min_by_key(|(_, at)| *at)
                .map(|(id, _)| id)
                .ok_or(Error::Busy)?;
            records.remove(&old);
        }
        records.insert(
            id,
            Record {
                owner: verifier(secret),
                domain,
                _intent: intent,
                state: State::Queued,
            },
        );
        records.get_mut(&id).expect("inserted intent").state = State::Running;
        Ok(Owner {
            journal: self,
            id,
            finished: false,
        })
    }
    pub fn get(&self, secret: &Secret, id: Id, domain: Domain) -> Result<Value> {
        let mut records = self.records.lock().unwrap_or_else(|p| p.into_inner());
        Self::prune(&mut records, Instant::now());
        let record = records
            .get(&id)
            .filter(|record| record.owner == verifier(secret) && record.domain == domain)
            .ok_or(Error::NotFound)?;
        Ok(record.value(id))
    }
}
impl Owner<'_> {
    pub fn finish(mut self, completion: Completion) {
        let mut records = self
            .journal
            .records
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(record) = records.get_mut(&self.id) {
            record.state = State::Terminal {
                completion,
                at: Instant::now(),
            };
            self.finished = true;
        }
    }
    pub fn reject(self, error: Error) {
        self.finish(Completion::rejected(error));
    }
    pub fn settings(mut self, ticket: settings::Ticket) {
        let mut records = self
            .journal
            .records
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(record) = records.get_mut(&self.id) {
            record.state = State::Settings(ticket);
            self.finished = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn secret(value: char) -> Secret {
        Secret::from_bytes([value as u8; 32])
    }
    #[test]
    fn known_id_is_never_rebound_or_replayed_and_other_session_or_domain_cannot_read_it() {
        let journal = Journal::default();
        let secret = secret('a');
        let other = super::tests::secret('b');
        let id = Id::new().unwrap();
        journal
            .reserve(&secret, id, Domain::Display, json!({"action":"once"}))
            .unwrap()
            .finish(Completion::success(
                Effect::Enqueued,
                json!({"enqueued":true}),
            ));
        assert!(matches!(
            journal.reserve(&secret, id, Domain::Display, json!({"action":"once"})),
            Err(Error::Conflict)
        ));
        assert!(matches!(
            journal.reserve(&other, id, Domain::Display, json!({"action":"different"})),
            Err(Error::Conflict)
        ));
        assert!(matches!(
            journal.get(&other, id, Domain::Display),
            Err(Error::NotFound)
        ));
        assert!(matches!(
            journal.get(&secret, id, Domain::Settings),
            Err(Error::NotFound)
        ));
        let result = journal.get(&secret, id, Domain::Display).unwrap();
        assert_eq!(result["effect"], "enqueued");
        assert!(result.get("intent").is_none());
    }
    #[test]
    fn pending_and_interrupted_intents_are_not_evicted_when_capacity_is_exhausted() {
        let journal = Journal::default();
        let secret = secret('a');
        let mut owners = Vec::new();
        let mut ids = Vec::new();
        for _ in 0..RECORDS {
            let id = Id::new().unwrap();
            ids.push(id);
            owners.push(
                journal
                    .reserve(&secret, id, Domain::Display, json!({}))
                    .unwrap(),
            );
        }
        assert!(matches!(
            journal.reserve(&secret, Id::new().unwrap(), Domain::Display, json!({})),
            Err(Error::Busy)
        ));
        drop(owners.pop());
        assert_eq!(
            journal
                .get(&secret, *ids.last().unwrap(), Domain::Display)
                .unwrap()["status"],
            "uncertain"
        );
        assert!(matches!(
            journal.reserve(&secret, Id::new().unwrap(), Domain::Display, json!({})),
            Err(Error::Busy)
        ));
        let completed = owners.remove(0);
        completed.finish(Completion::success(Effect::Applied, json!({"closed":true})));
        let fresh = Id::new().unwrap();
        journal
            .reserve(&secret, fresh, Domain::Display, json!({}))
            .unwrap()
            .reject(Error::Busy);
        assert!(matches!(
            journal.get(&secret, ids[0], Domain::Display),
            Err(Error::NotFound)
        ));
        assert_eq!(
            journal.get(&secret, ids[1], Domain::Display).unwrap()["status"],
            "running"
        );
    }
    #[test]
    fn terminal_expiry_is_five_minutes_and_result_reads_do_not_extend_it() {
        let journal = Journal::default();
        let secret = secret('a');
        let id = Id::new().unwrap();
        journal
            .reserve(&secret, id, Domain::Settings, json!({}))
            .unwrap()
            .reject(Error::Conflict);
        let now = Instant::now();
        {
            let mut records = journal.records.lock().unwrap();
            if let State::Terminal { at, .. } = &mut records.get_mut(&id).unwrap().state {
                *at = now - RETENTION + Duration::from_secs(60);
            }
        }
        assert_eq!(
            journal.get(&secret, id, Domain::Settings).unwrap()["status"],
            "rejected"
        );
        {
            let mut records = journal.records.lock().unwrap();
            Journal::prune(&mut records, now + Duration::from_secs(60));
        }
        assert!(matches!(
            journal.get(&secret, id, Domain::Settings),
            Err(Error::NotFound)
        ));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod completion_tests {
    use super::*;
    use crate::runtime::displays::settings::tests::Fixture;
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn settings_retention_uses_actual_completion_and_observations_never_move_the_terminal_time()
     {
        let f = Fixture::new(None).await;
        let id = Id::new().unwrap();
        f.broker()
            .settings_change(
                &f.secret,
                f.grant(),
                id,
                settings::Change {
                    version: f.document().version,
                    script_html_enabled: true,
                },
            )
            .unwrap();
        let actual = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let actual = {
                    let records = f.broker().operations.records.lock().unwrap();
                    match &records[&id].state {
                        State::Settings(ticket)
                            if matches!(ticket.current(), settings::Progress::Finished(_)) =>
                        {
                            ticket.completed_at()
                        }
                        _ => None,
                    }
                };
                if let Some(actual) = actual {
                    break actual;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        tokio::time::sleep(Duration::from_millis(10)).await;
        let first = f
            .broker()
            .operations
            .get(&f.secret, id, Domain::Settings)
            .unwrap();
        let at = f.broker().operations.records.lock().unwrap()[&id].terminal_at();
        tokio::time::sleep(Duration::from_millis(10)).await;
        let second = f
            .broker()
            .operations
            .get(&f.secret, id, Domain::Settings)
            .unwrap();
        let later = f.broker().operations.records.lock().unwrap()[&id].terminal_at();
        f.finish().await;
        assert_eq!(first, second);
        assert_eq!(at, Some(actual));
        assert_eq!(later, Some(actual));
    }
}
