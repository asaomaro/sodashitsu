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
    #[serde(deserialize_with = "nullable")]
    pub agent_name: Option<crate::agent_names::AgentName>,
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
    NameConflict,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameReason {
    NameConflict,
    Capacity,
    Deadline,
    Unauthorized,
    StartFailed,
    StartUnconfirmed,
    RunChanged,
    WrongEngine,
    Unobserved,
    Internal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum NameResult {
    Pending {
        #[serde(deserialize_with = "nullable")]
        name: Option<crate::agent_names::AgentName>,
    },
    Bound {
        name: crate::agent_names::AgentName,
        #[serde(deserialize_with = "id")]
        agent_id: Uuid,
    },
    Failed {
        #[serde(deserialize_with = "nullable")]
        name: Option<crate::agent_names::AgentName>,
        reason: NameReason,
    },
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
    #[serde(deserialize_with = "nullable")]
    pub name_result: Option<NameResult>,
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
        if let Some(result) = &self.name_result {
            if matches!(result, NameResult::Bound { .. }) && !has_run {
                return false;
            }
            if matches!(self.phase, Phase::Creating | Phase::Starting)
                && !matches!(result, NameResult::Pending { .. })
            {
                return false;
            }
            if (matches!(self.phase, Phase::Rejected | Phase::StartFailed)
                || (self.phase == Phase::Unknown && !has_run))
                && !matches!(result, NameResult::Failed { .. })
            {
                return false;
            }
        }
        let name_conflict = matches!(
            self.name_result,
            Some(NameResult::Failed {
                reason: NameReason::NameConflict,
                ..
            })
        );
        if (self.reason == Some(Reason::NameConflict)) != name_conflict
            || (name_conflict && !matches!(self.phase, Phase::Rejected | Phase::StartFailed))
        {
            return false;
        }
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
impl Receipt {
    /// Completion requires both the operation and the independent naming result.
    pub fn settled(&self) -> bool {
        matches!(
            self.phase,
            Phase::Ready
                | Phase::StartFailed
                | Phase::SupervisionFailed
                | Phase::Rejected
                | Phase::Unknown
        ) && !matches!(self.name_result, Some(NameResult::Pending { .. }))
    }

    /// Check the frozen request context in addition to the receipt's own shape.
    pub fn matches_request(&self, request: &AddRequest) -> bool {
        if !self.valid()
            || !request.valid()
            || self.boot_id != request.boot_id
            || self.operation_id != request.operation_id
            || self.location.as_ref().is_some_and(|v| {
                v.workspace_id != request.workspace_id || v.tab_id != request.tab_id
            })
        {
            return false;
        }
        let (kind, result) = match (request.kind, &self.name_result) {
            (Kind::Shell, None) => return true,
            (Kind::Agent(kind), Some(result)) => (kind, result),
            _ => return false,
        };
        let name = match result {
            NameResult::Pending { name } | NameResult::Failed { name, .. } => *name,
            NameResult::Bound { name, .. } => Some(*name),
        };
        name.is_none_or(|name| match request.agent_name {
            Some(expected) => expected == name,
            None => name
                .as_str()
                .strip_prefix(kind.as_str())
                .and_then(|suffix| suffix.strip_prefix('-'))
                .is_some_and(|n| {
                    !n.starts_with('0') && !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())
                }),
        })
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
        (self.kind != Kind::Shell || self.agent_name.is_none())
            && !self.name.is_empty()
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
        let mut value = json!({"boot_id":id,"operation_id":id,"workspace_id":id,"tab_id":id,"anchor_pane_id":id,"target_stamp":"a".repeat(64),"name":"pane","kind":"shell","agent_name":null,"supervisor":null});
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
        let mut receipt = json!({"boot_id":id,"operation_id":id,"attempt":1,"phase":"starting","location":loc,"reason":null,"name_result":null});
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
    fn names_are_required_closed_and_checked_against_the_frozen_request() {
        let id = Uuid::from_u128(1);
        let mut input = json!({"boot_id":id,"operation_id":id,"workspace_id":id,"tab_id":id,"anchor_pane_id":id,"target_stamp":"a".repeat(64),"name":"pane","kind":"claude","agent_name":null,"supervisor":null});
        let parse = |v: &serde_json::Value| decode::<AddRequest>(&serde_json::to_vec(v).unwrap());
        let request = parse(&input).unwrap();
        input.as_object_mut().unwrap().remove("agent_name");
        assert!(parse(&input).is_none());
        input["agent_name"] = json!("INVALID");
        assert!(parse(&input).is_none());
        let mut response = json!({"boot_id":id,"operation_id":id,"attempt":1,"phase":"ready","location":{"workspace_id":id,"tab_id":id,"pane_id":id,"run_id":id},"reason":null,"name_result":{"status":"pending","name":"claude-1"}});
        let parse_receipt =
            |v: &serde_json::Value| decode::<Receipt>(&serde_json::to_vec(v).unwrap());
        let pending = parse_receipt(&response).unwrap();
        assert!(pending.matches_request(&request));
        assert!(!pending.settled());
        response["name_result"] = json!({"status":"bound","name":"claude-1","agent_id":id});
        assert!(parse_receipt(&response).unwrap().settled());
        response["name_result"]["name"] = json!("codex-1");
        assert!(!parse_receipt(&response).unwrap().matches_request(&request));
        response["name_result"]["extra"] = json!(1);
        assert!(parse_receipt(&response).is_none());
        response.as_object_mut().unwrap().remove("name_result");
        assert!(parse_receipt(&response).is_none());
    }
    #[test]
    fn phase_and_name_settle_independently_and_conflicts_are_closed() {
        let id = Uuid::from_u128(1);
        let location = json!({"workspace_id":id,"tab_id":id,"pane_id":id,"run_id":id});
        let mut value = json!({"boot_id":id,"operation_id":id,"attempt":1,"phase":"ready","location":location,"reason":null,"name_result":{"status":"pending","name":null}});
        let parse = |v: &serde_json::Value| decode::<Receipt>(&serde_json::to_vec(v).unwrap());
        assert!(!parse(&value).unwrap().settled());
        value["phase"] = json!("supervision_failed");
        value["reason"] = json!("capacity");
        assert!(!parse(&value).unwrap().settled());
        value["name_result"] = json!({"status":"failed","name":"claude-1","reason":"unobserved"});
        assert!(parse(&value).unwrap().settled());
        value["phase"] = json!("starting");
        value["location"]["run_id"] = json!(null);
        value["reason"] = json!(null);
        assert!(parse(&value).is_none());
        value["name_result"] = json!({"status":"bound","name":"claude-1","agent_id":id});
        assert!(parse(&value).is_none());
        value["phase"] = json!("unknown");
        value["reason"] = json!("outcome_unknown");
        value["name_result"] = json!({"status":"pending","name":null});
        assert!(parse(&value).is_none());
        value["phase"] = json!("start_failed");
        value["reason"] = json!("name_conflict");
        value["name_result"] = json!({"status":"failed","name":"worker","reason":"name_conflict"});
        assert!(parse(&value).unwrap().settled());
        value["name_result"]["reason"] = json!("capacity");
        assert!(parse(&value).is_none());
        value["name_result"] = json!(null);
        assert!(parse(&value).is_none());
        value["name_result"] =
            json!({"status":"failed","name":"worker","reason":"name_conflict","extra":true});
        assert!(parse(&value).is_none());
        value["name_result"] = json!({"status":"failed","reason":"name_conflict"});
        assert!(parse(&value).is_none());
    }

    #[test]
    fn frozen_kind_and_explicit_name_are_not_interchangeable() {
        let id = Uuid::from_u128(1);
        let input = json!({"boot_id":id,"operation_id":id,"workspace_id":id,"tab_id":id,"anchor_pane_id":id,"target_stamp":"a".repeat(64),"name":"pane","kind":"claude","agent_name":"worker","supervisor":null});
        let mut request = decode::<AddRequest>(&serde_json::to_vec(&input).unwrap()).unwrap();
        let mut value = json!({"boot_id":id,"operation_id":id,"attempt":1,"phase":"ready","location":{"workspace_id":id,"tab_id":id,"pane_id":id,"run_id":id},"reason":null,"name_result":{"status":"bound","name":"worker","agent_id":id}});
        let parse =
            |v: &serde_json::Value| decode::<Receipt>(&serde_json::to_vec(v).unwrap()).unwrap();
        assert!(parse(&value).matches_request(&request));
        value["name_result"]["name"] = json!("claude-1");
        assert!(!parse(&value).matches_request(&request));
        request.kind = Kind::Shell;
        request.agent_name = None;
        assert!(!parse(&value).matches_request(&request));
        value["name_result"] = json!(null);
        assert!(parse(&value).matches_request(&request));
        value["location"]["workspace_id"] = json!(Uuid::from_u128(2));
        assert!(!parse(&value).matches_request(&request));
    }

    #[test]
    fn decode_honors_exact_eight_kib_limit() {
        let id = Uuid::from_u128(1);
        let value = json!({"boot_id":id,"operation_id":id});
        let mut bytes = serde_json::to_vec(&value).unwrap();
        bytes.resize(MAX_BYTES, b' ');
        assert!(decode::<ReceiptRequest>(&bytes).is_some());
        bytes.push(b' ');
        assert!(decode::<ReceiptRequest>(&bytes).is_none());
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
