//! Machine-owned graph agent lane. It grants no graph-management or PTY access.
use crate::json::{self, Error, Limits};
use crate::pane_invocation::approval_reply::{Decision, Outcome};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const FRAME_BYTES: usize = 64 * 1024;
pub const BODY_BYTES: usize = 16 * 1024;
pub const MAX_PANES: usize = 64;
pub const MAX_TAIL_LINES: u16 = 500;
pub const MAX_AGE_MS: u64 = 5000;
pub const MAX_APPROVAL_REMAINING_MS: u64 = 60_000;
pub const MAX_DECISION_REMAINING_MS: u64 = 2_000;
const MAX_SAFE: u64 = (1 << 53) - 1;

fn parse<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, Error> {
    let value = json::parse(
        bytes,
        Limits {
            input_bytes: FRAME_BYTES,
            output_bytes: FRAME_BYTES,
            max_depth: 10,
            max_nodes: 2048,
        },
    )?;
    serde_json::from_value(value).map_err(|_| Error::InvalidJson)
}
fn id(id: Uuid) -> bool {
    !id.is_nil()
}
fn serial(n: u64) -> bool {
    n > 0 && n <= MAX_SAFE
}

/// Pins a request to the current real B run and agent, never a persistent node identity.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub agent_id: Uuid,
}
impl Run {
    fn valid(self) -> bool {
        [
            self.workspace_id,
            self.tab_id,
            self.pane_id,
            self.run_id,
            self.agent_id,
        ]
        .into_iter()
        .all(id)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    Idle,
    Working,
    Blocked,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Display {
    pub since_ms: u64,
    pub completion_seq: u64,
    pub seen_seq: u64,
}
impl Display {
    fn valid(&self) -> bool {
        self.since_ms <= MAX_SAFE
            && self.completion_seq <= MAX_SAFE
            && self.seen_seq <= self.completion_seq
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub run: Run,
    pub evidence: Evidence,
    pub kind: crate::agent_kind::AgentKind,
    pub completed: u64,
    pub approval_round: Option<u64>,
    /// Rounded up at B immediately before publication. A adds its complete
    /// request round trip before accepting the sample as fresh.
    pub age_ms: u64,
    pub display: Option<Display>,
}
impl Sample {
    fn valid(&self) -> bool {
        self.run.valid()
            && self.completed <= MAX_SAFE
            && self.approval_round.is_none_or(serial)
            && (self.approval_round.is_none() || matches!(self.evidence, Evidence::Blocked))
            && self.age_ms < MAX_AGE_MS
            && self.display.as_ref().is_none_or(Display::valid)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Cause {
    Completed(u64),
    Blocked(u64),
}
impl Cause {
    fn valid(self) -> bool {
        match self {
            Self::Completed(n) | Self::Blocked(n) => serial(n),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Catalog {
        request_id: u64,
    },
    WatchCatalog {
        request_id: u64,
    },
    CatalogAck {
        request_id: u64,
        sequence: u64,
    },
    Observe {
        request_id: u64,
        panes: Vec<Uuid>,
    },
    Sample {
        request_id: u64,
        pane_id: Uuid,
    },
    Tail {
        request_id: u64,
        run: Run,
        cause: Cause,
        lines: u16,
    },
    Deliver {
        request_id: u64,
        run: Run,
        text: String,
    },
    ApprovalPrepare {
        request_id: u64,
        offer_id: Uuid,
        run: Run,
        round: u64,
        lines: u16,
    },
    ApprovalDeliver {
        request_id: u64,
        offer_id: Uuid,
        run: Run,
        text: String,
    },
    ApprovalArm {
        request_id: u64,
        offer_id: Uuid,
        remaining_ms: u64,
    },
    ApprovalCommit {
        request_id: u64,
        offer_id: Uuid,
        remaining_ms: u64,
    },
    ApprovalDecide {
        request_id: u64,
        offer_id: Uuid,
        decision: Decision,
        remaining_ms: u64,
    },
    ApprovalResult {
        request_id: u64,
        offer_id: Uuid,
        decision: Decision,
        outcome: Outcome,
    },
}
impl Request {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let value: Self = parse(bytes)?;
        let valid = match &value {
            Self::Catalog { request_id } | Self::WatchCatalog { request_id } => serial(*request_id),
            Self::CatalogAck {
                request_id,
                sequence,
            } => serial(*request_id) && serial(*sequence),
            Self::Observe { request_id, panes } => {
                serial(*request_id)
                    && panes.len() <= MAX_PANES
                    && panes.iter().copied().all(id)
                    && {
                        let mut ids = panes.clone();
                        ids.sort_unstable();
                        ids.dedup();
                        ids.len() == panes.len()
                    }
            }
            Self::Sample {
                request_id,
                pane_id,
            } => serial(*request_id) && id(*pane_id),
            Self::Tail {
                request_id,
                run,
                cause,
                lines,
            } => {
                serial(*request_id)
                    && run.valid()
                    && cause.valid()
                    && (1..=MAX_TAIL_LINES).contains(lines)
            }
            Self::Deliver {
                request_id,
                run,
                text,
            } => serial(*request_id) && run.valid() && !text.is_empty() && text.len() <= BODY_BYTES,
            Self::ApprovalPrepare {
                request_id,
                offer_id,
                run,
                round,
                lines,
            } => {
                serial(*request_id)
                    && id(*offer_id)
                    && run.valid()
                    && serial(*round)
                    && (1..=MAX_TAIL_LINES).contains(lines)
            }
            Self::ApprovalDeliver {
                request_id,
                offer_id,
                run,
                text,
            } => {
                serial(*request_id)
                    && id(*offer_id)
                    && run.valid()
                    && !text.is_empty()
                    && text.len() <= BODY_BYTES
            }
            Self::ApprovalArm {
                request_id,
                offer_id,
                remaining_ms,
            }
            | Self::ApprovalCommit {
                request_id,
                offer_id,
                remaining_ms,
            } => {
                serial(*request_id)
                    && id(*offer_id)
                    && (1..=MAX_APPROVAL_REMAINING_MS).contains(remaining_ms)
            }
            Self::ApprovalDecide {
                request_id,
                offer_id,
                remaining_ms,
                ..
            } => {
                serial(*request_id)
                    && id(*offer_id)
                    && (1..=MAX_DECISION_REMAINING_MS).contains(remaining_ms)
            }
            Self::ApprovalResult {
                request_id,
                offer_id,
                ..
            } => serial(*request_id) && id(*offer_id),
        };
        if valid {
            Ok(value)
        } else {
            Err(Error::InvalidJson)
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pane {
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub pane_id: Uuid,
    pub workspace_label: String,
    pub tab_label: String,
    pub label: String,
}
impl Pane {
    fn valid(&self) -> bool {
        [self.workspace_id, self.tab_id, self.pane_id]
            .into_iter()
            .all(id)
            && self.label.len() <= 512
            && self.workspace_label.len() <= 512
            && self.tab_label.len() <= 512
    }
}
fn unique_panes(panes: &[Pane]) -> bool {
    let mut seen = std::collections::HashSet::new();
    let mut tabs = std::collections::HashMap::new();
    panes.iter().all(|pane| {
        pane.valid()
            && seen.insert(pane.pane_id)
            && tabs
                .insert(pane.tab_id, pane.workspace_id)
                .is_none_or(|workspace| workspace == pane.workspace_id)
    })
}
fn unique_ids(panes: &[Uuid]) -> bool {
    let mut seen = std::collections::HashSet::new();
    panes.iter().all(|pane| id(*pane) && seen.insert(*pane))
}

/// All failures except Partial/Unknown are emitted only before PTY admission.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    Unavailable,
    Missing,
    Changed,
    Busy,
    Rejected,
    Partial,
    Unknown,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Response {
    Catalog {
        request_id: u64,
        sequence: u64,
        panes: Vec<Pane>,
        truncated: bool,
    },
    Baseline {
        request_id: u64,
        sequence: u64,
        panes: Vec<Uuid>,
    },
    /// An event is only a wake-up: A performs a nonce-bound Sample request.
    Changed {
        sequence: u64,
        pane_id: Uuid,
        run_id: Option<Uuid>,
        agent_id: Option<Uuid>,
    },
    Sample {
        request_id: u64,
        sequence: u64,
        sample: Option<Sample>,
    },
    Tail {
        request_id: u64,
        run: Run,
        cause: Cause,
        text: String,
    },
    /// B emits this only after its actual PendingInput reports the exact expected byte count.
    Written {
        request_id: u64,
    },
    ApprovalPrepared {
        request_id: u64,
        offer_id: Uuid,
        run: Run,
        round: u64,
        text: String,
        can_reply: bool,
    },
    ApprovalDelivered {
        request_id: u64,
        offer_id: Uuid,
        run: Run,
    },
    ApprovalArmed {
        request_id: u64,
        offer_id: Uuid,
    },
    ApprovalCommitted {
        request_id: u64,
        offer_id: Uuid,
    },
    ApprovalDecision {
        request_id: u64,
        offer_id: Uuid,
        decision: Decision,
        remaining_ms: u64,
    },
    ApprovalResult {
        request_id: u64,
        offer_id: Uuid,
        decision: Decision,
        outcome: Outcome,
    },
    Error {
        request_id: u64,
        failure: Failure,
    },
}
impl Response {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let value: Self = parse(bytes)?;
        let valid = match &value {
            Self::Catalog {
                request_id,
                sequence,
                panes,
                ..
            } => {
                serial(*request_id)
                    && serial(*sequence)
                    && panes.len() <= MAX_PANES
                    && unique_panes(panes)
            }
            Self::Baseline {
                request_id,
                sequence,
                panes,
            } => {
                serial(*request_id)
                    && serial(*sequence)
                    && panes.len() <= MAX_PANES
                    && unique_ids(panes)
            }
            Self::Changed {
                sequence,
                pane_id,
                run_id,
                agent_id,
            } => {
                serial(*sequence)
                    && id(*pane_id)
                    && match (run_id, agent_id) {
                        (Some(run), Some(agent)) => id(*run) && id(*agent),
                        (None, None) => true,
                        _ => false,
                    }
            }
            Self::Sample {
                request_id,
                sequence,
                sample,
            } => {
                serial(*request_id)
                    && serial(*sequence)
                    && sample.as_ref().is_none_or(Sample::valid)
            }
            Self::Tail {
                request_id,
                run,
                cause,
                text,
            } => serial(*request_id) && run.valid() && cause.valid() && text.len() <= BODY_BYTES,
            Self::ApprovalPrepared {
                request_id,
                offer_id,
                run,
                round,
                text,
                ..
            } => {
                serial(*request_id)
                    && id(*offer_id)
                    && run.valid()
                    && serial(*round)
                    && text.len() <= BODY_BYTES
            }
            Self::ApprovalDelivered {
                request_id,
                offer_id,
                run,
            } => serial(*request_id) && id(*offer_id) && run.valid(),
            Self::ApprovalArmed {
                request_id,
                offer_id,
            }
            | Self::ApprovalCommitted {
                request_id,
                offer_id,
            } => serial(*request_id) && id(*offer_id),
            Self::ApprovalDecision {
                request_id,
                offer_id,
                remaining_ms,
                ..
            } => {
                serial(*request_id)
                    && id(*offer_id)
                    && (1..=MAX_DECISION_REMAINING_MS).contains(remaining_ms)
            }
            Self::ApprovalResult {
                request_id,
                offer_id,
                ..
            } => serial(*request_id) && id(*offer_id),
            Self::Written { request_id } => serial(*request_id),
            Self::Error { request_id, .. } => serial(*request_id),
        };
        if valid {
            Ok(value)
        } else {
            Err(Error::InvalidJson)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_closed_messages_reject_nil_and_unexpected_fields() {
        assert!(Request::parse(br#"{"type":"sample","request_id":1,"pane_id":"00000000-0000-0000-0000-000000000000"}"#).is_err());
        assert!(Request::parse(br#"{"type":"catalog","request_id":1,"extra":true}"#).is_err());
        assert!(Request::parse(br#"{"type":"catalog","request_id":1}"#).is_ok());
        assert!(Request::parse(&vec![b' '; FRAME_BYTES + 1]).is_err());
        assert!(Response::parse(br#"{"type":"changed","sequence":0,"pane_id":"00000000-0000-0000-0000-000000000001"}"#).is_err());
        assert!(Response::parse(br#"{"type":"baseline","request_id":1,"sequence":1,"panes":["00000000-0000-0000-0000-000000000001","00000000-0000-0000-0000-000000000001"]}"#).is_err());
        let pane = serde_json::json!({"workspace_id":Uuid::from_u128(1),"tab_id":Uuid::from_u128(2),"pane_id":Uuid::from_u128(3),"workspace_label":"w","tab_label":"t","label":"p"});
        let duplicate = serde_json::json!({"type":"catalog","request_id":1,"sequence":1,"panes":[pane.clone(),pane.clone()],"truncated":false});
        assert!(Response::parse(&serde_json::to_vec(&duplicate).unwrap()).is_err());
        let mut conflict = pane.clone();
        conflict["pane_id"] = serde_json::json!(Uuid::from_u128(4));
        conflict["workspace_id"] = serde_json::json!(Uuid::from_u128(5));
        let conflicting_tab = serde_json::json!({"type":"catalog","request_id":1,"sequence":1,"panes":[pane,conflict],"truncated":false});
        assert!(Response::parse(&serde_json::to_vec(&conflicting_tab).unwrap()).is_err());
        let invalid_round = serde_json::json!({"type":"sample","request_id":1,"sequence":1,"sample":{"run":{"workspace_id":Uuid::from_u128(1),"tab_id":Uuid::from_u128(2),"pane_id":Uuid::from_u128(3),"run_id":Uuid::from_u128(4),"agent_id":Uuid::from_u128(5)},"evidence":"idle","kind":"codex","completed":0,"approval_round":1,"age_ms":1,"display":null}});
        assert!(Response::parse(&serde_json::to_vec(&invalid_round).unwrap()).is_err());
    }
    #[test]
    fn approval_phase_frames_roundtrip_and_reject_invalid_fields() {
        use serde_json::{Value, json};
        let run = json!({"workspace_id":Uuid::from_u128(1),"tab_id":Uuid::from_u128(2),"pane_id":Uuid::from_u128(3),"run_id":Uuid::from_u128(4),"agent_id":Uuid::from_u128(5)});
        let offer = Uuid::from_u128(6);
        let requests = vec![
            json!({"type":"approval_prepare","request_id":1,"offer_id":offer,"run":run,"round":1,"lines":500}),
            json!({"type":"approval_deliver","request_id":1,"offer_id":offer,"run":run,"text":"notice"}),
            json!({"type":"approval_arm","request_id":1,"offer_id":offer,"remaining_ms":60000}),
            json!({"type":"approval_commit","request_id":1,"offer_id":offer,"remaining_ms":1}),
            json!({"type":"approval_decide","request_id":1,"offer_id":offer,"decision":"approve","remaining_ms":2000}),
            json!({"type":"approval_result","request_id":1,"offer_id":offer,"decision":"cancel","outcome":"unknown"}),
        ];
        let responses = vec![
            json!({"type":"approval_prepared","request_id":1,"offer_id":offer,"run":run,"round":1,"text":"","can_reply":false}),
            json!({"type":"approval_delivered","request_id":1,"offer_id":offer,"run":run}),
            json!({"type":"approval_armed","request_id":1,"offer_id":offer}),
            json!({"type":"approval_committed","request_id":1,"offer_id":offer}),
            json!({"type":"approval_decision","request_id":1,"offer_id":offer,"decision":"cancel","remaining_ms":1}),
            json!({"type":"approval_result","request_id":1,"offer_id":offer,"decision":"approve","outcome":"written"}),
        ];
        for value in &requests {
            let encoded = serde_json::to_vec(value).unwrap();
            let parsed = Request::parse(&encoded).unwrap();
            assert_eq!(serde_json::to_value(parsed).unwrap(), *value);
            let mut extra = value.clone();
            extra["extra"] = json!(true);
            assert!(Request::parse(&serde_json::to_vec(&extra).unwrap()).is_err());
            let mut nil = value.clone();
            nil["offer_id"] = json!(Uuid::nil());
            assert!(Request::parse(&serde_json::to_vec(&nil).unwrap()).is_err());
            let mut no_request = value.clone();
            no_request["request_id"] = json!(0);
            assert!(Request::parse(&serde_json::to_vec(&no_request).unwrap()).is_err());
        }
        for value in &responses {
            let parsed = Response::parse(&serde_json::to_vec(value).unwrap()).unwrap();
            assert_eq!(serde_json::to_value(parsed).unwrap(), *value);
            let mut nil = value.clone();
            nil["offer_id"] = json!(Uuid::nil());
            assert!(Response::parse(&serde_json::to_vec(&nil).unwrap()).is_err());
            let mut extra = value.clone();
            extra["key"] = json!(13);
            assert!(Response::parse(&serde_json::to_vec(&extra).unwrap()).is_err());
        }
        let reject_request =
            |v: &Value| assert!(Request::parse(&serde_json::to_vec(v).unwrap()).is_err());
        let reject_response =
            |v: &Value| assert!(Response::parse(&serde_json::to_vec(v).unwrap()).is_err());
        for (field, value) in [
            ("round", json!(0)),
            ("lines", json!(0)),
            ("lines", json!(501)),
            ("run", json!({"pane_id":Uuid::from_u128(1)})),
        ] {
            let mut invalid = requests[0].clone();
            invalid[field] = value;
            reject_request(&invalid);
        }
        for ms in [0, 60001] {
            let mut invalid = requests[2].clone();
            invalid["remaining_ms"] = json!(ms);
            reject_request(&invalid);
        }
        for ms in [0, 2001] {
            let mut invalid = requests[4].clone();
            invalid["remaining_ms"] = json!(ms);
            reject_request(&invalid);
            let mut invalid = responses[4].clone();
            invalid["remaining_ms"] = json!(ms);
            reject_response(&invalid);
        }
        for (field, value) in [("decision", json!("enter")), ("outcome", json!("partial"))] {
            let mut invalid = requests[5].clone();
            invalid[field] = value;
            reject_request(&invalid);
        }
        let mut text = requests[1].clone();
        text["text"] = json!("x".repeat(BODY_BYTES));
        assert!(Request::parse(&serde_json::to_vec(&text).unwrap()).is_ok());
        text["text"] = json!("x".repeat(BODY_BYTES + 1));
        reject_request(&text);
        let mut prepared = responses[0].clone();
        prepared["text"] = json!("x".repeat(BODY_BYTES + 1));
        reject_response(&prepared);
        assert!(Request::parse(&vec![b' '; FRAME_BYTES + 1]).is_err());
    }
}
