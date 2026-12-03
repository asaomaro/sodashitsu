//! A single owner serializes reservation mutations and durable deliveries.
use super::{
    Error, Result,
    caller::CallerGrant,
    lifecycle::{Clients, Status},
    storage::StateFiles,
};
use serde::{Deserialize, Deserializer, Serialize};
use sodashitsu_protocol::desktop_reminders::{
    Arrival, CreateReservation, Receipt, Reservation, Snapshot,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Semaphore, mpsc, oneshot, watch};
use uuid::Uuid;

pub(super) const MAX_DOCUMENT_BYTES: usize = sodashitsu_protocol::json::MAX_INPUT_BYTES;
const MAX_PER_DEVICE: usize = 64;
const MAX_TOTAL: usize = 256;
const MAX_FUTURE_MS: u64 = 366 * 24 * 60 * 60 * 1000;
fn device_id<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Uuid, D::Error> {
    let s = String::deserialize(d)?;
    let v = Uuid::parse_str(&s).map_err(serde::de::Error::custom)?;
    if v.is_nil() || v.to_string() != s {
        return Err(serde::de::Error::custom("invalid UUID"));
    }
    Ok(v)
}
#[derive(Clone, Serialize, Deserialize)]
struct OwnedReservation {
    #[serde(deserialize_with = "device_id")]
    device_id: Uuid,
    #[serde(flatten)]
    value: Reservation,
}
#[derive(Clone, Serialize, Deserialize)]
struct OwnedArrival {
    #[serde(deserialize_with = "device_id")]
    device_id: Uuid,
    #[serde(flatten)]
    value: Arrival,
}

#[derive(Default)]
struct Count(usize);
impl Write for Count {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self
            .0
            .checked_add(bytes.len())
            .ok_or_else(|| std::io::Error::other("reminder size overflow"))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn encoded_size(value: &impl Serialize) -> Result<usize> {
    let mut count = Count::default();
    serde_json::to_writer(&mut count, value).map_err(|_| Error::ResourceLimit)?;
    Ok(count.0)
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Document {
    schema_version: u8,
    revision: u64,
    reservations: Vec<OwnedReservation>,
    inbox: Vec<OwnedArrival>,
}
impl Default for Document {
    fn default() -> Self {
        Self {
            schema_version: 1,
            revision: 0,
            reservations: Vec::new(),
            inbox: Vec::new(),
        }
    }
}
impl Document {
    pub(super) fn parse(bytes: &[u8]) -> Result<Self> {
        let value = sodashitsu_protocol::json::parse(
            bytes,
            sodashitsu_protocol::json::Limits {
                input_bytes: MAX_DOCUMENT_BYTES,
                output_bytes: MAX_DOCUMENT_BYTES,
                max_depth: 8,
                max_nodes: 8192,
            },
        )
        .map_err(|_| Error::InvalidState)?;
        for (key, allowed) in [
            (
                "reservations",
                &["device_id", "id", "due_at_ms", "title", "body", "delivered"][..],
            ),
            (
                "inbox",
                &[
                    "device_id",
                    "id",
                    "due_at_ms",
                    "title",
                    "body",
                    "arrived_at_ms",
                    "arrival_revision",
                ][..],
            ),
        ] {
            let rows = value
                .get(key)
                .and_then(|v| v.as_array())
                .ok_or(Error::InvalidState)?;
            if rows.iter().any(|row| {
                row.as_object().is_none_or(|o| {
                    o.len() != allowed.len() || allowed.iter().any(|key| !o.contains_key(*key))
                })
            }) {
                return Err(Error::InvalidState);
            }
        }
        let doc: Self = serde_json::from_value(value).map_err(|_| Error::InvalidState)?;
        if !doc.valid() {
            return Err(Error::InvalidState);
        }
        Ok(doc)
    }
    fn valid(&self) -> bool {
        if self.schema_version != 1
            || self.reservations.len() > MAX_TOTAL
            || self.inbox.len() > MAX_TOTAL
        {
            return false;
        }
        let mut reservations = BTreeSet::new();
        let mut arrivals = BTreeSet::new();
        let mut counts = BTreeMap::<Uuid, (usize, usize)>::new();
        for row in &self.reservations {
            if row.device_id.is_nil()
                || !row.value.valid()
                || !reservations.insert((row.device_id, row.value.id))
            {
                return false;
            }
            let count = counts.entry(row.device_id).or_default();
            count.0 += 1;
            if !row.value.delivered {
                count.1 += 1;
            }
        }
        for row in &self.inbox {
            if row.device_id.is_nil()
                || !row.value.valid()
                || row.value.arrival_revision == 0
                || row.value.arrival_revision > self.revision
                || row.value.arrived_at_ms < row.value.due_at_ms
                || !arrivals.insert((row.device_id, row.value.id))
            {
                return false;
            }
            if let Some(reservation) = self
                .reservations
                .iter()
                .find(|r| r.device_id == row.device_id && r.value.id == row.value.id)
            {
                if !reservation.value.delivered
                    || reservation.value.due_at_ms != row.value.due_at_ms
                    || reservation.value.title != row.value.title
                    || reservation.value.body != row.value.body
                {
                    return false;
                }
            }
            counts.entry(row.device_id).or_default().1 += 1;
        }
        counts.values().all(|&(reservations, pending)| {
            reservations <= MAX_PER_DEVICE && pending <= MAX_PER_DEVICE
        }) && counts.values().map(|v| v.1).sum::<usize>() <= MAX_TOTAL
            && self
                .size_with_arrivals()
                .is_ok_and(|size| size <= MAX_DOCUMENT_BYTES)
    }
    // Reserve the exact escaped size of each future arrival, with maximum-width
    // timestamps and revision. Changing delivered from false to true only shrinks.
    fn size_with_arrivals(&self) -> Result<usize> {
        let digits = |n: u64| n.checked_ilog10().unwrap_or(0) as usize + 1;
        let mut size = encoded_size(self)?
            .checked_add(digits(u64::MAX) - digits(self.revision))
            .ok_or(Error::ResourceLimit)?;
        let mut inbox_len = self.inbox.len();
        for row in self.reservations.iter().filter(|row| !row.value.delivered) {
            let arrival = OwnedArrival {
                device_id: row.device_id,
                value: Arrival {
                    id: row.value.id,
                    due_at_ms: row.value.due_at_ms,
                    title: row.value.title.clone(),
                    body: row.value.body.clone(),
                    arrived_at_ms: u64::MAX,
                    arrival_revision: u64::MAX,
                },
            };
            size = size
                .checked_add(encoded_size(&arrival)?)
                .and_then(|n| n.checked_add(usize::from(inbox_len != 0)))
                .ok_or(Error::ResourceLimit)?;
            inbox_len += 1;
        }
        Ok(size)
    }
    fn next_revision(&self) -> Result<u64> {
        self.revision.checked_add(1).ok_or(Error::ResourceLimit)
    }
    fn snapshot(&self, device: Uuid) -> Snapshot {
        let mut reservations: Vec<_> = self
            .reservations
            .iter()
            .filter(|r| r.device_id == device)
            .map(|r| r.value.clone())
            .collect();
        reservations.sort_by_key(|r| (r.due_at_ms, r.id));
        let mut inbox: Vec<_> = self
            .inbox
            .iter()
            .filter(|r| r.device_id == device)
            .map(|r| r.value.clone())
            .collect();
        inbox.sort_by_key(|r| std::cmp::Reverse((r.arrived_at_ms, r.id)));
        Snapshot {
            revision: self.revision,
            reservations,
            inbox,
        }
    }
    fn apply(&self, device: Uuid, change: Change, now: u64) -> Result<(Self, Uuid)> {
        let mut next = self.clone();
        let id = match change {
            Change::Create(input) => {
                if !input.valid()
                    || input.due_at_ms <= now
                    || input.due_at_ms > now.saturating_add(MAX_FUTURE_MS)
                {
                    return Err(Error::InvalidInput);
                }
                let id = input.id;
                if self
                    .reservations
                    .iter()
                    .any(|r| r.device_id == device && r.value.id == id)
                    || self
                        .inbox
                        .iter()
                        .any(|r| r.device_id == device && r.value.id == id)
                {
                    return Err(Error::Conflict);
                }
                next.reservations.push(OwnedReservation {
                    device_id: device,
                    value: Reservation {
                        id,
                        due_at_ms: input.due_at_ms,
                        title: input.title,
                        body: input.body,
                        delivered: false,
                    },
                });
                id
            }
            Change::Remove(id) => {
                let old = next.reservations.len();
                next.reservations
                    .retain(|r| r.device_id != device || r.value.id != id);
                if old == next.reservations.len() {
                    return Err(Error::NotFound);
                }
                id
            }
            Change::Ack(id) => {
                let old = next.inbox.len();
                next.inbox
                    .retain(|r| r.device_id != device || r.value.id != id);
                if old == next.inbox.len() {
                    return Err(Error::NotFound);
                }
                id
            }
        };
        next.revision = self.next_revision()?;
        if !next.valid() {
            return Err(Error::ResourceLimit);
        }
        Ok((next, id))
    }
    fn due(&self, now: u64) -> Result<Option<Self>> {
        let mut due: Vec<usize> = self
            .reservations
            .iter()
            .enumerate()
            .filter(|(_, row)| !row.value.delivered && row.value.due_at_ms <= now)
            .map(|(index, _)| index)
            .collect();
        if due.is_empty() {
            return Ok(None);
        }
        due.sort_by_key(|&index| {
            let row = &self.reservations[index];
            (row.value.due_at_ms, row.value.id, row.device_id)
        });
        let mut next = self.clone();
        next.revision = self.next_revision()?;
        for index in due {
            let row = &mut next.reservations[index];
            row.value.delivered = true;
            next.inbox.push(OwnedArrival {
                device_id: row.device_id,
                value: Arrival {
                    id: row.value.id,
                    due_at_ms: row.value.due_at_ms,
                    title: row.value.title.clone(),
                    body: row.value.body.clone(),
                    arrived_at_ms: now,
                    arrival_revision: next.revision,
                },
            });
        }
        if !next.valid() {
            return Err(Error::InvalidState);
        }
        Ok(Some(next))
    }
}
fn now() -> Result<u64> {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::Internal)?
            .as_millis(),
    )
    .map_err(|_| Error::Internal)
}
pub(super) enum Change {
    Create(CreateReservation),
    Remove(Uuid),
    Ack(Uuid),
}
struct Job {
    caller: CallerGrant,
    device: Uuid,
    change: Change,
    reply: oneshot::Sender<Result<Receipt>>,
}
#[derive(Clone)]
pub(super) struct Broker {
    pub(super) bodies: Arc<Semaphore>,
    jobs: mpsc::Sender<Job>,
    current: watch::Receiver<Option<Arc<Document>>>,
}
pub(super) struct Owner {
    clients: Arc<Clients>,
    files: Arc<StateFiles>,
    receiver: mpsc::Receiver<Job>,
    current: watch::Sender<Option<Arc<Document>>>,
    recoverable: bool,
}
impl Broker {
    pub(super) fn prepare(
        files: Arc<StateFiles>,
        clients: Arc<Clients>,
        loaded: Result<Document>,
    ) -> (Self, Owner) {
        let (jobs, receiver) = mpsc::channel(8);
        let (current, view) = watch::channel(loaded.ok().map(Arc::new));
        (
            Self {
                bodies: Arc::new(Semaphore::new(4)),
                jobs,
                current: view,
            },
            Owner {
                clients,
                files,
                receiver,
                current,
                recoverable: false,
            },
        )
    }
    pub(super) fn snapshot(&self, caller: &CallerGrant, device: Uuid) -> Result<Snapshot> {
        caller
            .with_held_login(|| Some(self.current.borrow().clone()))
            .ok_or(Error::Unauthorized)?
            .ok_or(Error::Persistence)
            .map(|doc| doc.snapshot(device))
    }
    pub(super) async fn change(
        &self,
        caller: CallerGrant,
        device: Uuid,
        change: Change,
    ) -> Result<Receipt> {
        let (reply, result) = oneshot::channel();
        caller
            .clone()
            .with_held_login(|| {
                Some(self.jobs.try_send(Job {
                    caller,
                    device,
                    change,
                    reply,
                }))
            })
            .ok_or(Error::Unauthorized)?
            .map_err(|e| match e {
                mpsc::error::TrySendError::Full(_) => Error::Busy,
                mpsc::error::TrySendError::Closed(_) => Error::Closed,
            })?;
        result.await.map_err(|_| Error::OutcomeUnknown)?
    }
}
impl Owner {
    async fn save(&mut self, next: Document) -> Result<()> {
        let bytes = serde_json::to_vec(&next).map_err(|_| Error::Persistence)?;
        if bytes.len() > MAX_DOCUMENT_BYTES {
            return Err(Error::ResourceLimit);
        }
        match self.files.save_reminders(bytes).await {
            Ok(()) => {
                self.current.send_replace(Some(Arc::new(next)));
                Ok(())
            }
            Err(Error::OutcomeUnknown) => {
                self.current.send_replace(None);
                self.recoverable = true;
                Err(Error::OutcomeUnknown)
            }
            Err(error) => Err(error),
        }
    }
    pub(super) async fn run(mut self) -> Result<()> {
        let mut status = self.clients.subscribe();
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        while self.clients.status() == Status::Running {
            tokio::select! { biased;
                _ = status.changed() => {},
                _ = tick.tick() => {
                    let current = self.current.borrow().clone();
                    if let Some(current) = current { if let Ok(Some(next)) = now().and_then(|now| current.due(now)) { let _ = self.save(next).await; } }
                    else if self.recoverable { if let Ok(document) = self.files.load_reminders().await { self.current.send_replace(Some(Arc::new(document))); self.recoverable = false; } }
                }
                Some(job) = self.receiver.recv() => {
                    let current = self.current.borrow().clone();
                    let result = if !job.caller.belongs_to(&self.clients) || !job.caller.owner_current() { Err(Error::Unauthorized) } else if let Some(current) = current {
                        match now().and_then(|now| current.apply(job.device, job.change, now)) { Ok((next,id)) => { let revision = next.revision; self.save(next).await.map(|_| Receipt { id, revision }) }, Err(error) => Err(error) }
                    } else { Err(Error::Persistence) };
                    let _ = job.reply.send(result);
                }
            }
        }
        self.receiver.close();
        while let Some(job) = self.receiver.recv().await {
            let _ = job.reply.send(Err(Error::Closed));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }
    fn create(n: u128, due: u64) -> Change {
        Change::Create(CreateReservation {
            id: id(n),
            due_at_ms: due,
            title: "見出し".into(),
            body: "本文".into(),
        })
    }
    #[test]
    fn empty_and_saved_documents_roundtrip() {
        let empty = Document::default();
        assert!(Document::parse(&serde_json::to_vec(&empty).unwrap()).is_ok());
        let doc = empty.apply(id(1), create(10, 200), 100).unwrap().0;
        let bytes = serde_json::to_vec(&doc).unwrap();
        let recovered = Document::parse(&bytes).unwrap();
        assert_eq!(serde_json::to_vec(&recovered).unwrap(), bytes);
    }
    #[test]
    fn escaped_body_budget_rejects_without_mutation_and_all_accepted_arrive() {
        let mut doc = Document::default();
        let body = "\u{0001}".repeat(4096);
        let mut accepted = 0;
        for n in 0..256_u128 {
            let device = id(1 + n / 64);
            let input = Change::Create(CreateReservation {
                id: id(1000 + n),
                due_at_ms: 200,
                title: "x".into(),
                body: body.clone(),
            });
            let before = serde_json::to_vec(&doc).unwrap();
            match doc.apply(device, input, 100) {
                Ok((next, _)) => {
                    doc = next;
                    accepted += 1;
                }
                Err(Error::ResourceLimit) => {
                    assert_eq!(serde_json::to_vec(&doc).unwrap(), before);
                    break;
                }
                Err(_) => panic!("unexpected create error"),
            }
        }
        assert!(accepted > 64 && accepted < 256);
        let recovered = Document::parse(&serde_json::to_vec(&doc).unwrap()).unwrap();
        let arrived = recovered.due(200).unwrap().unwrap();
        assert_eq!(arrived.inbox.len(), accepted);
        assert!(arrived.inbox.iter().all(|row| row.value.body == body));
        assert!(Document::parse(&serde_json::to_vec(&arrived).unwrap()).is_ok());
    }
    #[test]
    fn due_delete_ack_and_recovery_keep_one_durable_arrival() {
        let d = id(1);
        let other = id(2);
        let (doc, _) = Document::default()
            .apply(d, create(10, 1001), 1000)
            .unwrap();
        assert!(matches!(
            doc.apply(other, Change::Remove(id(10)), 1000),
            Err(Error::NotFound)
        ));
        assert!(doc.due(1000).unwrap().is_none());
        let delivered = doc.due(1001).unwrap().unwrap();
        assert_eq!(delivered.snapshot(d).inbox.len(), 1);
        assert!(delivered.due(2000).unwrap().is_none());
        let (without_reservation, _) = delivered.apply(d, Change::Remove(id(10)), 2000).unwrap();
        assert_eq!(without_reservation.snapshot(d).inbox[0].body, "本文");
        let recovered =
            Document::parse(&serde_json::to_vec(&without_reservation).unwrap()).unwrap();
        let (acked, _) = recovered.apply(d, Change::Ack(id(10)), 2000).unwrap();
        assert!(acked.snapshot(d).inbox.is_empty());
        assert!(matches!(
            acked.apply(d, Change::Ack(id(10)), 2000),
            Err(Error::NotFound)
        ));
        let (removed, _) = doc.apply(d, Change::Remove(id(10)), 1000).unwrap();
        assert!(removed.due(1001).unwrap().is_none());
    }
    #[test]
    fn bounds_identity_and_invalid_persisted_shape_are_strict() {
        let d = id(1);
        let mut doc = Document::default();
        assert!(matches!(
            doc.apply(d, create(1, 100), 100),
            Err(Error::InvalidInput)
        ));
        assert!(matches!(
            doc.apply(d, create(1, 100 + MAX_FUTURE_MS + 1), 100),
            Err(Error::InvalidInput)
        ));
        for n in 1..=64 {
            doc = doc.apply(d, create(n, 200), 100).unwrap().0;
        }
        assert!(matches!(
            doc.apply(d, create(65, 200), 100),
            Err(Error::ResourceLimit)
        ));
        assert!(matches!(
            doc.apply(d, create(1, 200), 100),
            Err(Error::Conflict)
        ));
        let mut value = serde_json::to_value(&doc).unwrap();
        value["reservations"][0]["extra"] = serde_json::json!(true);
        assert!(Document::parse(&serde_json::to_vec(&value).unwrap()).is_err());
        assert!(
            Document::parse(
                br#"{"schema_version":1,"revision":0,"revision":0,"reservations":[],"inbox":[]}"#
            )
            .is_err()
        );
    }
    #[test]
    fn same_deadline_delivers_all_due_in_one_revision_and_order() {
        let device = id(1);
        let mut doc = Document::default();
        for n in (10..16).rev() {
            doc = doc.apply(device, create(n, 200), 100).unwrap().0;
        }
        doc = doc.apply(device, create(99, 201), 100).unwrap().0;
        let revision = doc.revision;
        let delivered = doc.due(200).unwrap().unwrap();
        assert_eq!(delivered.revision, revision + 1);
        assert_eq!(
            delivered
                .inbox
                .iter()
                .map(|row| row.value.id)
                .collect::<Vec<_>>(),
            (10..16).map(id).collect::<Vec<_>>()
        );
        assert!(
            delivered
                .inbox
                .iter()
                .all(|row| row.value.arrival_revision == delivered.revision)
        );
        assert!(
            !delivered
                .reservations
                .iter()
                .find(|row| row.value.id == id(99))
                .unwrap()
                .value
                .delivered
        );
        let restored = Document::parse(&serde_json::to_vec(&delivered).unwrap()).unwrap();
        assert_eq!(restored.inbox.len(), 6);
        assert!(restored.due(200).unwrap().is_none());
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn accepted_save_survives_caller_drop_and_queued_revoked_caller_is_rejected() {
        let f = crate::runtime::http::AgentHttpFixture::new().await;
        let shared = &f.server.shared;
        let secret = shared.auth.cookies().parse(Some(&f.cookie)).unwrap();
        let caller = CallerGrant::new(shared.auth.clone(), shared.clients.clone(), secret).unwrap();
        let device = id(101);
        let due = now().unwrap() + 60000;
        let (entered, release) = shared.files.pause_next_reminder_save();
        let broker = shared.reminders.clone();
        let first_caller = caller.clone();
        let first =
            tokio::spawn(
                async move { broker.change(first_caller, device, create(201, due)).await },
            );
        entered.await.unwrap();
        first.abort();
        let broker = shared.reminders.clone();
        let second_caller = caller.clone();
        let second =
            tokio::spawn(
                async move { broker.change(second_caller, device, create(202, due)).await },
            );
        tokio::time::timeout(Duration::from_secs(2), async {
            while shared.reminders.jobs.capacity() == 8 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let mut reset = shared
            .auth
            .submit(crate::auth::Command::ResetToken)
            .unwrap();
        assert!(!caller.owner_current());
        release.send(()).unwrap();
        reset.wait().await.unwrap();
        assert!(matches!(second.await.unwrap(), Err(Error::Unauthorized)));
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let current = shared.reminders.current.borrow().clone();
                if current
                    .as_ref()
                    .is_some_and(|doc| doc.snapshot(device).reservations.len() == 1)
                {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let current = shared.reminders.current.borrow().clone().unwrap();
        assert_eq!(current.snapshot(device).reservations[0].id, id(201));
        f.finish().await;
    }
}
