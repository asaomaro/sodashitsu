//! Bounded private bridge values. The live machine and operator authenticate at the transport.
use crate::{
    Error, Id, Result, codec,
    extension_operator::{HTTP_REPLY_BYTES, PromptOutcome, State, Summary, page_cursor},
    limits,
    operator::Activation,
};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    json::{self as wire, Limits},
    pane_invocation::{CAPABILITY_BYTES, Capability},
};
use std::fmt;

pub mod project_edit;
pub mod project_exec;
pub mod project_git_commit_diff;
pub mod project_git_history;
pub mod project_git_status;
pub mod project_git_worktree_diff;
pub mod project_list;
pub mod project_memory;
pub mod project_read;
pub mod project_search;
pub mod project_skill;

pub const PATH: &str = "/api/v1/internal/work/extension-operator-requests";
pub const REQUEST_BYTES: usize = 4 * 1024;
pub const LIST_REPLY_BYTES: usize = HTTP_REPLY_BYTES;
pub const CLAIM_REPLY_BYTES: usize = 416 * 1024;
pub const CHECK_REPLY_BYTES: usize = REQUEST_BYTES;
pub const INSTRUCTION_BYTES: usize = limits::FILE_BYTES;

pub struct Claim(Capability);

impl Claim {
    pub fn new(bytes: [u8; CAPABILITY_BYTES]) -> Result<Self> {
        if bytes == [0; CAPABILITY_BYTES] {
            return Err(Error::Invalid);
        }
        Ok(Self(Capability::new(bytes)))
    }

    pub fn bytes(&self) -> &[u8; CAPABILITY_BYTES] {
        self.0.bytes()
    }

    fn parse(value: &Value) -> Result<Self> {
        let capability = Capability::parse(codec::text(value)?).ok_or(Error::Invalid)?;
        Self::new(*capability.bytes())
    }
}

impl fmt::Debug for Claim {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str("Claim([redacted])")
    }
}

pub struct Instruction(Box<str>);

impl Instruction {
    pub fn new(text: Box<str>) -> Result<Self> {
        if text.len() > INSTRUCTION_BYTES {
            return Err(Error::Limit);
        }
        if text.trim().is_empty() || text.contains('\0') {
            return Err(Error::Invalid);
        }
        Ok(Self(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Instruction {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str("Instruction([redacted])")
    }
}

/// The operation's internal run ID appears in the private wire, never in diagnostics.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PromptRunId(pub Id);

impl fmt::Debug for PromptRunId {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str("PromptRunId([redacted])")
    }
}

#[derive(Debug)]
pub struct PromptDelivery {
    pub instruction_id: Id,
    pub instruction: Instruction,
}

impl PromptDelivery {
    fn parse(mut value: Value) -> Result<Option<Self>> {
        if value.is_null() {
            return Ok(None);
        }
        codec::bounded_keys(&value, &["instruction_id", "text"], CLAIM_REPLY_BYTES)?;
        let instruction_id = codec::id(&value["instruction_id"])?;
        let Value::String(text) = value["text"].take() else {
            return Err(Error::Invalid);
        };
        Ok(Some(Self {
            instruction_id,
            instruction: Instruction::new(text.into_boxed_str())?,
        }))
    }
}

#[derive(Debug)]
pub enum Request {
    List {
        workspace_id: Id,
        after_request_id: Option<Id>,
    },
    Claim {
        workspace_id: Id,
        request_id: Id,
    },
    Check {
        workspace_id: Id,
        request_id: Id,
        claim: Claim,
    },
    Finish {
        workspace_id: Id,
        request_id: Id,
        claim: Claim,
        result: Activation,
    },
    TakePrompt {
        workspace_id: Id,
        request_id: Id,
        run_id: PromptRunId,
        claim: Claim,
    },
    CheckPrompt {
        workspace_id: Id,
        request_id: Id,
        run_id: PromptRunId,
        instruction_id: Id,
        claim: Claim,
    },
    FinishPrompt {
        workspace_id: Id,
        request_id: Id,
        run_id: PromptRunId,
        instruction_id: Id,
        claim: Claim,
        result: PromptOutcome,
    },
    ProjectRead(project_read::Request),
    ProjectList(project_list::Request),
    ProjectSearch(project_search::Request),
}

impl Request {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let value = parse(bytes, REQUEST_BYTES)?;
        let workspace_id = codec::id(&value["workspace_id"])?;
        match codec::text(&value["action"])? {
            "list" => {
                let after = value.get("after_request_id");
                let fields: &[&str] = if after.is_some() {
                    &["action", "workspace_id", "after_request_id"]
                } else {
                    &["action", "workspace_id"]
                };
                codec::bounded_keys(&value, fields, REQUEST_BYTES)?;
                Ok(Self::List {
                    workspace_id,
                    after_request_id: after.map(codec::id).transpose()?,
                })
            }
            "claim" => {
                codec::bounded_keys(
                    &value,
                    &["action", "workspace_id", "request_id"],
                    REQUEST_BYTES,
                )?;
                Ok(Self::Claim {
                    workspace_id,
                    request_id: codec::id(&value["request_id"])?,
                })
            }
            "check" => {
                codec::bounded_keys(
                    &value,
                    &["action", "workspace_id", "request_id", "claim"],
                    REQUEST_BYTES,
                )?;
                Ok(Self::Check {
                    workspace_id,
                    request_id: codec::id(&value["request_id"])?,
                    claim: Claim::parse(&value["claim"])?,
                })
            }
            "finish" => {
                codec::bounded_keys(
                    &value,
                    &["action", "workspace_id", "request_id", "claim", "result"],
                    REQUEST_BYTES,
                )?;
                Ok(Self::Finish {
                    workspace_id,
                    request_id: codec::id(&value["request_id"])?,
                    claim: Claim::parse(&value["claim"])?,
                    result: Activation::parse(&value["result"])?,
                })
            }
            "take_prompt" => {
                codec::bounded_keys(
                    &value,
                    &["action", "workspace_id", "request_id", "run_id", "claim"],
                    REQUEST_BYTES,
                )?;
                Ok(Self::TakePrompt {
                    workspace_id,
                    request_id: codec::id(&value["request_id"])?,
                    run_id: PromptRunId(codec::id(&value["run_id"])?),
                    claim: Claim::parse(&value["claim"])?,
                })
            }
            "check_prompt" => {
                codec::bounded_keys(
                    &value,
                    &[
                        "action",
                        "workspace_id",
                        "request_id",
                        "run_id",
                        "instruction_id",
                        "claim",
                    ],
                    REQUEST_BYTES,
                )?;
                Ok(Self::CheckPrompt {
                    workspace_id,
                    request_id: codec::id(&value["request_id"])?,
                    run_id: PromptRunId(codec::id(&value["run_id"])?),
                    instruction_id: codec::id(&value["instruction_id"])?,
                    claim: Claim::parse(&value["claim"])?,
                })
            }
            "finish_prompt" => {
                codec::bounded_keys(
                    &value,
                    &[
                        "action",
                        "workspace_id",
                        "request_id",
                        "run_id",
                        "instruction_id",
                        "claim",
                        "result",
                    ],
                    REQUEST_BYTES,
                )?;
                Ok(Self::FinishPrompt {
                    workspace_id,
                    request_id: codec::id(&value["request_id"])?,
                    run_id: PromptRunId(codec::id(&value["run_id"])?),
                    instruction_id: codec::id(&value["instruction_id"])?,
                    claim: Claim::parse(&value["claim"])?,
                    result: PromptOutcome::parse(codec::text(&value["result"])?)?,
                })
            }
            project_search::ACTION => Ok(Self::ProjectSearch(project_search::Request::from_value(
                &value,
            )?)),
            project_list::ACTION => Ok(Self::ProjectList(project_list::Request::from_value(
                &value,
            )?)),
            project_read::ACTION => Ok(Self::ProjectRead(project_read::Request::from_value(
                &value,
            )?)),
            _ => Err(Error::Invalid),
        }
    }

    pub fn encode(&self) -> Result<String> {
        let value = match self {
            Self::List {
                workspace_id,
                after_request_id,
            } => {
                let mut value = json!({"action":"list", "workspace_id":workspace_id});
                if let Some(after) = after_request_id {
                    value["after_request_id"] = json!(after);
                }
                value
            }
            Self::Claim {
                workspace_id,
                request_id,
            } => {
                json!({"action":"claim", "workspace_id":workspace_id, "request_id":request_id})
            }
            Self::Check {
                workspace_id,
                request_id,
                claim,
            } => json!({
                "action":"check", "workspace_id":workspace_id, "request_id":request_id,
                "claim":claim.0.encode()
            }),
            Self::Finish {
                workspace_id,
                request_id,
                claim,
                result,
            } => json!({
                "action":"finish", "workspace_id":workspace_id, "request_id":request_id,
                "claim":claim.0.encode(), "result":result.wire()
            }),
            Self::TakePrompt {
                workspace_id,
                request_id,
                run_id,
                claim,
            } => json!({
                "action":"take_prompt", "workspace_id":workspace_id, "request_id":request_id,
                "run_id":run_id.0, "claim":claim.0.encode()
            }),
            Self::CheckPrompt {
                workspace_id,
                request_id,
                run_id,
                instruction_id,
                claim,
            } => json!({
                "action":"check_prompt", "workspace_id":workspace_id, "request_id":request_id,
                "run_id":run_id.0, "instruction_id":instruction_id, "claim":claim.0.encode()
            }),
            Self::FinishPrompt {
                workspace_id,
                request_id,
                run_id,
                instruction_id,
                claim,
                result,
            } => json!({
                "action":"finish_prompt", "workspace_id":workspace_id, "request_id":request_id,
                "run_id":run_id.0, "instruction_id":instruction_id, "claim":claim.0.encode(), "result":result.name()
            }),
            Self::ProjectRead(request) => request.to_value(),
            Self::ProjectList(request) => request.to_value(),
            Self::ProjectSearch(request) => request.to_value(),
        };
        encode(&value, REQUEST_BYTES)
    }

    pub fn max_reply_bytes(&self) -> usize {
        match self {
            Self::List { .. } => LIST_REPLY_BYTES,
            Self::Claim { .. } | Self::TakePrompt { .. } => CLAIM_REPLY_BYTES,
            Self::Check { .. }
            | Self::Finish { .. }
            | Self::CheckPrompt { .. }
            | Self::FinishPrompt { .. } => CHECK_REPLY_BYTES,
            Self::ProjectRead(_) => project_read::REPLY_BYTES,
            Self::ProjectList(_) => project_list::REPLY_BYTES,
            Self::ProjectSearch(_) => project_search::REPLY_BYTES,
        }
    }

    pub fn parse_reply(&self, bytes: &[u8]) -> Result<Reply> {
        if let Self::ProjectList(request) = self {
            return Ok(Reply::ProjectList(project_list::Reply::parse_for(
                request, bytes,
            )?));
        }
        if let Self::ProjectSearch(request) = self {
            return Ok(Reply::ProjectSearch(project_search::Reply::parse_for(
                request, bytes,
            )?));
        }
        let max_bytes = self.max_reply_bytes();
        let mut value = parse(bytes, max_bytes)?;
        let result = match codec::text(&value["action"])? {
            "list" => {
                codec::bounded_keys(
                    &value,
                    &[
                        "action",
                        "workspace_id",
                        "requests",
                        "next_after_request_id",
                    ],
                    max_bytes,
                )?;
                let rows = value["requests"].as_array_mut().ok_or(Error::Invalid)?;
                if rows.len() > crate::extension_operator::PAGE_SIZE {
                    return Err(Error::Limit);
                }
                let requests = std::mem::take(rows)
                    .into_iter()
                    .map(Summary::from_value)
                    .collect::<Result<Vec<_>>>()?;
                Reply::Listed {
                    workspace_id: codec::id(&value["workspace_id"])?,
                    requests,
                    next_after_request_id: codec::optional_id(&value["next_after_request_id"])?,
                }
            }
            "claim" => {
                codec::bounded_keys(
                    &value,
                    &["action", "request", "instruction", "claim"],
                    max_bytes,
                )?;
                let Value::String(text) = value["instruction"].take() else {
                    return Err(Error::Invalid);
                };
                Reply::Claimed {
                    request: Summary::from_value(value["request"].take())?,
                    instruction: Instruction::new(text.into_boxed_str())?,
                    claim: Claim::parse(&value["claim"])?,
                }
            }
            "check" => {
                codec::bounded_keys(&value, &["action", "workspace_id", "request_id"], max_bytes)?;
                Reply::Current {
                    workspace_id: codec::id(&value["workspace_id"])?,
                    request_id: codec::id(&value["request_id"])?,
                }
            }
            "finish" => {
                codec::bounded_keys(&value, &["action", "workspace_id", "request_id"], max_bytes)?;
                Reply::Finished {
                    workspace_id: codec::id(&value["workspace_id"])?,
                    request_id: codec::id(&value["request_id"])?,
                }
            }
            "take_prompt" => {
                codec::bounded_keys(
                    &value,
                    &[
                        "action",
                        "workspace_id",
                        "request_id",
                        "run_id",
                        "instruction",
                    ],
                    max_bytes,
                )?;
                Reply::Prompt {
                    workspace_id: codec::id(&value["workspace_id"])?,
                    request_id: codec::id(&value["request_id"])?,
                    run_id: PromptRunId(codec::id(&value["run_id"])?),
                    delivery: PromptDelivery::parse(value["instruction"].take())?,
                }
            }
            "check_prompt" => {
                codec::bounded_keys(
                    &value,
                    &[
                        "action",
                        "workspace_id",
                        "request_id",
                        "run_id",
                        "instruction_id",
                    ],
                    max_bytes,
                )?;
                Reply::PromptCurrent {
                    workspace_id: codec::id(&value["workspace_id"])?,
                    request_id: codec::id(&value["request_id"])?,
                    run_id: PromptRunId(codec::id(&value["run_id"])?),
                    instruction_id: codec::id(&value["instruction_id"])?,
                }
            }
            "finish_prompt" => {
                codec::bounded_keys(
                    &value,
                    &[
                        "action",
                        "workspace_id",
                        "request_id",
                        "run_id",
                        "instruction_id",
                    ],
                    max_bytes,
                )?;
                Reply::PromptFinished {
                    workspace_id: codec::id(&value["workspace_id"])?,
                    request_id: codec::id(&value["request_id"])?,
                    run_id: PromptRunId(codec::id(&value["run_id"])?),
                    instruction_id: codec::id(&value["instruction_id"])?,
                }
            }
            project_read::ACTION => {
                let Self::ProjectRead(request) = self else {
                    return Err(Error::Invalid);
                };
                Reply::ProjectRead(project_read::Reply::from_value_for(request, &value)?)
            }
            _ => return Err(Error::Invalid),
        };
        result.check(self)?;
        Ok(result)
    }
}

#[derive(Debug)]
pub enum Reply {
    Listed {
        workspace_id: Id,
        requests: Vec<Summary>,
        next_after_request_id: Option<Id>,
    },
    Claimed {
        request: Summary,
        instruction: Instruction,
        claim: Claim,
    },
    Current {
        workspace_id: Id,
        request_id: Id,
    },
    Finished {
        workspace_id: Id,
        request_id: Id,
    },
    Prompt {
        workspace_id: Id,
        request_id: Id,
        run_id: PromptRunId,
        delivery: Option<PromptDelivery>,
    },
    PromptCurrent {
        workspace_id: Id,
        request_id: Id,
        run_id: PromptRunId,
        instruction_id: Id,
    },
    PromptFinished {
        workspace_id: Id,
        request_id: Id,
        run_id: PromptRunId,
        instruction_id: Id,
    },
    ProjectRead(project_read::Reply),
    ProjectList(project_list::Reply),
    ProjectSearch(project_search::Reply),
}

impl Reply {
    pub fn encode_for(&self, request: &Request) -> Result<String> {
        self.check(request)?;
        let value = match self {
            Self::Listed {
                workspace_id,
                requests,
                next_after_request_id,
            } => {
                let rows = requests
                    .iter()
                    .map(Summary::checked_value)
                    .collect::<Result<Vec<_>>>()?;
                json!({
                    "action":"list", "workspace_id":workspace_id, "requests":rows,
                    "next_after_request_id":next_after_request_id
                })
            }
            Self::Claimed {
                request,
                instruction,
                claim,
            } => json!({
                "action":"claim", "request":request.checked_value()?,
                "instruction":instruction.as_str(), "claim":claim.0.encode()
            }),
            Self::Current {
                workspace_id,
                request_id,
            } => {
                json!({"action":"check", "workspace_id":workspace_id, "request_id":request_id})
            }
            Self::Finished {
                workspace_id,
                request_id,
            } => json!({"action":"finish", "workspace_id":workspace_id, "request_id":request_id}),
            Self::Prompt {
                workspace_id,
                request_id,
                run_id,
                delivery,
            } => json!({
                "action":"take_prompt", "workspace_id":workspace_id, "request_id":request_id, "run_id":run_id.0,
                "instruction":delivery.as_ref().map(|item| json!({
                    "instruction_id":item.instruction_id, "text":item.instruction.as_str(),
                })),
            }),
            Self::PromptCurrent {
                workspace_id,
                request_id,
                run_id,
                instruction_id,
            } => json!({
                "action":"check_prompt", "workspace_id":workspace_id, "request_id":request_id,
                "run_id":run_id.0, "instruction_id":instruction_id
            }),
            Self::PromptFinished {
                workspace_id,
                request_id,
                run_id,
                instruction_id,
            } => json!({
                "action":"finish_prompt", "workspace_id":workspace_id, "request_id":request_id,
                "run_id":run_id.0, "instruction_id":instruction_id
            }),
            Self::ProjectRead(reply) => reply.to_value(),
            Self::ProjectList(reply) => return reply.encode(),
            Self::ProjectSearch(reply) => return reply.encode(),
        };
        encode(&value, request.max_reply_bytes())
    }

    fn check(&self, request: &Request) -> Result<()> {
        match (self, request) {
            (
                Self::Listed {
                    workspace_id,
                    requests,
                    next_after_request_id,
                },
                Request::List {
                    workspace_id: expected,
                    after_request_id,
                },
            ) if workspace_id == expected => {
                let next = page_cursor(requests, next_after_request_id.is_some())?;
                if next != *next_after_request_id
                    || requests.iter().any(|summary| {
                        summary.workspace_id != *expected
                            || !matches!(summary.state, State::Pending | State::Rejected)
                            || after_request_id.is_some_and(|after| summary.request_id <= after)
                    })
                {
                    return Err(Error::Invalid);
                }
                Ok(())
            }
            (
                Self::Claimed {
                    request: summary, ..
                },
                Request::Claim {
                    workspace_id,
                    request_id,
                },
            ) if summary.workspace_id == *workspace_id
                && summary.request_id == *request_id
                && summary.state == State::Pending =>
            {
                Ok(())
            }
            (
                Self::Current {
                    workspace_id,
                    request_id,
                },
                Request::Check {
                    workspace_id: expected,
                    request_id: id,
                    ..
                },
            )
            | (
                Self::Finished {
                    workspace_id,
                    request_id,
                },
                Request::Finish {
                    workspace_id: expected,
                    request_id: id,
                    ..
                },
            ) if workspace_id == expected && request_id == id => Ok(()),
            (
                Self::Prompt {
                    workspace_id,
                    request_id,
                    run_id,
                    ..
                },
                Request::TakePrompt {
                    workspace_id: expected,
                    request_id: id,
                    run_id: run,
                    ..
                },
            ) if workspace_id == expected && request_id == id && run_id == run => Ok(()),
            (
                Self::PromptCurrent {
                    workspace_id,
                    request_id,
                    run_id,
                    instruction_id,
                },
                Request::CheckPrompt {
                    workspace_id: expected,
                    request_id: id,
                    run_id: run,
                    instruction_id: instruction,
                    ..
                },
            )
            | (
                Self::PromptFinished {
                    workspace_id,
                    request_id,
                    run_id,
                    instruction_id,
                },
                Request::FinishPrompt {
                    workspace_id: expected,
                    request_id: id,
                    run_id: run,
                    instruction_id: instruction,
                    ..
                },
            ) if workspace_id == expected
                && request_id == id
                && run_id == run
                && instruction_id == instruction =>
            {
                Ok(())
            }
            (Self::ProjectSearch(reply), Request::ProjectSearch(request))
                if reply.query() == &request.query =>
            {
                Ok(())
            }
            (Self::ProjectList(reply), Request::ProjectList(request))
                if reply.query() == &request.query =>
            {
                Ok(())
            }
            (Self::ProjectRead(reply), Request::ProjectRead(request))
                if reply.query() == &request.query =>
            {
                Ok(())
            }
            _ => Err(Error::Invalid),
        }
    }
}

fn budget(bytes: usize) -> Limits {
    Limits {
        input_bytes: bytes,
        output_bytes: bytes,
        max_depth: limits::REQUEST_DEPTH,
        max_nodes: limits::REQUEST_NODES,
    }
}

fn parse(bytes: &[u8], maximum: usize) -> Result<Value> {
    wire::parse(bytes, budget(maximum)).map_err(|error| match error {
        wire::Error::InvalidJson | wire::Error::DuplicateKey => Error::Invalid,
        _ => Error::Limit,
    })
}

fn encode(value: &Value, maximum: usize) -> Result<String> {
    wire::encode(value, budget(maximum)).map_err(|_| Error::Limit)
}

fn pane_frame(line: &[u8], maximum: usize) -> Result<&[u8]> {
    if line.len() > maximum {
        return Err(Error::Limit);
    }
    let raw = line.strip_suffix(b"\n").ok_or(Error::Invalid)?;
    if raw.contains(&b'\n') {
        return Err(Error::Invalid);
    }
    Ok(raw)
}

#[cfg(test)]
mod tests;
