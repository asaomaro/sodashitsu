//! Closed, bounded requests for adding a pane from the local graph.
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use uuid::Uuid;

pub const MAX_BYTES: usize = 8 * 1024;

fn id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Uuid, D::Error> {
    let value = String::deserialize(d)?;
    crate::pane_invocation::parse_id(&value)
        .ok_or_else(|| serde::de::Error::custom("invalid canonical id"))
}

fn optional_id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Uuid>, D::Error> {
    let value = Option::<String>::deserialize(d)?;
    value
        .map(|s| {
            crate::pane_invocation::parse_id(&s)
                .ok_or_else(|| serde::de::Error::custom("invalid canonical id"))
        })
        .transpose()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OptionsRequest {
    #[serde(deserialize_with = "id")]
    pub workspace_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub tab_id: Uuid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Shell,
    Agent(crate::agent_kind::AgentKind),
}
impl Kind {
    pub fn agent(self) -> Option<crate::agent_kind::AgentKind> {
        match self {
            Self::Shell => None,
            Self::Agent(kind) => Some(kind),
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shell => "shell",
            Self::Agent(kind) => kind.as_str(),
        }
    }
}
impl From<crate::agent_kind::AgentKind> for Kind {
    fn from(kind: crate::agent_kind::AgentKind) -> Self {
        Self::Agent(kind)
    }
}
impl Serialize for Kind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}
impl<'de> Deserialize<'de> for Kind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        if name == "shell" {
            Ok(Self::Shell)
        } else {
            crate::agent_kind::AgentKind::parse(&name)
                .map(Self::Agent)
                .ok_or_else(|| serde::de::Error::custom("unknown pane kind"))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddRequest {
    #[serde(deserialize_with = "id")]
    pub boot_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub operation_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub workspace_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub tab_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub anchor_pane_id: Uuid,
    pub target_stamp: String,
    pub name: String,
    pub kind: Kind,
    #[serde(deserialize_with = "optional_id")]
    pub supervisor: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiptRequest {
    #[serde(deserialize_with = "id")]
    pub boot_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub operation_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContinueRequest {
    #[serde(deserialize_with = "id")]
    pub boot_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub operation_id: Uuid,
    pub expected_attempt: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    #[serde(deserialize_with = "id")]
    pub boot_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub operation_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub anchor_pane_id: Uuid,
    pub target_stamp: String,
    pub engines: Vec<crate::agent_kind::AgentKind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Creating,
    Starting,
    Supervising,
    Ready,
    StartFailed,
    SupervisionFailed,
    Rejected,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Deadline,
    Unauthorized,
    Changed,
    Capacity,
    StartFailed,
    SaveFailed,
    OutcomeUnknown,
    Internal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Location {
    #[serde(deserialize_with = "id")]
    pub workspace_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub tab_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub pane_id: Uuid,
    #[serde(deserialize_with = "optional_id")]
    pub run_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    #[serde(deserialize_with = "id")]
    pub boot_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub operation_id: Uuid,
    pub attempt: u16,
    pub phase: Phase,
    #[serde(deserialize_with = "nullable")]
    pub location: Option<Location>,
    #[serde(deserialize_with = "nullable")]
    pub reason: Option<Reason>,
}

fn nullable<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::deserialize(d)
}

pub trait Valid {
    fn valid(&self) -> bool;
}
impl Valid for OptionsRequest {
    fn valid(&self) -> bool {
        true
    }
}
impl Valid for Options {
    fn valid(&self) -> bool {
        self.target_stamp.len() == 64
            && self
                .target_stamp
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            && self.engines.len() <= crate::agent_kind::AgentKind::ALL.len()
            && self
                .engines
                .iter()
                .enumerate()
                .all(|(i, kind)| !self.engines[..i].contains(kind))
    }
}
impl Valid for Receipt {
    fn valid(&self) -> bool {
        if self.attempt == 0 {
            return false;
        }
        let has_run = self.location.as_ref().is_some_and(|v| v.run_id.is_some());
        match self.phase {
            Phase::Creating => self.location.is_none() && self.reason.is_none(),
            Phase::Starting => {
                self.location.as_ref().is_some_and(|v| v.run_id.is_none()) && self.reason.is_none()
            }
            Phase::Supervising => has_run && self.reason.is_none(),
            Phase::Ready => has_run && self.reason.is_none(),
            Phase::StartFailed => {
                self.location.as_ref().is_some_and(|v| v.run_id.is_none()) && self.reason.is_some()
            }
            Phase::SupervisionFailed => has_run && self.reason.is_some(),
            Phase::Rejected => self.location.is_none() && self.reason.is_some(),
            Phase::Unknown => self.reason == Some(Reason::OutcomeUnknown),
        }
    }
}
impl Valid for ReceiptRequest {
    fn valid(&self) -> bool {
        true
    }
}
impl Valid for ContinueRequest {
    fn valid(&self) -> bool {
        self.expected_attempt != 0
    }
}
impl Valid for AddRequest {
    fn valid(&self) -> bool {
        !self.name.is_empty()
            && self.name.len() <= 1024
            && !self.name.chars().any(char::is_control)
            && self.target_stamp.len() == 64
            && self
                .target_stamp
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }
}

/// Validate before use; no caller should deserialize a request without this bound.
pub fn decode<T: DeserializeOwned + Valid>(bytes: &[u8]) -> Option<T> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let value: T = serde_json::from_slice(bytes).ok()?;
    value.valid().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn add_enforces_shape_ids_and_text_bounds() {
        let id = Uuid::from_u128(1);
        let mut value = json!({"boot_id":id,"operation_id":id,"workspace_id":id,"tab_id":id,"anchor_pane_id":id,"target_stamp":"a".repeat(64),"name":"pane","kind":"shell","supervisor":null});
        let valid =
            |v: &serde_json::Value| decode::<AddRequest>(&serde_json::to_vec(v).unwrap()).is_some();
        assert!(valid(&value));
        value["extra"] = json!(1);
        assert!(!valid(&value));
        value.as_object_mut().unwrap().remove("extra");
        value["supervisor"] = json!(Uuid::nil());
        assert!(!valid(&value));
        value["supervisor"] = json!(null);
        value["target_stamp"] = json!("A".repeat(64));
        assert!(!valid(&value));
        value["target_stamp"] = json!("a".repeat(64));
        value["name"] = json!("\n");
        assert!(!valid(&value));
        value["name"] = json!("é".repeat(512));
        assert!(valid(&value));
        value["name"] = json!("é".repeat(513));
        assert!(!valid(&value));
        value["name"] = json!("a".repeat(MAX_BYTES));
        assert!(!valid(&value));
    }
    #[test]
    fn response_shapes_reject_impossible_stage_combinations() {
        let id = Uuid::from_u128(1);
        let loc = json!({"workspace_id":id,"tab_id":id,"pane_id":id,"run_id":null});
        let mut receipt = json!({"boot_id":id,"operation_id":id,"attempt":1,"phase":"starting","location":loc,"reason":null});
        let valid =
            |v: &serde_json::Value| decode::<Receipt>(&serde_json::to_vec(v).unwrap()).is_some();
        assert!(valid(&receipt));
        receipt["phase"] = json!("ready");
        assert!(!valid(&receipt));
        receipt["location"]["run_id"] = json!(id);
        assert!(valid(&receipt));
        receipt["reason"] = json!("deadline");
        assert!(!valid(&receipt));
        receipt["phase"] = json!("unknown");
        assert!(!valid(&receipt));
        receipt["reason"] = json!("outcome_unknown");
        assert!(valid(&receipt));
        receipt.as_object_mut().unwrap().remove("location");
        assert!(!valid(&receipt));
        let options = json!({"boot_id":id,"operation_id":id,"anchor_pane_id":id,"target_stamp":"a".repeat(64),"engines":["claude","claude"]});
        assert!(decode::<Options>(&serde_json::to_vec(&options).unwrap()).is_none());
    }
    #[test]
    fn pane_kinds_and_options_are_closed() {
        use crate::agent_kind::AgentKind;
        for kind in AgentKind::ALL {
            let pane_kind = Kind::from(kind);
            let encoded = serde_json::to_string(&pane_kind).unwrap();
            assert_eq!(serde_json::from_str::<Kind>(&encoded).unwrap(), pane_kind);
            assert_eq!(pane_kind.agent(), Some(kind));
        }
        assert_eq!(
            serde_json::from_str::<Kind>("\"shell\"").unwrap(),
            Kind::Shell
        );
        assert!(serde_json::from_str::<Kind>("\"unknown\"").is_err());
        assert!(serde_json::from_str::<Kind>("{} ").is_err());
        let id = Uuid::from_u128(1);
        let mut options = json!({"boot_id":id,"operation_id":id,"anchor_pane_id":id,"target_stamp":"a".repeat(64),"engines":AgentKind::ALL});
        assert!(decode::<Options>(&serde_json::to_vec(&options).unwrap()).is_some());
        options["engines"] = json!(["shell"]);
        assert!(decode::<Options>(&serde_json::to_vec(&options).unwrap()).is_none());
        options["engines"] = json!(["pi", "pi"]);
        assert!(decode::<Options>(&serde_json::to_vec(&options).unwrap()).is_none());
    }
    #[test]
    fn continue_requires_positive_attempt() {
        let id = Uuid::from_u128(1);
        let mut value = json!({"boot_id":id,"operation_id":id,"expected_attempt":0});
        assert!(decode::<ContinueRequest>(&serde_json::to_vec(&value).unwrap()).is_none());
        value["expected_attempt"] = json!(65535);
        assert!(decode::<ContinueRequest>(&serde_json::to_vec(&value).unwrap()).is_some());
        value["expected_attempt"] = json!(65536);
        assert!(decode::<ContinueRequest>(&serde_json::to_vec(&value).unwrap()).is_none());
    }
}
