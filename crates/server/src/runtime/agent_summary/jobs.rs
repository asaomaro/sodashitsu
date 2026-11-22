use super::record::{Key, Record, Settings};
use crate::runtime::{
    Error, Result, Shared, agent_usage, agents,
    bridge::realm::WeakActor,
    lifecycle::{ClientLease, ConnectionGrant, RunSendGate},
    panes::BindingScope,
};
use sodashitsu_agent_observation::Request;
use sodashitsu_agent_usage::SummaryInput;
use sodashitsu_protocol::agent_report::{ReportedEngine, State as Report};
use std::sync::{Arc, Mutex};
use tokio::sync::{Notify, oneshot, watch};

#[derive(Default)]
pub(in crate::runtime) struct Service {
    slots: Mutex<Slots>,
    changed: Notify,
    #[cfg(test)]
    pauses: Mutex<[Option<Pause>; 3]>,
}

#[cfg(test)]
#[derive(Clone, Copy)]
pub(in crate::runtime) enum Point {
    BeforeSave,
    CommitAdmission,
    BeforeResult,
}

#[cfg(test)]
type Pause = (oneshot::Sender<()>, std::sync::mpsc::Receiver<()>);

#[derive(Default)]
struct Slots {
    stopping: bool,
    reserved: Vec<(Key, Arc<RunSendGate>)>,
}

struct Reservation {
    service: Arc<Service>,
    key: Key,
    live: Arc<RunSendGate>,
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let mut slots = self
            .service
            .slots
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        slots
            .reserved
            .retain(|(_, live)| !Arc::ptr_eq(live, &self.live));
        self.service.changed.notify_waiters();
    }
}

pub(in crate::runtime) enum Mode {
    Cached,
    Update(Settings),
    Rebuild(Settings),
}

pub(in crate::runtime) enum Plan {
    Cached(Option<Published>),
    Generate(Input),
}

struct Authority {
    scope: Arc<BindingScope>,
    connection: ConnectionGrant,
    actor: Option<WeakActor>,
    live: Arc<RunSendGate>,
}

impl Authority {
    fn publish<R>(&self, effect: impl FnOnce() -> R) -> Result<R> {
        self.scope
            .publish_report(&self.connection, self.actor.as_ref(), || {
                let _live = self.live.lock_open().ok_or(agents::Failure::Cancelled)?;
                Ok(effect())
            })
            .map_err(failure)
    }

    async fn read_ended(&self, mut waiting: watch::Receiver<()>) {
        tokio::select! { biased;
            _ = waiting.changed() => {},
            _ = self.ended() => {},
        }
    }

    async fn ended(&self) {
        let Ok(mut cancelled) = self.connection.cancellation() else {
            return;
        };
        tokio::select! {
            _ = self.live.ended() => {},
            _ = self.scope.report_ended() => {},
            _ = cancelled.wait_for(|cancelled| *cancelled) => {},
            _ = async {
                if let Some(actor) = &self.actor { actor.ended().await; }
                else { std::future::pending::<()>().await; }
            } => {},
        }
    }
}

pub(in crate::runtime) struct Published {
    pub record: Record,
    pub stale: bool,
    authority: Arc<Authority>,
}

impl Published {
    pub(in crate::runtime) fn publish<R>(&self, effect: impl FnOnce() -> R) -> Result<R> {
        self.authority.publish(effect)
    }
}

pub(in crate::runtime) struct Input {
    pub snapshot: SummaryInput,
    pub previous: Option<String>,
    complete: oneshot::Sender<Completion>,
    authority: Arc<Authority>,
}

impl Input {
    pub(in crate::runtime) async fn complete(self, text: String) -> Result<Published> {
        let (reply, receive) = oneshot::channel();
        self.authority.publish(|| ())?;
        let (_waiting, waiting) = watch::channel(());
        self.complete
            .send(Completion {
                text,
                reply,
                waiting,
            })
            .map_err(|_| Error::Closed)?;
        receive.await.map_err(|_| Error::Closed)?
    }
}

struct Completion {
    text: String,
    reply: oneshot::Sender<Result<Published>>,
    waiting: watch::Receiver<()>,
}

struct Job {
    shared: Arc<Shared>,
    reservation: Reservation,
    connection: ConnectionGrant,
    actor: Option<WeakActor>,
}

impl Service {
    #[cfg(test)]
    pub(in crate::runtime) fn pause(
        &self,
        point: Point,
    ) -> (oneshot::Receiver<()>, std::sync::mpsc::Sender<()>) {
        let (entered, reached) = oneshot::channel();
        let (release, resume) = std::sync::mpsc::channel();
        self.pauses.lock().unwrap()[point as usize] = Some((entered, resume));
        (reached, release)
    }

    #[cfg(test)]
    fn take_pause(&self, point: Point) -> Option<Pause> {
        self.pauses.lock().unwrap()[point as usize].take()
    }
    fn reserve(self: &Arc<Self>, key: Key) -> Result<Reservation> {
        let mut slots = self.slots.lock().map_err(|_| Error::Internal)?;
        if slots.stopping {
            return Err(Error::Closed);
        }
        if slots.reserved.len() >= 2 || slots.reserved.iter().any(|(source, _)| source == &key) {
            return Err(Error::Busy);
        }
        let live = Arc::new(RunSendGate::default());
        slots.reserved.push((key.clone(), live.clone()));
        Ok(Reservation {
            service: self.clone(),
            key,
            live,
        })
    }

    pub(in crate::runtime) async fn drain(&self) -> Result<()> {
        {
            let mut slots = self.slots.lock().map_err(|_| Error::Internal)?;
            slots.stopping = true;
            for (_, live) in &slots.reserved {
                live.close();
            }
        }
        loop {
            let changed = self.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            if self
                .slots
                .lock()
                .map_err(|_| Error::Internal)?
                .reserved
                .is_empty()
            {
                return Ok(());
            }
            changed.await;
        }
    }

    pub(in crate::runtime) async fn prepare(
        self: &Arc<Self>,
        shared: Arc<Shared>,
        lease: &ClientLease,
        target: Request,
        mode: Mode,
    ) -> Result<Plan> {
        let connection = lease.grant(&shared.auth)?;
        let caller = shared.agents.caller(lease.secret()).map_err(failure)?;
        let target = shared.agents.bind(caller, target).map_err(failure)?;
        let scope = shared
            .panes
            .conversation_scope(target, shared.actor.as_ref())
            .await
            .map_err(failure)?;
        let actor = shared.actor.as_ref().map(|actor| actor.downgrade());
        scope
            .publish_report(&connection, actor.as_ref(), || Ok(()))
            .map_err(failure)?;
        let Report::Reported {
            engine: ReportedEngine::Core(engine),
            session,
            ..
        } = scope.check_report().map_err(failure)?
        else {
            return Err(Error::NotFound);
        };
        let reservation = self.reserve(Key {
            engine: *engine,
            session: session.clone(),
        })?;
        let (reply, receive) = oneshot::channel();
        let job = Job {
            shared,
            reservation,
            connection,
            actor,
        };
        let (_waiting, waiting) = watch::channel(());
        tokio::spawn(job.run(scope, mode, reply, waiting));
        receive.await.map_err(|_| Error::Closed)?
    }
}

impl Job {
    fn qualify(&self, scope: BindingScope) -> Arc<Authority> {
        Arc::new(Authority {
            scope: Arc::new(scope),
            connection: self.connection.clone(),
            actor: self.actor.clone(),
            live: self.reservation.live.clone(),
        })
    }

    async fn run(
        self,
        scope: BindingScope,
        mode: Mode,
        reply: oneshot::Sender<Result<Plan>>,
        waiting: watch::Receiver<()>,
    ) {
        if reply.is_closed() {
            return;
        }
        let authority = self.qualify(scope);
        let result = self.read(authority.clone(), mode, waiting).await;
        let (mut record, snapshot, previous) = match result {
            Ok(Staged::Done(plan)) => {
                drop(self);
                let _ = reply.send(Ok(plan));
                return;
            }
            Ok(Staged::Generate(record, snapshot, previous)) => (record, snapshot, previous),
            Err(error) => {
                drop(self);
                let _ = reply.send(Err(error));
                return;
            }
        };
        let (complete, receive) = oneshot::channel();
        if reply
            .send(Ok(Plan::Generate(Input {
                snapshot,
                previous,
                complete,
                authority: authority.clone(),
            })))
            .is_err()
        {
            return;
        }
        let Completion {
            text,
            reply,
            waiting,
        } = tokio::select! { biased;
            _ = authority.ended() => return,
            result = receive => { let Ok(completion) = result else { return }; completion }
        };
        record.replace_text(text);
        let result = self.store(authority, record, waiting).await;
        drop(self);
        let _ = reply.send(result);
    }

    async fn read(
        &self,
        authority: Arc<Authority>,
        mode: Mode,
        waiting: watch::Receiver<()>,
    ) -> Result<Staged> {
        let key = self.reservation.key.clone();
        let cached = if matches!(&mode, Mode::Rebuild(_)) {
            None
        } else {
            self.shared.files.load_summary_record(key.clone()).await?
        };
        authority.publish(|| ())?;
        let engine = key.engine;
        match mode {
            Mode::Cached => {
                let Some(record) = cached else {
                    return Ok(Staged::Done(Plan::Cached(None)));
                };
                let record = self.read_cached(&authority, waiting, record).await?;
                let cached = authority.publish(|| {
                    record.map(|(record, size)| {
                        let stale = record.cursor.offset() < size;
                        Published {
                            record,
                            stale,
                            authority: authority.clone(),
                        }
                    })
                })?;
                Ok(Staged::Done(Plan::Cached(cached)))
            }
            Mode::Update(_) | Mode::Rebuild(_) => {
                let (settings, cached) = match mode {
                    Mode::Update(settings) => {
                        let matching = cached.filter(|record| record.settings == settings);
                        (settings, matching)
                    }
                    Mode::Rebuild(settings) => (settings, None),
                    Mode::Cached => unreachable!(),
                };
                if !settings.valid() {
                    return Err(Error::InvalidInput);
                }
                let checkpoint = cached
                    .as_ref()
                    .map(|record| (record.cursor.clone(), record.observed_size));
                let (snapshot, _) = self
                    .shared
                    .agent_usage
                    .read_summary_record(
                        (*authority.scope).clone(),
                        agent_usage::deadline(),
                        authority.read_ended(waiting.clone()),
                        move |sources, context, _, session| {
                            sources.summary_input_since(
                                context,
                                engine,
                                session,
                                checkpoint.as_ref().map(|(cursor, size)| (cursor, *size)),
                            )
                        },
                    )
                    .await
                    .map_err(failure)?;
                let snapshot = snapshot.ok_or(Error::NotFound)?;
                if snapshot.engine != key.engine || snapshot.session_id != key.session {
                    return Err(Error::Conflict);
                }
                authority.publish(|| ())?;
                let previous = cached.filter(|record| record.cursor == snapshot.start);
                if snapshot.blocked_by_record {
                    return Err(Error::ObservationLimit);
                }
                if snapshot.messages.is_empty() {
                    let Some(mut record) = previous else {
                        return Err(Error::NotFound);
                    };
                    if record.cursor == snapshot.end {
                        let stale = snapshot.remaining();
                        return Ok(Staged::Done(Plan::Cached(Some(Published {
                            record,
                            stale,
                            authority,
                        }))));
                    }
                    record.cursor = snapshot.end;
                    record.observed_size = snapshot.observed_size;
                    record.history_incomplete |= snapshot.history_incomplete;
                    let saved = self.store(authority, record, waiting).await?;
                    return Ok(Staged::Done(Plan::Cached(Some(saved))));
                }
                let history_incomplete = snapshot.history_incomplete
                    || previous
                        .as_ref()
                        .is_some_and(|record| record.history_incomplete);
                let record = Record {
                    key,
                    settings,
                    text: String::new(),
                    cursor: snapshot.end.clone(),
                    observed_size: snapshot.observed_size,
                    history_incomplete,
                };
                Ok(Staged::Generate(
                    record,
                    snapshot,
                    previous.map(|record| record.text),
                ))
            }
        }
    }

    async fn read_cached(
        &self,
        authority: &Authority,
        waiting: watch::Receiver<()>,
        record: Record,
    ) -> Result<Option<(Record, u64)>> {
        let expected = record.cursor.clone();
        let engine = record.key.engine;
        let (size, _) = self
            .shared
            .agent_usage
            .read_summary_record(
                (*authority.scope).clone(),
                agent_usage::deadline(),
                authority.read_ended(waiting),
                move |sources, context, _, session| {
                    sources.verify_summary_cursor(context, engine, session, &expected)
                },
            )
            .await
            .map_err(failure)?;
        let size = size.filter(|size| *size >= record.observed_size);
        Ok(size.map(|size| (record, size)))
    }

    async fn store(
        &self,
        authority: Arc<Authority>,
        record: Record,
        waiting: watch::Receiver<()>,
    ) -> Result<Published> {
        authority.publish(|| ())?;
        let sources = self.shared.agent_usage.sources();
        let key = record.key.clone();
        let cursor = record.cursor.clone();
        let original_size = record.observed_size;
        #[cfg(test)]
        let service = self.reservation.service.clone();
        self.shared
            .files
            .save_summary_record(
                &record,
                {
                    #[cfg(test)]
                    let service = service.clone();
                    move |context| {
                        #[cfg(test)]
                        if let Some(pause) = service.take_pause(Point::BeforeSave) {
                            wait_for_test(pause)?;
                        }
                        sources
                            .verify_summary_cursor(context, key.engine, &key.session, &cursor)
                            .map_err(|_| Error::Conflict)?
                            .filter(|size| *size >= original_size)
                            .ok_or(Error::Conflict)?;
                        Ok(())
                    }
                },
                {
                    let authority = authority.clone();
                    let waiting = waiting.clone();
                    move |_| {
                        authority.publish(|| {
                            #[cfg(test)]
                            if let Some(pause) = service.take_pause(Point::CommitAdmission) {
                                wait_for_test(pause)?;
                            }
                            if waiting.has_changed().is_err() {
                                return Err(Error::Closed);
                            }
                            Ok(())
                        })?
                    }
                },
            )
            .await?;
        #[cfg(test)]
        if let Some(pause) = self.reservation.service.take_pause(Point::BeforeResult) {
            tokio::task::block_in_place(|| wait_for_test(pause))?;
        }
        authority.publish(|| ())?;
        let current = self.read_cached(&authority, waiting, record).await;
        authority.publish(|| ())?;
        let (record, size) = match current {
            Ok(Some(current)) => current,
            Ok(None) | Err(Error::Conflict | Error::NotFound) => return Err(Error::Conflict),
            Err(_) => return Err(Error::OutcomeUnknown),
        };
        Ok(Published {
            stale: size > record.cursor.offset(),
            record,
            authority,
        })
    }
}

#[cfg(test)]
fn wait_for_test((entered, resume): Pause) -> Result<()> {
    let _ = entered.send(());
    resume
        .recv_timeout(std::time::Duration::from_secs(3))
        .map_err(|_| Error::Closed)
}

enum Staged {
    Done(Plan),
    Generate(Record, SummaryInput, Option<String>),
}

fn failure(error: agents::Failure) -> Error {
    match error {
        agents::Failure::Unauthorized => Error::Unauthorized,
        agents::Failure::Invalid => Error::InvalidInput,
        agents::Failure::NotFound => Error::NotFound,
        agents::Failure::Changed => Error::Conflict,
        agents::Failure::Busy => Error::Busy,
        agents::Failure::Cancelled => Error::Closed,
        agents::Failure::Internal => Error::Internal,
    }
}
