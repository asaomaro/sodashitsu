use super::{Error, Result};
use crate::runtime::lifecycle::ConnectionGrant;
use serde::Serialize;
use serde_json::Value;
use sodashitsu_display::{ActionRate, Format, Id, Kind, Metadata, Now, Target};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};
use uuid::Uuid;

pub(super) const PANES: usize = 64;
pub(super) const PREPARED: usize = 64;
pub(super) const QUEUE: usize = 16;
pub(super) const QUEUE_BYTES: usize = 8 * 1024 * 1024;
pub(super) const METADATA_BYTES: usize = 128 * 1024;
pub(super) const ACK_MS: u64 = 3000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Capabilities {
    pub panel: bool,
    pub band: bool,
    pub actions: bool,
    pub script_html: bool,
    pub collapse: bool,
}
impl Capabilities {
    pub fn accepts(self, metadata: &Metadata) -> bool {
        (match metadata.kind() {
            Kind::Panel => self.panel,
            Kind::Band => self.band,
        }) && (metadata.format() != Format::ScriptHtml || self.script_html)
    }
    fn parse(value: &Value) -> Result<Self> {
        let object = fields(
            value,
            &["panel", "band", "actions", "script_html", "collapse"],
        )?;
        let flag = |key| {
            object
                .get(key)
                .and_then(Value::as_bool)
                .ok_or(Error::InvalidInput)
        };
        Ok(Self {
            panel: flag("panel")?,
            band: flag("band")?,
            actions: flag("actions")?,
            script_html: flag("script_html")?,
            collapse: flag("collapse")?,
        })
    }
}
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub(super) struct Counts {
    pub panel: usize,
    pub band: usize,
    pub actions: usize,
    #[serde(rename = "scriptHtml")]
    pub script_html: usize,
    pub collapse: usize,
}
#[derive(Debug)]
pub(super) struct Subscribe {
    pub panes: BTreeSet<Id>,
    pub capabilities: Capabilities,
}
impl Subscribe {
    pub fn parse(value: &Value) -> Result<Self> {
        let object = fields(value, &["pane_ids", "capabilities"])?;
        let list = object
            .get("pane_ids")
            .and_then(Value::as_array)
            .ok_or(Error::InvalidInput)?;
        if list.len() > PANES {
            return Err(Error::ObservationLimit);
        }
        let mut panes = BTreeSet::new();
        for value in list {
            if !panes.insert(id(value)?) {
                return Err(Error::InvalidInput);
            }
        }
        Ok(Self {
            panes,
            capabilities: Capabilities::parse(
                object.get("capabilities").ok_or(Error::InvalidInput)?,
            )?,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FrameState {
    Ready,
    Closed,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub subscription: Id,
    pub target: Target,
    pub state: FrameState,
}
impl Frame {
    pub fn parse(value: &Value) -> Result<Self> {
        let object = fields(
            value,
            &["subscription", "pane_id", "id", "version", "state"],
        )?;
        let read = |key| object.get(key).ok_or(Error::InvalidInput).and_then(id);
        let state = match object.get("state").and_then(Value::as_str) {
            Some("ready") => FrameState::Ready,
            Some("closed") => FrameState::Closed,
            _ => return Err(Error::InvalidInput),
        };
        Ok(Self {
            subscription: read("subscription")?,
            target: Target::new(read("pane_id")?, read("id")?, read("version")?),
            state,
        })
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Ack {
    pub subscription: Id,
    pub message_id: Id,
}
impl Ack {
    pub fn parse(value: &Value) -> Result<Self> {
        let object = fields(value, &["subscription", "message_id"])?;
        Ok(Self {
            subscription: id(object.get("subscription").ok_or(Error::InvalidInput)?)?,
            message_id: id(object.get("message_id").ok_or(Error::InvalidInput)?)?,
        })
    }
}
fn fields<'a>(value: &'a Value, keys: &[&str]) -> Result<&'a serde_json::Map<String, Value>> {
    let object = value.as_object().ok_or(Error::InvalidInput)?;
    if object.len() != keys.len() || object.keys().any(|key| !keys.contains(&key.as_str())) {
        return Err(Error::InvalidInput);
    }
    Ok(object)
}
fn id(value: &Value) -> Result<Id> {
    Id::parse(value.as_str().ok_or(Error::InvalidInput)?).map_err(|_| Error::InvalidInput)
}

// dataは正確なnative JSONを入れたdata_json文字列であり、metadataとは別のqueueで保持する。
pub(super) struct Queued {
    pub target: Target,
    pub message_id: Id,
    pub encoded: Arc<str>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MessageKind {
    Metadata,
    Data(Target),
}
pub(super) struct Flight {
    pub message_id: Id,
    pub kind: MessageKind,
    pub encoded: Option<Arc<str>>,
    pub bytes: usize,
    pub deadline: u64,
    pub accepted: bool,
    pub fence: Option<Arc<super::delivery::MetadataFence>>,
    pub cancelled: bool,
}
pub(super) struct Subscription {
    pub id: Id,
    pub panes: BTreeSet<Id>,
    pub capabilities: Capabilities,
    pub ready: BTreeMap<Id, Target>,
    pub queued: VecDeque<Queued>,
    pub active: Option<Flight>,
    pub bytes: usize,
    pub metadata_dirty: bool,
    pub prefer_metadata: bool,
    pub document: std::sync::Weak<sodashitsu_domain::SessionDocument>,
}
impl Subscription {
    pub fn new(id: Id, request: Subscribe) -> Self {
        Self {
            id,
            panes: request.panes,
            capabilities: request.capabilities,
            ready: BTreeMap::new(),
            queued: VecDeque::new(),
            active: None,
            bytes: 0,
            metadata_dirty: true,
            prefer_metadata: true,
            document: std::sync::Weak::new(),
        }
    }
    pub fn prepare(&mut self, target: Target) -> Result<()> {
        if !self.ready.contains_key(&target.id()) && self.ready.len() >= PREPARED {
            return Err(Error::ObservationLimit);
        }
        self.ready.insert(target.id(), target);
        Ok(())
    }
    pub fn close_frame(&mut self, target: Target) -> bool {
        let current = self.ready.get(&target.id()) == Some(&target);
        if current {
            self.ready.remove(&target.id());
        }
        self.discard_data(|queued| queued == target);
        current
    }
    pub fn current_ready(&self, target: Target) -> bool {
        self.ready.get(&target.id()) == Some(&target)
    }
    pub fn enqueue(&mut self, queued: Queued) -> bool {
        let active = usize::from(
            self.active
                .as_ref()
                .is_some_and(|flight| matches!(flight.kind, MessageKind::Data(_))),
        );
        if self.queued.len() + active >= QUEUE
            || queued.encoded.len() > QUEUE_BYTES.saturating_sub(self.bytes)
        {
            return false;
        }
        self.bytes += queued.encoded.len();
        self.queued.push_back(queued);
        true
    }
    pub fn discard_data(&mut self, remove: impl Fn(Target) -> bool) {
        self.queued.retain(|queued| {
            if remove(queued.target) {
                self.bytes -= queued.encoded.len();
                false
            } else {
                true
            }
        });
        let invalid = self.active.as_ref().is_some_and(
            |flight| matches!(flight.kind,MessageKind::Data(target) if remove(target)),
        );
        if invalid {
            let flight = self.active.as_mut().expect("selected active data");
            if flight.accepted {
                // 既にtransportへ渡したbytesは消せない。ACK窓とcreditだけを保持する。
                flight.cancelled = true;
                flight.encoded = None;
            } else {
                self.bytes -= flight.bytes;
                self.active = None;
            }
        }
    }
    pub fn invalidate(&mut self, target: Target) {
        self.close_frame(target);
        self.metadata_dirty = true;
    }
    pub fn replaced(&mut self, current: Target) {
        if let Some(old) = self.ready.get(&current.id()).copied()
            && old != current
        {
            self.ready.remove(&current.id());
        }
        self.discard_data(|target| target.id() == current.id() && target != current);
        self.metadata_dirty = true;
    }
    pub fn acknowledge(&mut self, id: Id) -> bool {
        if !self
            .active
            .as_ref()
            .is_some_and(|flight| flight.message_id == id && flight.accepted)
        {
            return false;
        }
        let flight = self.active.take().expect("matched active message");
        if matches!(flight.kind, MessageKind::Data(_)) {
            self.bytes -= flight.bytes;
        }
        true
    }
    pub fn begin_metadata(&mut self, id: Id, encoded: Arc<str>, now: Now) -> Result<()> {
        if self.active.is_some() {
            return Err(Error::Busy);
        }
        if encoded.len() > METADATA_BYTES {
            return Err(Error::ObservationLimit);
        }
        let deadline = now
            .monotonic_ms()
            .checked_add(ACK_MS)
            .ok_or(Error::ObservationLimit)?;
        self.active = Some(Flight {
            message_id: id,
            kind: MessageKind::Metadata,
            bytes: encoded.len(),
            encoded: Some(encoded),
            deadline,
            accepted: false,
            fence: None,
            cancelled: false,
        });
        self.metadata_dirty = false;
        self.prefer_metadata = false;
        Ok(())
    }
    pub fn begin_data(&mut self, now: Now) -> Result<bool> {
        if self.active.is_some() {
            return Err(Error::Busy);
        }
        let deadline = now
            .monotonic_ms()
            .checked_add(ACK_MS)
            .ok_or(Error::ObservationLimit)?;
        let Some(queued) = self.queued.pop_front() else {
            return Ok(false);
        };
        self.active = Some(Flight {
            message_id: queued.message_id,
            kind: MessageKind::Data(queued.target),
            bytes: queued.encoded.len(),
            encoded: Some(queued.encoded),
            deadline,
            accepted: false,
            fence: None,
            cancelled: false,
        });
        self.prefer_metadata = true;
        Ok(true)
    }
    pub fn expired(&self, now: Now) -> bool {
        self.active
            .as_ref()
            .is_some_and(|flight| now.monotonic_ms() >= flight.deadline)
    }
}
pub(super) struct Slot {
    pub epoch: Id,
    pub grant: ConnectionGrant,
    // subscriptionの置換/解除でaction rateを作り直さない。
    pub actions: ActionRate,
    pub body_readers: Arc<tokio::sync::Semaphore>,
    pub subscription: Option<Subscription>,
}
#[derive(Default)]
pub(super) struct Views {
    pub slots: BTreeMap<Uuid, Slot>,
}
impl Views {
    pub fn remove_target(&mut self, target: Target) {
        for slot in self.slots.values_mut() {
            if let Some(subscription) = &mut slot.subscription {
                subscription.invalidate(target);
            }
        }
    }
    pub fn replaced(&mut self, target: Target) {
        for slot in self.slots.values_mut() {
            if let Some(subscription) = &mut slot.subscription {
                subscription.replaced(target);
            }
        }
    }
    pub fn counts(&self, panes: &BTreeSet<Id>) -> Counts {
        let mut counts = Counts::default();
        for slot in self.slots.values() {
            if slot.grant.check().is_err() {
                continue;
            }
            let Some(subscription) = &slot.subscription else {
                continue;
            };
            if subscription.panes.is_disjoint(panes) {
                continue;
            }
            let capabilities = subscription.capabilities;
            counts.panel += usize::from(capabilities.panel);
            counts.band += usize::from(capabilities.band);
            counts.actions += usize::from(capabilities.actions);
            counts.script_html += usize::from(capabilities.script_html);
            counts.collapse += usize::from(capabilities.collapse);
        }
        counts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn id() -> Id {
        Id::new().unwrap()
    }
    fn target() -> Target {
        Target::new(id(), id(), id())
    }
    fn request() -> Subscribe {
        Subscribe::parse(&json!({"pane_ids":[],"capabilities":{"panel":true,"band":true,"actions":true,"script_html":true,"collapse":true}})).unwrap()
    }
    fn subscription() -> Subscription {
        Subscription::new(id(), request())
    }
    fn queued(target: Target, bytes: usize) -> Queued {
        Queued {
            target,
            message_id: id(),
            encoded: "x".repeat(bytes).into(),
        }
    }
    fn now(ms: u64) -> Now {
        Now::new(ms, 0).unwrap()
    }
    #[test]
    fn wire_rejects_aliases_duplicate_panes_noncanonical_ids_and_unknown_flags() {
        let a = id();
        let good = json!({"pane_ids":[a],"capabilities":{"panel":true,"band":false,"actions":true,"script_html":false,"collapse":true}});
        assert!(Subscribe::parse(&good).is_ok());
        for (key, value) in [
            ("pane_ids", json!([a, a])),
            ("pane_ids", json!([a.to_string().replace('-', "")])),
            ("pane_ids", json!(["00000000-0000-0000-0000-000000000000"])),
            ("panes", json!([])),
        ] {
            let mut wrong = good.clone();
            wrong[key] = value;
            assert!(Subscribe::parse(&wrong).is_err());
        }
        let mut wrong = good;
        wrong["capabilities"]["scriptHtml"] = json!(true);
        assert!(Subscribe::parse(&wrong).is_err());
        let target = target();
        let frame = json!({"subscription":id(),"pane_id":target.pane(),"id":target.id(),"version":target.version(),"state":"ready"});
        assert_eq!(Frame::parse(&frame).unwrap().state, FrameState::Ready);
        let mut wrong = frame;
        wrong["rev"] = json!(1);
        assert!(Frame::parse(&wrong).is_err());
        assert!(Ack::parse(&json!({"subscription":id(),"message_id":id()})).is_ok());
        assert!(Ack::parse(&json!({"subscription":id(),"messageId":id()})).is_err());
    }
    #[test]
    fn active_data_counts_towards_both_queue_count_and_encoded_bytes() {
        let mut slot = subscription();
        let target = target();
        for _ in 0..QUEUE {
            assert!(slot.enqueue(queued(target, 16)));
        }
        slot.begin_data(now(0)).unwrap();
        assert!(!slot.enqueue(queued(target, 1)));
        assert_eq!(slot.bytes, QUEUE * 16);
        let active = slot.active.as_mut().unwrap();
        let message = active.message_id;
        active.accepted = true;
        assert!(slot.acknowledge(message));
        assert!(slot.enqueue(queued(target, 1)));
        let mut slot = subscription();
        assert!(slot.enqueue(queued(target, QUEUE_BYTES)));
        slot.begin_data(now(0)).unwrap();
        assert!(!slot.enqueue(queued(target, 1)));
        let active = slot.active.as_mut().unwrap();
        active.accepted = true;
        let message = active.message_id;
        assert!(slot.acknowledge(message));
        assert_eq!(slot.bytes, 0);
    }
    #[test]
    fn stale_closed_frames_never_remove_the_new_version_and_sent_credit_waits_for_ack() {
        let mut slot = subscription();
        let old = target();
        let new = Target::new(old.pane(), old.id(), id());
        slot.prepare(old).unwrap();
        assert!(slot.enqueue(queued(old, 100)));
        slot.replaced(new);
        assert!(slot.ready.is_empty());
        assert_eq!(slot.bytes, 0);
        slot.prepare(new).unwrap();
        assert!(slot.enqueue(queued(new, 200)));
        assert!(!slot.close_frame(old));
        assert!(slot.current_ready(new));
        assert_eq!(slot.bytes, 200);
        slot.begin_data(now(0)).unwrap();
        let active = slot.active.as_mut().unwrap();
        let message = active.message_id;
        active.accepted = true;
        assert!(slot.close_frame(new));
        let active = slot.active.as_ref().unwrap();
        assert!(active.cancelled);
        assert!(active.encoded.is_none());
        assert_eq!(slot.bytes, 200);
        assert!(!slot.acknowledge(id()));
        assert!(slot.acknowledge(message));
        assert_eq!(slot.bytes, 0);
    }
    #[test]
    fn unsent_invalidated_data_releases_credit_and_old_ack_cannot_unlock_a_new_message() {
        let mut slot = subscription();
        let target = target();
        slot.enqueue(queued(target, 100));
        slot.begin_data(now(0)).unwrap();
        let old = slot.active.as_ref().unwrap().message_id;
        slot.invalidate(target);
        assert!(slot.active.is_none());
        assert_eq!(slot.bytes, 0);
        slot.begin_metadata(id(), "[]".into(), now(1)).unwrap();
        assert!(!slot.acknowledge(old));
        assert!(slot.active.is_some());
        assert_eq!(slot.begin_data(now(1)), Err(Error::Busy));
    }
    #[test]
    fn ack_deadline_and_overflow_are_bounded_without_consuming_a_queued_message() {
        let mut slot = subscription();
        slot.enqueue(queued(target(), 1));
        assert_eq!(slot.begin_data(now(u64::MAX)), Err(Error::ObservationLimit));
        assert_eq!(slot.queued.len(), 1);
        slot.begin_data(now(0)).unwrap();
        assert!(!slot.expired(now(2999)));
        assert!(slot.expired(now(3000)));
        assert_eq!(
            slot.begin_metadata(id(), "[]".into(), now(0)),
            Err(Error::Busy)
        );
        let mut empty = subscription();
        assert_eq!(
            empty.begin_metadata(id(), "x".repeat(METADATA_BYTES + 1).into(), now(0)),
            Err(Error::ObservationLimit)
        );
        assert!(empty.active.is_none());
    }
    #[test]
    fn prepared_frame_capacity_is_sixty_four_and_replacing_a_version_does_not_spend_an_extra_slot()
    {
        let mut subscription = subscription();
        let first = target();
        subscription.prepare(first).unwrap();
        for _ in 1..64 {
            subscription.prepare(target()).unwrap();
        }
        assert_eq!(subscription.prepare(target()), Err(Error::ObservationLimit));
        let fresh = Target::new(first.pane(), first.id(), id());
        subscription.prepare(fresh).unwrap();
        assert_eq!(subscription.ready.len(), 64);
        assert!(!subscription.close_frame(first));
        assert!(subscription.current_ready(fresh));
    }
}
