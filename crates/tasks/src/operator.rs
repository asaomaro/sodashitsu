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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Pending,
    Claimed,
    Launched,
    Failed,
    Rejected,
}

impl State {
    pub fn transition(self, transition: Transition) -> Option<Self> {
        match (self, transition) {
            (Self::Pending, Transition::Claim) => Some(Self::Claimed),
            (Self::Pending, Transition::Reject) => Some(Self::Rejected),
            (Self::Claimed, Transition::Finish(Finish::Launched)) => Some(Self::Launched),
            (Self::Claimed, Transition::Finish(Finish::Failed)) => Some(Self::Failed),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Claimed => "claimed",
            Self::Launched => "launched",
            Self::Failed => "failed",
            Self::Rejected => "rejected",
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
}

impl Summary {
    fn wire(self) -> Value {
        json!({
            "request_id":self.request, "workspace_id":self.target.workspace,
            "pane_id":self.target.pane, "run_id":self.target.run,
            "kind":self.engine.as_str(), "state":self.state.name()
        })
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
            Self::Single(summary) => json!({"version":1,"request":summary.wire()}),
            Self::Listed(values) => {
                if values.len() > MAX_REQUESTS {
                    return Err(Error::Limit);
                }
                let requests = values.into_iter().map(Summary::wire).collect::<Vec<_>>();
                json!({"version":1,"requests":requests})
            }
            Self::Claimed { summary, claim } => {
                if summary.state != State::Claimed {
                    return Err(Error::Invalid);
                }
                json!({"version":1,"request":summary.wire(),"claim":claim.0.encode()})
            }
        };
        wire::encode(
            &value,
            Limits {
                input_bytes: REPLY_BYTES,
                output_bytes: REPLY_BYTES,
                max_depth: 4,
                max_nodes: 7 * MAX_REQUESTS + 8,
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
        for state in [State::Launched, State::Failed, State::Rejected] {
            assert_eq!(state.transition(Transition::Claim), None);
            assert_eq!(state.transition(Transition::Reject), None);
            assert_eq!(state.transition(Transition::Finish(Finish::Failed)), None);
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
}
