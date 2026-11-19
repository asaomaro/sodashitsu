//! Public request and receipt for an operator launching a B request on A.
use crate::{Error, Id, Result, codec, operator::Activation};
use serde_json::json;
use sodashitsu_protocol::json::{self as wire, Limits};

mod ledger;
pub use ledger::{Admission, Ledger, Owner, Ticket};

pub const PATH: &str = "/api/v1/work/machine-operator-launch";
pub const BODY_BYTES: usize = 4 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub scope_id: Id,
    pub connection_id: Id,
    pub workspace_id: Id,
    pub request_id: Id,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Launch { operation_id: Id, target: Target },
    Status { operation_id: Id },
}

impl Request {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > BODY_BYTES {
            return Err(Error::Limit);
        }
        let body = codec::parse(bytes)?;
        let operation_id = codec::id(&body["operation_id"])?;
        match codec::text(&body["action"])? {
            "launch" => {
                codec::keys(
                    &body,
                    &[
                        "action",
                        "operation_id",
                        "scope_id",
                        "connection_id",
                        "workspace_id",
                        "request_id",
                    ],
                )?;
                Ok(Self::Launch {
                    operation_id,
                    target: Target {
                        scope_id: codec::id(&body["scope_id"])?,
                        connection_id: codec::id(&body["connection_id"])?,
                        workspace_id: codec::id(&body["workspace_id"])?,
                        request_id: codec::id(&body["request_id"])?,
                    },
                })
            }
            "status" => {
                codec::keys(&body, &["action", "operation_id"])?;
                Ok(Self::Status { operation_id })
            }
            _ => Err(Error::Invalid),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Accepted,
    Starting,
    Settled(Activation),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub operation_id: Id,
    pub request_id: Id,
    pub state: State,
}

impl Receipt {
    pub fn encode(self) -> Result<String> {
        let state = match self.state {
            State::Accepted => "accepted",
            State::Starting => "starting",
            State::Settled(Activation::Launched(_)) => "launched",
            State::Settled(Activation::Failed(_)) => "failed",
            State::Settled(Activation::Unknown) => "unknown",
        };
        let mut value = json!({
            "operation_id": self.operation_id, "request_id": self.request_id, "state": state,
        });
        match self.state {
            State::Settled(Activation::Launched(location)) => value["location"] = location.wire(),
            State::Settled(Activation::Failed(reason)) => value["failure"] = json!(reason.name()),
            _ => {}
        }
        wire::encode(
            &value,
            Limits {
                input_bytes: BODY_BYTES,
                output_bytes: BODY_BYTES,
                max_depth: 3,
                max_nodes: 20,
            },
        )
        .map_err(|_| Error::Limit)
    }
}

#[cfg(test)]
mod tests;
