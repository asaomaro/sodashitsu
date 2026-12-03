//! Current desktop reminder wire values. Device identity is routing, not authorization.
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

pub const MAX_BODY_BYTES: usize = 32 * 1024;
fn id<'de, D: Deserializer<'de>>(d: D) -> Result<Uuid, D::Error> {
    let text = String::deserialize(d)?;
    let value = Uuid::parse_str(&text).map_err(serde::de::Error::custom)?;
    if value.is_nil() || value.to_string() != text {
        return Err(serde::de::Error::custom("invalid UUID"));
    }
    Ok(value)
}
fn valid_title(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= 128
        && !value.chars().any(|c| matches!(c, '\0' | '\n' | '\r'))
}
fn valid_body(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 4096 && !value.contains('\0')
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CreateReservation {
    #[serde(deserialize_with = "id")]
    pub id: Uuid,
    pub due_at_ms: u64,
    pub title: String,
    pub body: String,
}
impl CreateReservation {
    pub fn valid(&self) -> bool {
        !self.id.is_nil() && valid_title(&self.title) && valid_body(&self.body)
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, ()> {
        let value = crate::json::parse(
            bytes,
            crate::json::Limits {
                input_bytes: MAX_BODY_BYTES,
                output_bytes: MAX_BODY_BYTES,
                max_depth: 4,
                max_nodes: 32,
            },
        )
        .map_err(|_| ())?;
        let value: Self = serde_json::from_value(value).map_err(|_| ())?;
        if value.valid() { Ok(value) } else { Err(()) }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Reservation {
    #[serde(deserialize_with = "id")]
    pub id: Uuid,
    pub due_at_ms: u64,
    pub title: String,
    pub body: String,
    pub delivered: bool,
}
impl Reservation {
    pub fn valid(&self) -> bool {
        valid_title(&self.title) && valid_body(&self.body) && !self.id.is_nil()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Arrival {
    #[serde(deserialize_with = "id")]
    pub id: Uuid,
    pub due_at_ms: u64,
    pub title: String,
    pub body: String,
    pub arrived_at_ms: u64,
    pub arrival_revision: u64,
}
impl Arrival {
    pub fn valid(&self) -> bool {
        !self.id.is_nil() && valid_title(&self.title) && valid_body(&self.body)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub revision: u64,
    pub reservations: Vec<Reservation>,
    pub inbox: Vec<Arrival>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    #[serde(deserialize_with = "id")]
    pub id: Uuid,
    pub revision: u64,
}
impl Snapshot {
    pub fn parse(bytes: &[u8]) -> Result<Self, ()> {
        let limit = 4 * 1024 * 1024;
        let value = crate::json::parse(
            bytes,
            crate::json::Limits {
                input_bytes: limit,
                output_bytes: limit,
                max_depth: 8,
                max_nodes: 4096,
            },
        )
        .map_err(|_| ())?;
        let value: Self = serde_json::from_value(value).map_err(|_| ())?;
        if value.reservations.len() > 64
            || value.inbox.len() > 64
            || value.reservations.iter().any(|r| !r.valid())
            || value.inbox.iter().any(|a| {
                !a.valid()
                    || a.arrival_revision == 0
                    || a.arrival_revision > value.revision
                    || a.arrived_at_ms < a.due_at_ms
            })
        {
            return Err(());
        }
        let mut reservations = std::collections::BTreeSet::new();
        let mut arrivals = std::collections::BTreeSet::new();
        if value
            .reservations
            .iter()
            .any(|r| !reservations.insert(r.id))
            || value.inbox.iter().any(|a| !arrivals.insert(a.id))
        {
            return Err(());
        }
        Ok(value)
    }
}
impl Receipt {
    pub fn parse(bytes: &[u8]) -> Result<Self, ()> {
        let value = crate::json::parse(
            bytes,
            crate::json::Limits {
                input_bytes: 1024,
                output_bytes: 1024,
                max_depth: 3,
                max_nodes: 8,
            },
        )
        .map_err(|_| ())?;
        serde_json::from_value(value).map_err(|_| ())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_request_rejects_duplicates_unknown_fields_null_and_noncanonical_id() {
        let valid=r#"{"id":"11111111-1111-4111-8111-111111111111","due_at_ms":10,"title":"題","body":"本文"}"#.as_bytes();
        assert!(CreateReservation::parse(valid).is_ok());
        for invalid in [br#"{"id":"11111111-1111-4111-8111-111111111111","due_at_ms":10,"title":"a","title":"b","body":"x"}"#.as_slice(), br#"{"id":"11111111-1111-4111-8111-111111111111","due_at_ms":10,"title":"a","body":null}"#.as_slice(), br#"{"id":"11111111-1111-4111-8111-111111111111","due_at_ms":10,"title":"a","body":"b","extra":0}"#.as_slice(), br#"{"id":"00000000-0000-0000-0000-000000000000","due_at_ms":10,"title":"a","body":"b"}"#.as_slice()] { assert!(CreateReservation::parse(invalid).is_err()); }
    }
}
