//! Shared notification decisions in the current native protocol.
use crate::{json as wire, pane_invocation::parse_id};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use uuid::Uuid;

pub mod inbox;
pub mod live;
pub mod reply;
pub mod summary;

pub const SUBSCRIBE: &str = "notification_subscribe";
pub const CHANGED: &str = "notification_changed";
pub const CONFIRM_OPEN: &str = "notification_confirm_open";
pub const MAX_RECORDS: usize = 512;
pub const RETENTION_MS: u64 = 7 * 24 * 60 * 60 * 1000;
const MAX_TIMESTAMP_MS: u64 = (1 << 53) - 1;
const SCHEMA: u64 = 1;
pub const LIMITS: wire::Limits = wire::Limits {
    input_bytes: 196_608,
    output_bytes: 196_608,
    max_depth: 8,
    max_nodes: 8192,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Target {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
}

impl Target {
    fn extract(fields: &mut Map<String, Value>) -> wire::Result<Self> {
        Ok(Self {
            workspace_id: take_id(fields, "workspace_id")?,
            pane_id: take_id(fields, "pane_id")?,
            run_id: take_id(fields, "run_id")?,
        })
    }
}

fn take_id(fields: &mut Map<String, Value>, key: &str) -> wire::Result<Uuid> {
    fields
        .remove(key)
        .and_then(|value| value.as_str().and_then(parse_id))
        .ok_or(wire::Error::InvalidJson)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Waiting,
    Completed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Deferred,
    Resolved,
}

impl Status {
    fn extract(fields: &mut Map<String, Value>) -> wire::Result<Self> {
        match fields.remove("status").as_ref().and_then(Value::as_str) {
            Some("deferred") => Ok(Self::Deferred),
            Some("resolved") => Ok(Self::Resolved),
            _ => Err(wire::Error::InvalidJson),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Decision {
    #[serde(flatten)]
    pub target: Target,
    pub notice_id: Uuid,
    pub status: Status,
}

impl Decision {
    pub fn receipt_revision(self, value: Value) -> wire::Result<u64> {
        let Value::Object(mut fields) = value else {
            return Err(wire::Error::InvalidJson);
        };
        let revision = take_revision(&mut fields)?;
        let record = Record::parse(fields.remove("record").ok_or(wire::Error::InvalidJson)?)?;
        if revision == 0
            || !fields.is_empty()
            || record.target != self.target
            || record.notice.notice_id != self.notice_id
            || (record.status != self.status && record.status != Status::Resolved)
        {
            return Err(wire::Error::InvalidJson);
        }
        Ok(revision)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Open {
    #[serde(flatten)]
    pub target: Target,
    pub notice_id: Uuid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Current,
    ConfirmOpen,
    State,
    Subscribe,
    Update,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Current(Target),
    ConfirmOpen(Open),
    State,
    Subscribe,
    Update(Decision),
}

impl Request {
    pub fn parse(method: Method, params: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = params else {
            return Err(wire::Error::InvalidJson);
        };
        let result = match method {
            Method::Current => Self::Current(Target::extract(&mut fields)?),
            Method::ConfirmOpen => Self::ConfirmOpen(Open {
                target: Target::extract(&mut fields)?,
                notice_id: take_id(&mut fields, "notice_id")?,
            }),
            Method::State => Self::State,
            Method::Subscribe => Self::Subscribe,
            Method::Update => Self::Update(Decision {
                target: Target::extract(&mut fields)?,
                notice_id: take_id(&mut fields, "notice_id")?,
                status: Status::extract(&mut fields)?,
            }),
        };
        if !fields.is_empty() {
            return Err(wire::Error::InvalidJson);
        }
        Ok(result)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Notice {
    pub notice_id: Uuid,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub occurred_at: Option<u64>,
}

impl Notice {
    pub fn valid(&self) -> bool {
        match (self.kind, self.occurred_at) {
            (Kind::Waiting, None) => true,
            (Kind::Waiting | Kind::Completed, Some(at)) => at <= MAX_TIMESTAMP_MS,
            _ => false,
        }
    }

    pub(crate) fn extract(fields: &mut Map<String, Value>, notice_id: Uuid) -> wire::Result<Self> {
        let kind = match fields.remove("kind").as_ref().and_then(Value::as_str) {
            Some("waiting") => Kind::Waiting,
            Some("completed") => Kind::Completed,
            _ => return Err(wire::Error::InvalidJson),
        };
        let occurred_at = match kind {
            Kind::Waiting => fields
                .remove("occurred_at")
                .map(|value| {
                    value
                        .as_u64()
                        .filter(|at| *at <= MAX_TIMESTAMP_MS)
                        .ok_or(wire::Error::InvalidJson)
                })
                .transpose()?,
            Kind::Completed => Some(
                fields
                    .remove("occurred_at")
                    .and_then(|value| value.as_u64())
                    .filter(|at| *at <= MAX_TIMESTAMP_MS)
                    .ok_or(wire::Error::InvalidJson)?,
            ),
        };
        Ok(Self {
            notice_id,
            kind,
            occurred_at,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Record {
    #[serde(flatten)]
    target: Target,
    #[serde(flatten)]
    notice: Notice,
    status: Status,
    at: u64,
}

impl Record {
    fn parse(value: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = value else {
            return Err(wire::Error::InvalidJson);
        };
        let target = Target::extract(&mut fields)?;
        let notice_id = take_id(&mut fields, "notice_id")?;
        let status = Status::extract(&mut fields)?;
        let at = fields
            .remove("at")
            .and_then(|value| value.as_u64())
            .filter(|at| *at <= MAX_TIMESTAMP_MS)
            .ok_or(wire::Error::InvalidJson)?;
        let notice = Notice::extract(&mut fields, notice_id)?;
        if !fields.is_empty() {
            return Err(wire::Error::InvalidJson);
        }
        Ok(Self {
            target,
            notice,
            status,
            at,
        })
    }

    fn retained(&self, now: u64) -> bool {
        now.saturating_sub(self.at) < RETENTION_MS
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    revision: u64,
    records: Vec<Record>,
}

impl Snapshot {
    /// Per-connection projection for attached clients. Its revision is owned by
    /// the projection, so hidden completion changes cannot be observed.
    pub fn waiting_view(&self, now: u64) -> Self {
        Self {
            revision: 0,
            records: self
                .records
                .iter()
                .copied()
                .filter(|record| record.retained(now) && record.notice.kind == Kind::Waiting)
                .collect(),
        }
    }

    pub fn with_revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    pub fn updated(
        &self,
        decision: Decision,
        notice: Notice,
        now: u64,
    ) -> wire::Result<(Self, Record)> {
        if !notice.valid()
            || notice.notice_id != decision.notice_id
            || notice.notice_id.is_nil()
            || decision.target.workspace_id.is_nil()
            || decision.target.pane_id.is_nil()
            || decision.target.run_id.is_nil()
            || now > MAX_TIMESTAMP_MS
        {
            return Err(wire::Error::InvalidJson);
        }
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(wire::Error::InvalidJson)?;
        let mut records = Vec::with_capacity(self.records.len() + 1);
        let mut status = decision.status;
        for record in self
            .records
            .iter()
            .copied()
            .filter(|record| record.retained(now))
        {
            if record.notice.notice_id != notice.notice_id {
                records.push(record);
            } else {
                if record.target != decision.target || record.notice != notice {
                    return Err(wire::Error::InvalidJson);
                }
                if record.status == Status::Resolved {
                    status = Status::Resolved;
                }
            }
        }
        let record = Record {
            target: decision.target,
            notice,
            status,
            at: now,
        };
        records.push(record);
        if records.len() > MAX_RECORDS {
            records.remove(0);
        }
        Ok((Self { revision, records }, record))
    }

    fn current_records(&self, now: u64) -> Vec<&Record> {
        self.records
            .iter()
            .filter(|record| record.retained(now))
            .collect()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn decision_for(&self, live: live::LiveNotice) -> Option<Status> {
        self.record_for(live).map(|record| record.status)
    }

    pub fn active_decision_for(&self, live: live::LiveNotice, now: u64) -> Option<Status> {
        self.record_for(live)
            .filter(|record| record.retained(now))
            .map(|record| record.status)
    }

    fn record_for(&self, live: live::LiveNotice) -> Option<&Record> {
        self.records
            .iter()
            .find(|record| record.notice == live.notice && record.target == live.target)
    }

    pub fn read_state(value: Value) -> wire::Result<Self> {
        let Value::Object(fields) = value else {
            return Err(wire::Error::InvalidJson);
        };
        Self::parse_records(fields)
    }

    pub fn read_event(value: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = value else {
            return Err(wire::Error::InvalidJson);
        };
        if fields.remove("event").as_ref().and_then(Value::as_str) != Some(CHANGED) {
            return Err(wire::Error::InvalidJson);
        }
        Self::parse_records(fields)
    }

    pub fn state(&self, now: u64) -> Value {
        json!({"revision": self.revision.to_string(), "notices": self.current_records(now)})
    }

    pub fn event(&self, now: u64) -> Value {
        json!({"event": CHANGED, "revision": self.revision.to_string(),
            "notices": self.current_records(now)})
    }

    pub fn receipt(&self, record: Record) -> Value {
        json!({"revision": self.revision.to_string(), "record": record})
    }

    pub fn encode(&self) -> wire::Result<String> {
        wire::encode(
            &json!({"schema": SCHEMA, "revision": self.revision.to_string(), "notices": self.records}),
            LIMITS,
        )
    }

    pub fn parse(bytes: &[u8]) -> wire::Result<Self> {
        let Value::Object(mut fields) = wire::parse(bytes, LIMITS)? else {
            return Err(wire::Error::InvalidJson);
        };
        if fields.remove("schema").and_then(|value| value.as_u64()) != Some(SCHEMA) {
            return Err(wire::Error::InvalidJson);
        }
        Self::parse_records(fields)
    }

    fn parse_records(mut fields: Map<String, Value>) -> wire::Result<Self> {
        let revision = take_revision(&mut fields)?;
        let Some(Value::Array(raw)) = fields.remove("notices") else {
            return Err(wire::Error::InvalidJson);
        };
        if !fields.is_empty() || raw.len() > MAX_RECORDS || raw.len() as u64 > revision {
            return Err(wire::Error::InvalidJson);
        }
        let mut seen = HashSet::with_capacity(raw.len());
        let mut records = Vec::with_capacity(raw.len());
        for value in raw {
            let record = Record::parse(value)?;
            if !seen.insert(record.notice.notice_id) {
                return Err(wire::Error::InvalidJson);
            }
            records.push(record);
        }
        Ok(Self { revision, records })
    }
}

fn take_revision(fields: &mut Map<String, Value>) -> wire::Result<u64> {
    fields
        .remove("revision")
        .and_then(|value| {
            let text = value.as_str()?;
            let number = text.parse::<u64>().ok()?;
            (number.to_string() == text).then_some(number)
        })
        .ok_or(wire::Error::InvalidJson)
}

#[cfg(test)]
mod tests;
