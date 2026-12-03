//! Owns pending questions and screens in a single native runtime.
use super::{
    Error, Result, agents,
    bridge::realm::{Actor, WeakActor},
    lifecycle::{Clients, ConnectionGrant, Status},
    panes::{QuestionAuthor, QuestionOrigin},
};
use serde::Serialize;
use sodashitsu_protocol::pane_question::{
    Cancellation, Form, MediaRead, Outcome, Submission, Unavailable,
};
#[cfg(test)]
use std::time::Duration;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, MutexGuard},
};
use tokio::{
    sync::{oneshot, watch},
    time::Instant,
};
use uuid::Uuid;

pub(super) mod media;
use media::{Media, Prepared, Presentation, Workers};

pub(super) const CAPACITY: usize = 8;

pub(super) struct Broker {
    clients: Arc<Clients>,
    issuer: Arc<agents::Context>,
    records: Mutex<Records>,
    changes: watch::Sender<()>,
    single_changes: watch::Sender<()>,
    text_changes: watch::Sender<()>,
    pub(super) media: Workers,
    #[cfg(test)]
    test_close: Mutex<Option<Arc<CloseGate>>>,
    #[cfg(test)]
    test_media_send: Mutex<Option<Arc<CloseGate>>>,
}

#[derive(Default)]
struct Records {
    pending: BTreeMap<Uuid, Entry>,
    screens: BTreeMap<Uuid, Arc<Viewer>>,
    sockets: BTreeSet<Uuid>,
}

struct Entry {
    author: Arc<QuestionAuthor>,
    form: Arc<Form>,
    media: Option<PublishedMedia>,
    required_screen: ScreenKind,
    deadline: Instant,
    answer: oneshot::Sender<Outcome>,
}

struct PublishedMedia {
    presentation: Arc<Presentation>,
    items: Vec<Arc<Media>>,
}

impl Entry {
    fn current(&self) -> bool {
        self.author.is_current() && self.pending()
    }

    fn pending(&self) -> bool {
        Instant::now() < self.deadline && !self.answer.is_closed()
    }
}

#[derive(Serialize)]
pub(super) struct Summary {
    pub(super) id: Uuid,
    pub(super) origin: QuestionOrigin,
}

pub(super) struct Read {
    pub(super) summary: Summary,
    pub(super) form: Arc<Form>,
    pub(super) presentation: Option<Arc<Presentation>>,
}

pub(super) enum Opened {
    Immediate(Outcome),
    Pending(Pending),
}

pub(super) struct Pending {
    broker: Arc<Broker>,
    author: Arc<QuestionAuthor>,
    id: Uuid,
    deadline: Instant,
    answer: oneshot::Receiver<Outcome>,
}

pub(super) struct Screen {
    broker: Arc<Broker>,
    viewer: Arc<Viewer>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScreenKind {
    Full,
    Text,
    Single,
}

impl ScreenKind {
    fn supports(self, required: Self) -> bool {
        self == Self::Full || self == required || self == Self::Text && required == Self::Single
    }
}

struct Viewer {
    connection: ConnectionGrant,
    attachment: Option<WeakActor>,
    kind: ScreenKind,
}

impl Viewer {
    fn live(&self) -> bool {
        self.publish(|| Ok(())).is_ok()
    }

    fn publish<T>(&self, effect: impl FnOnce() -> Result<T>) -> Result<T> {
        self.connection
            .publish_with_attachment(self.attachment.as_ref(), effect)?
    }
}

pub(super) struct SocketSlot {
    broker: Arc<Broker>,
    pane: Uuid,
}

impl Drop for SocketSlot {
    fn drop(&mut self) {
        if let Ok(mut records) = self.broker.records() {
            records.sockets.remove(&self.pane);
        }
    }
}

impl Broker {
    pub(super) fn new(clients: Arc<Clients>, issuer: Arc<agents::Context>) -> Arc<Self> {
        let (changes, _) = watch::channel(());
        let (single_changes, _) = watch::channel(());
        let (text_changes, _) = watch::channel(());
        Arc::new(Self {
            clients,
            issuer,
            records: Mutex::default(),
            changes,
            single_changes,
            text_changes,
            media: Workers::default(),
            #[cfg(test)]
            test_close: Mutex::new(None),
            #[cfg(test)]
            test_media_send: Mutex::new(None),
        })
    }

    fn records(&self) -> Result<MutexGuard<'_, Records>> {
        self.records.lock().map_err(|_| Error::Internal)
    }

    fn notify(&self, required: ScreenKind) {
        self.changes.send_replace(());
        if required != ScreenKind::Full {
            self.text_changes.send_replace(());
        }
        if required == ScreenKind::Single {
            self.single_changes.send_replace(());
        }
    }

    pub(super) fn reserve_socket(self: &Arc<Self>, author: &QuestionAuthor) -> Result<SocketSlot> {
        if !author.is_for(&self.issuer) {
            return Err(Error::Unauthorized);
        }
        let mut records = self.records()?;
        if self.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        if !author.is_current() {
            return Err(Error::NotFound);
        }
        let pane = author.origin().pane_id;
        if records.sockets.len() >= CAPACITY || !records.sockets.insert(pane) {
            return Err(Error::Busy);
        }
        Ok(SocketSlot {
            broker: self.clone(),
            pane,
        })
    }

    pub(super) fn register(
        self: &Arc<Self>,
        connection: ConnectionGrant,
        kind: ScreenKind,
    ) -> Result<Screen> {
        if !connection.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        self.register_view(connection, None, kind)
    }

    pub(super) fn register_bridged(
        self: &Arc<Self>,
        connection: ConnectionGrant,
        actor: &Actor,
        kind: ScreenKind,
    ) -> Result<Screen> {
        use sodashitsu_machines::control::Role;
        if kind == ScreenKind::Text
            || actor.role() != Role::TerminalClient
            || !connection.belongs_to(&self.clients)
        {
            return Err(Error::Unauthorized);
        }
        let secret = actor.secret().ok_or(Error::Unauthorized)?;
        connection.check_session(&secret)?;
        self.register_view(connection, Some(actor.downgrade()), kind)
    }

    fn register_view(
        self: &Arc<Self>,
        connection: ConnectionGrant,
        attachment: Option<WeakActor>,
        kind: ScreenKind,
    ) -> Result<Screen> {
        let id = connection.id();
        let viewer = Arc::new(Viewer {
            connection,
            attachment,
            kind,
        });
        let mut records = self.records()?;
        viewer.publish(|| {
            if records.screens.contains_key(&id) {
                return Err(Error::Conflict);
            }
            records.screens.insert(id, viewer.clone());
            Ok(())
        })?;
        Ok(Screen {
            broker: self.clone(),
            viewer,
        })
    }

    pub(super) fn open(
        self: &Arc<Self>,
        author: QuestionAuthor,
        deadline: Instant,
        form: Form,
        media: Option<Prepared>,
    ) -> Result<Opened> {
        let id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
        let author = Arc::new(author);
        let form = Arc::new(form);
        let required_screen = if media.is_none() && form.is_terminal_single_choice() {
            ScreenKind::Single
        } else if media.is_none() && form.is_terminal_text() {
            ScreenKind::Text
        } else {
            ScreenKind::Full
        };
        let media = media.map(|prepared| {
            let (presentation, items) = prepared.into_parts();
            PublishedMedia {
                presentation,
                items,
            }
        });
        let (send, answer) = oneshot::channel();
        let mut records = self.records()?;
        if let Some(outcome) = self.check_open(&records, &author, required_screen)? {
            return Ok(Opened::Immediate(outcome));
        }
        if Instant::now() >= deadline {
            return Ok(Opened::Immediate(Outcome::Timeout {}));
        }
        if records.pending.contains_key(&id) {
            return Err(Error::Internal);
        }
        author
            .while_current(|| {
                records.pending.insert(
                    id,
                    Entry {
                        author: author.clone(),
                        form,
                        media,
                        required_screen,
                        deadline,
                        answer: send,
                    },
                );
                self.notify(required_screen);
            })
            .ok_or(Error::NotFound)?;
        Ok(Opened::Pending(Pending {
            broker: self.clone(),
            author,
            id,
            deadline,
            answer,
        }))
    }

    pub(super) fn preflight_media(&self, author: &QuestionAuthor) -> Result<Option<Outcome>> {
        self.check_open(&*self.records()?, author, ScreenKind::Full)
    }

    fn check_open(
        &self,
        records: &Records,
        author: &QuestionAuthor,
        required: ScreenKind,
    ) -> Result<Option<Outcome>> {
        if !author.is_for(&self.issuer) {
            return Err(Error::Unauthorized);
        }
        if self.clients.status() != Status::Running {
            return Ok(Some(Outcome::Cancelled {
                reason: Cancellation::ServerStopping,
            }));
        }
        if !author.is_current() {
            return Err(Error::NotFound);
        }
        if records.pending.len() >= CAPACITY
            || records
                .pending
                .values()
                .any(|entry| entry.author.origin().pane_id == author.origin().pane_id)
        {
            return Err(Error::Busy);
        }
        if !records
            .screens
            .values()
            .any(|viewer| viewer.kind.supports(required) && viewer.live())
        {
            return Ok(Some(Outcome::Unavailable {
                reason: Unavailable::NoScreen,
            }));
        }
        Ok(None)
    }

    fn settle(&self, records: &mut Records, id: Uuid, outcome: Option<Outcome>) {
        if let Some(entry) = records.pending.remove(&id) {
            if let Some(outcome) = outcome {
                let _ = entry.answer.send(outcome);
            }
            self.notify(entry.required_screen);
        }
    }
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct CloseGate {
    pub(super) entered: tokio::sync::Notify,
    pub(super) resume: tokio::sync::Notify,
}

#[cfg(test)]
impl Broker {
    pub(super) fn socket_count(&self) -> usize {
        self.records().unwrap().sockets.len()
    }

    pub(super) fn gate_screen_close(&self) -> Arc<CloseGate> {
        let gate = Arc::new(CloseGate::default());
        *self.test_close.lock().unwrap() = Some(gate.clone());
        gate
    }

    pub(super) async fn before_screen_close(&self) {
        let gate = self.test_close.lock().unwrap().take();
        if let Some(gate) = gate {
            gate.entered.notify_one();
            let _ = tokio::time::timeout(Duration::from_secs(3), gate.resume.notified()).await;
        }
    }

    pub(super) fn gate_media_send(&self) -> Arc<CloseGate> {
        let gate = Arc::new(CloseGate::default());
        *self.test_media_send.lock().unwrap() = Some(gate.clone());
        gate
    }

    pub(super) async fn before_media_send(&self) {
        let gate = self.test_media_send.lock().unwrap().take();
        if let Some(gate) = gate {
            gate.entered.notify_one();
            let _ = tokio::time::timeout(Duration::from_secs(3), gate.resume.notified()).await;
        }
    }
}

impl Pending {
    pub(super) async fn wait(mut self) -> Result<Outcome> {
        let mut server = self.broker.clients.subscribe();
        let shutdown = async {
            let _ = server.wait_for(|status| *status != Status::Running).await;
        };
        let end = tokio::select! { biased;
            received = &mut self.answer => return received.map_err(|_| Error::Closed),
            _ = shutdown => Outcome::Cancelled { reason: Cancellation::ServerStopping },
            _ = self.author.ended() => Outcome::Cancelled { reason: Cancellation::PaneEnded },
            _ = tokio::time::sleep_until(self.deadline) => Outcome::Timeout {},
        };
        {
            let mut records = self.broker.records()?;
            self.broker.settle(&mut records, self.id, Some(end));
        }
        (&mut self.answer).await.map_err(|_| Error::Closed)
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if let Ok(mut records) = self.broker.records() {
            self.broker.settle(&mut records, self.id, None);
        }
    }
}

impl Screen {
    pub(super) fn kind(&self) -> ScreenKind {
        self.viewer.kind
    }

    fn supported_entry<'a>(&self, records: &'a Records, id: Uuid) -> Option<&'a Entry> {
        records
            .pending
            .get(&id)
            .filter(|entry| self.kind().supports(entry.required_screen))
    }

    fn same_question<'a>(&self, records: &'a Records, id: Uuid, read: &Read) -> Result<&'a Entry> {
        self.supported_entry(records, id)
            .filter(|entry| Arc::ptr_eq(&entry.form, &read.form))
            .ok_or(Error::NotFound)
    }

    fn records(&self) -> Result<MutexGuard<'_, Records>> {
        let records = self.broker.records()?;
        self.viewer.connection.check()?;
        if !records
            .screens
            .get(&self.viewer.connection.id())
            .is_some_and(|viewer| Arc::ptr_eq(viewer, &self.viewer))
        {
            return Err(Error::Unauthorized);
        }
        Ok(records)
    }

    pub(super) fn changes(&self) -> watch::Receiver<()> {
        match self.kind() {
            ScreenKind::Full => self.broker.changes.subscribe(),
            ScreenKind::Single => self.broker.single_changes.subscribe(),
            ScreenKind::Text => self.broker.text_changes.subscribe(),
        }
    }

    #[cfg(test)]
    pub(super) fn list(&self) -> Result<Vec<Summary>> {
        self.with_list(Ok)
    }

    pub(super) fn with_list<T>(&self, send: impl FnOnce(Vec<Summary>) -> Result<T>) -> Result<T> {
        let records = self.records()?;
        self.viewer.publish(|| {
            let mut targets: Vec<_> = records
                .pending
                .iter()
                .filter(|(_, entry)| self.kind().supports(entry.required_screen))
                .collect();
            targets.sort_unstable_by_key(|(_, entry)| entry.author.origin().run_id);
            // The broker admits at most one question per pane. Keep each
            // distinct run in UUID order until the transport accepts the list.
            let mut held: Vec<_> = targets
                .into_iter()
                .filter_map(|(id, entry)| Some((id, entry, entry.author.lock_current()?)))
                .collect();
            // Preserve the existing order by question ID after acquiring the locks.
            held.sort_unstable_by_key(|(id, _, _)| **id);
            let rows = held
                .iter()
                .filter(|(_, entry, _)| entry.pending())
                .map(|(id, entry, _)| Summary {
                    id: **id,
                    origin: entry.author.origin().clone(),
                })
                .collect();
            send(rows)
        })
    }

    pub(super) fn read(&self, id: Uuid) -> Result<Read> {
        let records = self.records()?;
        self.viewer.publish(|| {
            let entry = self
                .supported_entry(&records, id)
                .filter(|entry| entry.current())
                .ok_or(Error::NotFound)?;
            Ok(read_entry(id, entry))
        })
    }

    pub(super) fn read_media(&self, request: &MediaRead) -> Result<(Read, Arc<Media>)> {
        let records = self.records()?;
        self.viewer.publish(|| {
            let entry = self
                .supported_entry(&records, request.question_id)
                .filter(|entry| entry.author.origin().run_id == request.run_id && entry.current())
                .ok_or(Error::NotFound)?;
            let item = entry
                .media
                .as_ref()
                .and_then(|media| media.items.get(request.media_id))
                .ok_or(Error::NotFound)?;
            if item.slice(request.offset).is_none() {
                return Err(Error::InvalidInput);
            }
            Ok((read_entry(request.question_id, entry), item.clone()))
        })
    }

    /// Recheck a prepared read after the socket is ready, immediately before sending.
    pub(super) fn with_current<T>(
        &self,
        id: Uuid,
        read: &Read,
        send: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let records = self.records()?;
        self.viewer.publish(|| {
            let entry = self.same_question(&records, id, read)?;
            entry
                .author
                .while_current(|| {
                    if !entry.pending() {
                        return Err(Error::NotFound);
                    }
                    send()
                })
                .ok_or(Error::NotFound)?
        })
    }

    pub(super) fn respond(&self, id: Uuid, run: Uuid, answers: Option<Submission>) -> Result<()> {
        let read = self.read(id)?;
        if read.summary.origin.run_id != run {
            return Err(Error::NotFound);
        }
        let outcome = match answers {
            Some(answers) => read
                .form
                .submission_outcome(answers)
                .map_err(|_| Error::InvalidInput)?,
            None => Outcome::Cancelled {
                reason: Cancellation::ScreenCancelled,
            },
        };
        let mut records = self.records()?;
        let entry = self.viewer.publish(|| {
            let author = self.same_question(&records, id, &read)?.author.clone();
            author
                .while_current(|| {
                    let entry = records
                        .pending
                        .get(&id)
                        .filter(|entry| entry.pending())
                        .ok_or(Error::NotFound)?;
                    debug_assert!(Arc::ptr_eq(&entry.author, &author));
                    records.pending.remove(&id).ok_or(Error::NotFound)
                })
                .ok_or(Error::NotFound)?
        })?;
        drop(records);
        let _ = entry.answer.send(outcome);
        self.broker.notify(entry.required_screen);
        Ok(())
    }
}

fn read_entry(id: Uuid, entry: &Entry) -> Read {
    Read {
        summary: Summary {
            id,
            origin: entry.author.origin().clone(),
        },
        form: entry.form.clone(),
        presentation: entry.media.as_ref().map(|media| media.presentation.clone()),
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        if let Ok(mut records) = self.broker.records() {
            records.screens.remove(&self.viewer.connection.id());
        }
    }
}
