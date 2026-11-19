//! The operator-side launch request is a typed, volatile request, not a process.
use crate::{Error, Id, Result, codec};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    agent_report::Engine,
    json::{self as wire, Limits},
    pane_invocation::Capability,
};
use std::fmt;

pub const BODY_BYTES: usize = 4 * 1024;
pub const REPLY_BYTES: usize = 48 * 1024;
pub const MAX_REQUESTS: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub workspace: Id,
    pub pane: Id,
    pub run: Id,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Create {
    pub operation: Id,
    pub target: Target,
    pub engine: Engine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    Launched,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    Claim,
    Reject,
    Finish(Finish),
    Launch,
    Complete(Activation),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Pending,
    Claimed,
    Starting,
    Launched,
    Failed,
    Rejected,
    Unknown,
}

impl State {
    pub fn transition(self, transition: Transition) -> Option<Self> {
        match (self, transition) {
            (Self::Pending, Transition::Claim) => Some(Self::Claimed),
            (Self::Pending, Transition::Reject) => Some(Self::Rejected),
            (Self::Claimed, Transition::Finish(Finish::Launched)) => Some(Self::Launched),
            (Self::Claimed, Transition::Finish(Finish::Failed)) => Some(Self::Failed),
            (Self::Claimed, Transition::Launch) => Some(Self::Starting),
            (Self::Starting, Transition::Complete(result)) => Some(result.state()),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Claimed => "claimed",
            Self::Starting => "starting",
            Self::Launched => "launched",
            Self::Failed => "failed",
            Self::Rejected => "rejected",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub workspace: Id,
    pub tab: Id,
    pub pane: Id,
    pub run: Id,
}

impl Location {
    pub(crate) fn wire(self) -> Value {
        json!({
            "workspace_id": self.workspace, "tab_id": self.tab,
            "pane_id": self.pane, "run_id": self.run,
        })
    }

    fn parse(value: &Value) -> Result<Self> {
        codec::keys(value, &["workspace_id", "tab_id", "pane_id", "run_id"])?;
        Ok(Self {
            workspace: codec::id(&value["workspace_id"])?,
            tab: codec::id(&value["tab_id"])?,
            pane: codec::id(&value["pane_id"])?,
            run: codec::id(&value["run_id"])?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchFailure {
    EngineUnavailable,
    ProjectChanged,
    Cancelled,
    SaveFailed,
    SpawnFailed,
    Capacity,
    Internal,
}

impl LaunchFailure {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::EngineUnavailable => "engine_unavailable",
            Self::ProjectChanged => "project_changed",
            Self::Cancelled => "cancelled",
            Self::SaveFailed => "save_failed",
            Self::SpawnFailed => "spawn_failed",
            Self::Capacity => "capacity",
            Self::Internal => "internal",
        }
    }

    pub(crate) fn parse(value: &Value) -> Result<Self> {
        let name = codec::text(value)?;
        [
            Self::EngineUnavailable,
            Self::ProjectChanged,
            Self::Cancelled,
            Self::SaveFailed,
            Self::SpawnFailed,
            Self::Capacity,
            Self::Internal,
        ]
        .into_iter()
        .find(|reason| reason.name() == name)
        .ok_or(Error::Invalid)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    Launched(Location),
    Failed(LaunchFailure),
    Unknown,
}

impl Activation {
    pub(crate) fn wire(self) -> Value {
        match self {
            Self::Launched(location) => json!({"state":"launched", "location":location.wire()}),
            Self::Failed(reason) => json!({"state":"failed", "failure":reason.name()}),
            Self::Unknown => json!({"state":"unknown"}),
        }
    }

    pub(crate) fn parse(value: &Value) -> Result<Self> {
        match codec::text(&value["state"])? {
            "launched" => {
                codec::keys(value, &["state", "location"])?;
                Ok(Self::Launched(Location::parse(&value["location"])?))
            }
            "failed" => {
                codec::keys(value, &["state", "failure"])?;
                Ok(Self::Failed(LaunchFailure::parse(&value["failure"])?))
            }
            "unknown" => {
                codec::keys(value, &["state"])?;
                Ok(Self::Unknown)
            }
            _ => Err(Error::Invalid),
        }
    }
}

impl Activation {
    fn state(self) -> State {
        match self {
            Self::Launched(_) => State::Launched,
            Self::Failed(_) => State::Failed,
            Self::Unknown => State::Unknown,
        }
    }
}

/// Operator claims use the same bounded hex representation as pane capabilities
/// but are distinct credentials and cannot authorize any pane operation.
pub struct Claim(Capability);

impl Claim {
    pub fn new(bytes: [u8; 32]) -> Self {
        Self(Capability::new(bytes))
    }

    pub fn bytes(&self) -> &[u8; 32] {
        self.0.bytes()
    }

    fn parse(raw: &str) -> Result<Self> {
        Capability::parse(raw).map(Self).ok_or(Error::Invalid)
    }
}

impl fmt::Debug for Claim {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Claim([redacted])")
    }
}

#[derive(Debug)]
pub enum Request {
    Create(Create),
    List {
        workspace: Id,
    },
    Claim {
        request: Id,
    },
    Reject {
        request: Id,
    },
    Finish {
        request: Id,
        claim: Claim,
        result: Finish,
    },
    Launch {
        request: Id,
        claim: Claim,
    },
}

impl Request {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > BODY_BYTES {
            return Err(Error::Limit);
        }
        let body = codec::parse(bytes)?;
        match codec::text(&body["action"])? {
            "create" => {
                codec::keys(
                    &body,
                    &[
                        "action",
                        "operation_id",
                        "workspace_id",
                        "pane_id",
                        "run_id",
                        "kind",
                    ],
                )?;
                Ok(Self::Create(Create {
                    operation: codec::id(&body["operation_id"])?,
                    target: Target {
                        workspace: codec::id(&body["workspace_id"])?,
                        pane: codec::id(&body["pane_id"])?,
                        run: codec::id(&body["run_id"])?,
                    },
                    engine: Engine::parse(codec::text(&body["kind"])?).ok_or(Error::Invalid)?,
                }))
            }
            "list" => {
                codec::keys(&body, &["action", "workspace_id"])?;
                Ok(Self::List {
                    workspace: codec::id(&body["workspace_id"])?,
                })
            }
            "claim" => {
                codec::keys(&body, &["action", "request_id"])?;
                Ok(Self::Claim {
                    request: codec::id(&body["request_id"])?,
                })
            }
            "reject" => {
                codec::keys(&body, &["action", "request_id"])?;
                Ok(Self::Reject {
                    request: codec::id(&body["request_id"])?,
                })
            }
            "finish" => {
                codec::keys(&body, &["action", "request_id", "claim", "result"])?;
                let result = match codec::text(&body["result"])? {
                    "launched" => Finish::Launched,
                    "failed" => Finish::Failed,
                    _ => return Err(Error::Invalid),
                };
                Ok(Self::Finish {
                    request: codec::id(&body["request_id"])?,
                    claim: Claim::parse(codec::text(&body["claim"])?)?,
                    result,
                })
            }
            "launch" => {
                codec::keys(&body, &["action", "request_id", "claim"])?;
                Ok(Self::Launch {
                    request: codec::id(&body["request_id"])?,
                    claim: Claim::parse(codec::text(&body["claim"])?)?,
                })
            }
            _ => Err(Error::Invalid),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    pub request: Id,
    pub target: Target,
    pub engine: Engine,
    pub state: State,
    pub activation: Option<Activation>,
}

impl Summary {
    fn wire(self) -> Result<Value> {
        if self
            .activation
            .is_some_and(|result| result.state() != self.state)
            || self.state == State::Unknown && self.activation.is_none()
        {
            return Err(Error::Invalid);
        }
        let mut reply = json!({
            "request_id":self.request, "workspace_id":self.target.workspace,
            "pane_id":self.target.pane, "run_id":self.target.run,
            "kind":self.engine.as_str(), "state":self.state.name()
        });
        match self.activation {
            Some(Activation::Launched(location)) => {
                if location.workspace != self.target.workspace
                    || location.pane == self.target.pane
                    || location.run == self.target.run
                {
                    return Err(Error::Invalid);
                }
                reply["location"] = location.wire();
            }
            Some(Activation::Failed(failure)) => reply["failure"] = json!(failure.name()),
            Some(Activation::Unknown) | None => {}
        }
        Ok(reply)
    }
}

pub enum Reply {
    Single(Summary),
    Listed(Vec<Summary>),
    Claimed { summary: Summary, claim: Claim },
}

impl Reply {
    pub fn encode(self) -> Result<String> {
        let value = match self {
            Self::Single(summary) => json!({"version":1,"request":summary.wire()?}),
            Self::Listed(values) => {
                if values.len() > MAX_REQUESTS {
                    return Err(Error::Limit);
                }
                let requests = values
                    .into_iter()
                    .map(Summary::wire)
                    .collect::<Result<Vec<_>>>()?;
                json!({"version":1,"requests":requests})
            }
            Self::Claimed { summary, claim } => {
                if summary.state != State::Claimed {
                    return Err(Error::Invalid);
                }
                json!({"version":1,"request":summary.wire()?,"claim":claim.0.encode()})
            }
        };
        wire::encode(
            &value,
            Limits {
                input_bytes: REPLY_BYTES,
                output_bytes: REPLY_BYTES,
                max_depth: 5,
                max_nodes: 12 * MAX_REQUESTS + 8,
            },
        )
        .map_err(|_| Error::Limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "0452ef55-ed70-4f22-9fd7-0c2b457f8f2e";
    fn parse(value: Value) -> Result<Request> {
        Request::parse(&serde_json::to_vec(&value).unwrap())
    }

    #[test]
    fn each_request_allows_only_its_own_strict_fields() {
        let creation = json!({"action":"create","operation_id":UUID,"workspace_id":UUID,
            "pane_id":UUID,"run_id":UUID,"kind":"claude"});
        assert!(matches!(
            parse(creation.clone()).unwrap(),
            Request::Create(Create {
                engine: Engine::Claude,
                ..
            })
        ));
        assert!(matches!(
            parse(json!({"action":"list","workspace_id":UUID})).unwrap(),
            Request::List { .. }
        ));
        assert!(matches!(
            parse(json!({"action":"claim","request_id":UUID})).unwrap(),
            Request::Claim { .. }
        ));
        assert!(matches!(
            parse(json!({"action":"reject","request_id":UUID})).unwrap(),
            Request::Reject { .. }
        ));
        let finish = json!({"action":"finish","request_id":UUID,"claim":"af".repeat(32),"result":"launched"});
        assert!(matches!(
            parse(finish).unwrap(),
            Request::Finish {
                result: Finish::Launched,
                ..
            }
        ));
        let launch = json!({"action":"launch","request_id":UUID,"claim":"af".repeat(32)});
        assert!(matches!(parse(launch).unwrap(), Request::Launch { .. }));

        let mut extra = creation.clone();
        extra["project_dir"] = json!("/elsewhere");
        assert!(parse(extra).is_err());
        let mut unsupported = creation;
        unsupported["kind"] = json!("agy");
        assert!(parse(unsupported).is_err());
        for invalid in [
            json!({"action":"list","workspace_id":null}),
            json!({"action":"claim","request_id":UUID.to_ascii_uppercase()}),
            json!({"action":"reject","request_id":UUID,"claim":"00".repeat(32)}),
            json!({"action":"finish","request_id":UUID,"claim":"AF".repeat(32),"result":"launched"}),
            json!({"action":"finish","request_id":UUID,"claim":"af".repeat(32),"result":"pending"}),
            json!({"action":"finish","request_id":UUID,"result":"launched"}),
            json!({"action":"launch","request_id":UUID}),
            json!({"action":"launch","request_id":UUID,"claim":"af".repeat(32),"program":"/bin/sh"}),
            json!({"action":"launch","request_id":UUID,"claim":"af".repeat(32),"cwd":"/tmp"}),
        ] {
            assert!(parse(invalid).is_err());
        }
        assert!(Request::parse(br#"{"action":"list","action":"list"}"#).is_err());
        assert!(Request::parse(&vec![b' '; BODY_BYTES + 1]).is_err());
    }

    #[test]
    fn a_claim_is_one_way_and_a_result_needs_a_claimed_state() {
        assert_eq!(
            State::Pending.transition(Transition::Claim),
            Some(State::Claimed)
        );
        assert_eq!(
            State::Pending.transition(Transition::Reject),
            Some(State::Rejected)
        );
        assert_eq!(
            State::Pending.transition(Transition::Finish(Finish::Launched)),
            None
        );
        assert_eq!(State::Claimed.transition(Transition::Claim), None);
        assert_eq!(State::Claimed.transition(Transition::Reject), None);
        assert_eq!(
            State::Claimed.transition(Transition::Finish(Finish::Launched)),
            Some(State::Launched)
        );
        assert_eq!(
            State::Claimed.transition(Transition::Finish(Finish::Failed)),
            Some(State::Failed)
        );
        assert_eq!(
            State::Claimed.transition(Transition::Launch),
            Some(State::Starting)
        );
        assert_eq!(State::Starting.transition(Transition::Launch), None);
        assert_eq!(
            State::Starting.transition(Transition::Finish(Finish::Launched)),
            None
        );
        assert_eq!(
            State::Starting.transition(Transition::Complete(Activation::Unknown)),
            Some(State::Unknown)
        );
        for state in [
            State::Launched,
            State::Failed,
            State::Rejected,
            State::Unknown,
        ] {
            assert_eq!(state.transition(Transition::Claim), None);
            assert_eq!(state.transition(Transition::Reject), None);
            assert_eq!(state.transition(Transition::Finish(Finish::Failed)), None);
            assert_eq!(state.transition(Transition::Launch), None);
        }
    }

    #[test]
    fn only_claim_response_serializes_the_secret_and_listing_is_bounded() {
        let id = Id::parse(UUID).unwrap();
        let summary = Summary {
            request: id,
            target: Target {
                workspace: id,
                pane: id,
                run: id,
            },
            engine: Engine::Codex,
            state: State::Claimed,
            activation: None,
        };
        let secret = "56".repeat(32);
        let claim = Claim::new([0x56; 32]);
        assert!(!format!("{claim:?}").contains(&secret));
        let claimed: Value =
            serde_json::from_str(&Reply::Claimed { summary, claim }.encode().unwrap()).unwrap();
        assert_eq!(claimed["claim"], secret);
        assert_eq!(claimed["request"]["kind"], "codex");
        assert_eq!(claimed["request"]["state"], "claimed");
        assert!(!Reply::Single(summary).encode().unwrap().contains(&secret));
        let listed = Reply::Listed(vec![summary; MAX_REQUESTS]).encode().unwrap();
        assert!(!listed.contains(&secret));
        assert_eq!(
            serde_json::from_str::<Value>(&listed).unwrap()["requests"]
                .as_array()
                .unwrap()
                .len(),
            MAX_REQUESTS
        );
        assert!(
            Reply::Listed(vec![summary; MAX_REQUESTS + 1])
                .encode()
                .is_err()
        );
        assert!(
            Reply::Claimed {
                summary: Summary {
                    state: State::Pending,
                    ..summary
                },
                claim: Claim::new([0x56; 32])
            }
            .encode()
            .is_err()
        );
    }

    #[test]
    fn actual_start_results_use_only_current_location_or_fixed_failure() {
        let origin = Id::parse(UUID).unwrap();
        let new_id =
            |suffix| Id::parse(&format!("0452ef55-ed70-4f22-9fd7-0c2b457f8f{suffix:02x}")).unwrap();
        let mut summary = Summary {
            request: origin,
            target: Target {
                workspace: origin,
                pane: origin,
                run: origin,
            },
            engine: Engine::Claude,
            state: State::Launched,
            activation: Some(Activation::Launched(Location {
                workspace: origin,
                tab: new_id(1),
                pane: new_id(2),
                run: new_id(3),
            })),
        };
        let shown: Value = serde_json::from_str(&Reply::Single(summary).encode().unwrap()).unwrap();
        assert_eq!(
            shown["request"]["location"]["pane_id"],
            new_id(2).to_string()
        );
        assert_eq!(
            shown["request"]["location"]["run_id"],
            new_id(3).to_string()
        );
        assert!(shown.get("claim").is_none());
        assert!(
            Reply::Listed(vec![summary; MAX_REQUESTS])
                .encode()
                .unwrap()
                .len()
                < REPLY_BYTES
        );
        summary.state = State::Starting;
        assert!(Reply::Single(summary).encode().is_err());
        summary.state = State::Failed;
        summary.activation = Some(Activation::Failed(LaunchFailure::SpawnFailed));
        let failed: Value =
            serde_json::from_str(&Reply::Single(summary).encode().unwrap()).unwrap();
        assert_eq!(failed["request"]["failure"], "spawn_failed");
        assert!(failed["request"].get("location").is_none());
    }
}
