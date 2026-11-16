//! Accepted intent truth. One finite record owns delivery, deadlines and results;
//! dropping an HTTP observer never drops an accepted operation.
use super::{CallerGrant, Error, Id, Result};
use crate::auth::Verifier;
use serde_json::{Value, json};
use sodashitsu_apps::{CallRequest, CallTarget, ConfigRequest, JsonText, limits};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::Notify, time::Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Domain {
    Config,
    Call,
}
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "T4/T5 construct current accepted intents")
)]
#[derive(Clone, PartialEq)]
pub(super) enum Intent {
    Config(ConfigRequest),
    Call(CallRequest),
}
impl Intent {
    fn id(&self) -> Id {
        match self {
            Self::Config(v) => v.operation_id(),
            Self::Call(v) => v.call_id(),
        }
    }
    fn domain(&self) -> Domain {
        match self {
            Self::Config(_) => Domain::Config,
            Self::Call(_) => Domain::Call,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Effect {
    None,
    Enqueued,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "T4 supplies actual save effects")
    )]
    Applied,
    Unknown,
}
impl Effect {
    fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Enqueued => "enqueued",
            Self::Applied => "applied",
            Self::Unknown => "unknown",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Queued,
    Running,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "T4/T5 supply actual successful completions")
    )]
    Succeeded,
    Rejected,
    Uncertain,
}
impl Status {
    fn name(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Rejected => "rejected",
            Self::Uncertain => "uncertain",
        }
    }
}
pub(super) struct Completion {
    pub status: Status,
    pub effect: Effect,
    pub error: Option<&'static str>,
    pub result_json: Option<JsonText>,
    pub author_error: Option<String>,
    pub cleanup_incomplete: bool,
}
impl Completion {
    pub fn rejected(error: &'static str) -> Self {
        Self {
            status: Status::Rejected,
            effect: Effect::None,
            error: Some(error),
            result_json: None,
            author_error: None,
            cleanup_incomplete: false,
        }
    }
}
pub(super) struct Record {
    owner: Verifier,
    intent: Intent,
    pub caller: CallerGrant,
    pub target: Option<CallTarget>,
    pub deadline: Instant,
    pub status: Status,
    pub effect: Effect,
    completion: Option<Completion>,
    terminal_at: Option<Instant>,
    // Config IO may outlive its observation deadline. Never evict it before
    // the actual IO owner supplies the settlement, even if status is uncertain.
    executing_config: bool,
}
impl Record {
    fn value(&self, id: Id) -> Value {
        let c = self.completion.as_ref();
        json!({"operation_id":id,"domain":match self.intent.domain(){Domain::Config=>"config",Domain::Call=>"call"},"status":self.status.name(),"effect":self.effect.name(),"delivery":if self.effect==Effect::Enqueued{"enqueued"}else if self.status==Status::Queued{"queued"}else if self.effect==Effect::None{"not_sent"}else{"unknown"},"cleanup_incomplete":c.is_some_and(|c|c.cleanup_incomplete),"error":c.and_then(|c|c.error),"result_json":c.and_then(|c|c.result_json.as_ref()),"author_error":c.and_then(|c|c.author_error.as_ref())})
    }
    fn finish(&mut self, c: Completion, now: Instant) {
        self.status = c.status;
        self.effect = c.effect;
        self.completion = Some(c);
        self.terminal_at = Some(now);
        self.executing_config = false;
    }
    fn expire(&mut self, now: Instant, reason: &'static str) {
        if self.terminal_at.is_some() {
            return;
        }
        if self.executing_config {
            self.status = Status::Uncertain;
            self.effect = Effect::Unknown;
            // No invented final outcome while the real save is still running.
            return;
        }
        let c = if self.effect == Effect::None {
            Completion::rejected(reason)
        } else {
            Completion {
                status: Status::Uncertain,
                effect: self.effect,
                error: Some(reason),
                result_json: None,
                author_error: None,
                cleanup_incomplete: false,
            }
        };
        self.finish(c, now);
    }
}
#[derive(Default)]
struct State {
    records: BTreeMap<Id, Record>,
    rates: BTreeMap<Verifier, VecDeque<Instant>>,
    closed: bool,
}
impl State {
    fn maintain(&mut self, now: Instant) {
        for r in self.records.values_mut() {
            if r.deadline <= now {
                r.expire(now, "deadline");
            }
        }
        self.records.retain(|_, r| {
            r.terminal_at.is_none_or(|at| {
                now.saturating_duration_since(at) < Duration::from_secs(limits::RETENTION_SECS)
            })
        });
        self.rates.retain(|_, q| {
            while q
                .front()
                .is_some_and(|at| now.saturating_duration_since(*at) >= Duration::from_secs(1))
            {
                q.pop_front();
            }
            !q.is_empty()
        });
    }
    fn next(&self) -> Option<Instant> {
        self.records
            .values()
            .filter_map(|r| match r.terminal_at {
                Some(at) => Some(at + Duration::from_secs(limits::RETENTION_SECS)),
                None if r.status != Status::Uncertain => Some(r.deadline),
                _ => None,
            })
            .chain(
                self.rates
                    .values()
                    .filter_map(|q| q.front().map(|at| *at + Duration::from_secs(1))),
            )
            .min()
    }
}
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "T4/T5 consume new versus known acceptance")
)]
pub(super) enum Reservation {
    New(Id),
    Known(Value),
}
pub(super) struct Journal {
    state: Mutex<State>,
    wake: Arc<Notify>,
    join: tokio::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
}
impl Drop for Journal {
    fn drop(&mut self) {
        self.wake.notify_one();
    }
}
impl Journal {
    pub fn start() -> Arc<Self> {
        let this = Arc::new(Self {
            state: Mutex::new(State::default()),
            wake: Arc::new(Notify::new()),
            join: tokio::sync::Mutex::new(None),
        });
        let weak = Arc::downgrade(&this);
        let wake = this.wake.clone();
        let join = tokio::spawn(async move {
            loop {
                let notified = wake.notified();
                let Some(this) = weak.upgrade() else { break };
                let next = {
                    let mut s = this.state.lock().unwrap_or_else(|p| p.into_inner());
                    s.maintain(Instant::now());
                    if s.closed {
                        break;
                    }
                    s.next()
                };
                drop(this);
                match next {
                    Some(at) => {
                        tokio::select! {_ = notified=>{},_ = tokio::time::sleep_until(at)=>{}}
                    }
                    None => notified.await,
                }
            }
        });
        *this.join.try_lock().expect("new worker join") = Some(join);
        this
    }
    // The producer/transport consumers are connected by T4/T5. No HTTP mutation
    // is advertised until the actual provider exists.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "T4/T5 consume the accepted journal interface")
    )]
    pub fn reserve(
        &self,
        caller: CallerGrant,
        intent: Intent,
        target: Option<CallTarget>,
    ) -> Result<Reservation> {
        caller.check()?;
        let owner = caller.owner();
        let id = intent.id();
        let now = Instant::now();
        let mut s = self.state.lock().map_err(|_| Error::Internal)?;
        s.maintain(now);
        if s.closed {
            return Err(Error::Closed);
        }
        if let Some(r) = s.records.get(&id) {
            return if r.owner == owner && r.intent == intent {
                Ok(Reservation::Known(r.value(id)))
            } else {
                Err(Error::Conflict)
            };
        }
        if s.records.len() >= limits::JOURNAL_RECORDS {
            return Err(Error::Busy);
        }
        match (&intent, &target) {
            (Intent::Config(_), None) => {}
            (Intent::Call(call), Some(t)) if call.call_id() == id => {
                if s.records
                    .values()
                    .filter(|r| {
                        r.terminal_at.is_none()
                            && r.target.as_ref().is_some_and(|v| v.run_id() == t.run_id())
                    })
                    .count()
                    >= limits::RUN_PENDING
                {
                    return Err(Error::Busy);
                }
                if s.rates
                    .get(&owner)
                    .is_some_and(|q| q.len() >= limits::CALL_RATE)
                {
                    return Err(Error::ObservationLimit);
                }
                s.rates.entry(owner).or_default().push_back(now);
            }
            _ => return Err(Error::InvalidInput),
        }
        s.records.insert(
            id,
            Record {
                owner,
                intent,
                caller,
                target,
                deadline: now + Duration::from_secs(limits::CALL_TIMEOUT_SECS),
                status: Status::Queued,
                effect: Effect::None,
                completion: None,
                terminal_at: None,
                executing_config: false,
            },
        );
        drop(s);
        self.wake.notify_one();
        Ok(Reservation::New(id))
    }
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "T7 connects authenticated known-result reads")
    )]
    pub fn get(&self, caller: &CallerGrant, id: Id, domain: Domain) -> Result<Value> {
        caller.check()?;
        let mut s = self.state.lock().map_err(|_| Error::Internal)?;
        s.maintain(Instant::now());
        let r = s
            .records
            .get(&id)
            .filter(|r| r.owner == caller.owner() && r.intent.domain() == domain)
            .ok_or(Error::NotFound)?;
        Ok(r.value(id))
    }
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "T4/T5 consume guarded record transitions")
    )]
    pub fn with_record<T>(&self, id: Id, f: impl FnOnce(&mut Record) -> Result<T>) -> Result<T> {
        let mut s = self.state.lock().map_err(|_| Error::Internal)?;
        s.maintain(Instant::now());
        let r = s
            .records
            .get_mut(&id)
            .filter(|r| r.terminal_at.is_none())
            .ok_or(Error::Conflict)?;
        let result = f(r);
        drop(s);
        self.wake.notify_one();
        result
    }
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "T4 supplies actual config settlement")
    )]
    pub fn begin_config(&self, id: Id) -> Result<()> {
        self.with_record(id, |r| {
            if r.intent.domain() != Domain::Config || r.status != Status::Queued {
                return Err(Error::Conflict);
            }
            r.caller.check()?;
            r.executing_config = true;
            r.status = Status::Running;
            r.effect = Effect::Unknown;
            Ok(())
        })
    }
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "T4/T5 supply actual completion")
    )]
    pub fn finish(&self, id: Id, c: Completion) -> Result<()> {
        self.with_record(id, |r| {
            r.finish(c, Instant::now());
            Ok(())
        })
    }
    pub async fn shutdown(&self) -> Result<()> {
        {
            let mut s = self.state.lock().map_err(|_| Error::Internal)?;
            s.closed = true;
            let now = Instant::now();
            for r in s.records.values_mut() {
                r.expire(now, "closed");
            }
        }
        self.wake.notify_one();
        let mut join = self.join.lock().await;
        if let Some(j) = join.as_mut() {
            j.await.map_err(|_| Error::ShutdownIncomplete)?;
        }
        join.take();
        let s = self.state.lock().map_err(|_| Error::Internal)?;
        if s.records.values().any(|r| r.terminal_at.is_none()) {
            Err(Error::ShutdownIncomplete)
        } else {
            Ok(())
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
