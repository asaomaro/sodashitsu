//! Read-only inspection for the project of a running operator request.
pub use super::project_git_status::Query;
use super::{Claim, encode, parse};
use crate::{Error, Result, codec};
use serde_json::{Value, json};
use sodashitsu_protocol::json::{self as wire, Limits};
use sodashitsu_work_inspection::{self as core, InspectReply, ReadReply, Role};
pub use sodashitsu_work_inspection::{Kind, ReadRequest};

pub mod pane;

pub const PATH: &str = "/api/v1/internal/work/operator-project-skill";
pub const REQUEST_BYTES: usize = core::limits::SMALL_BYTES;
pub const REPLY_BYTES: usize = core::limits::LARGE_BYTES;

const REQUEST_FIELDS: &[&str] = &[
    "workspace_id",
    "request_id",
    "run_id",
    "read_id",
    "claim",
    "operation",
    "selection",
];
const REPLY_FIELDS: &[&str] = &[
    "workspace_id",
    "request_id",
    "run_id",
    "read_id",
    "operation",
    "result",
];
const REPLY_LIMITS: Limits = Limits {
    input_bytes: REPLY_BYTES,
    output_bytes: REPLY_BYTES,
    max_depth: 8,
    max_nodes: 20_032,
};

#[derive(Clone)]
pub enum Operation {
    List(Kind),
    Read(ReadRequest),
}

impl Operation {
    fn parse(name: &str, selection: Value) -> Result<Self> {
        match name {
            "list" => serde_json::from_value(selection)
                .map(Self::List)
                .map_err(|_| Error::Invalid),
            "read" => ReadRequest::from_value(selection)
                .map(Self::Read)
                .map_err(inspection_error),
            _ => Err(Error::Invalid),
        }
    }

    fn selection(&self) -> Value {
        match self {
            Self::List(kind) => json!(kind),
            Self::Read(selection) => json!(selection),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::List(_) => "list",
            Self::Read(_) => "read",
        }
    }
}

pub struct Request {
    pub query: Query,
    pub claim: Claim,
    pub operation: Operation,
}

impl Request {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let mut value = parse(bytes, REQUEST_BYTES)?;
        codec::bounded_keys(&value, REQUEST_FIELDS, REQUEST_BYTES)?;
        let selection = value["selection"].take();
        let operation = Operation::parse(codec::text(&value["operation"])?, selection)?;
        Ok(Self {
            query: Query::parse(&value)?,
            claim: Claim::parse(&value["claim"])?,
            operation,
        })
    }

    pub fn encode(&self) -> Result<String> {
        let mut value = self.query.value();
        value["claim"] = json!(self.claim.0.encode());
        value["operation"] = json!(self.operation.name());
        value["selection"] = self.operation.selection();
        encode(&value, REQUEST_BYTES)
    }
}

pub enum Inspection {
    Listed(InspectReply),
    Read(ReadReply),
}

impl Inspection {
    fn parse(operation: &Operation, result: Value) -> Result<Self> {
        match operation {
            Operation::List(_) => InspectReply::from_value(result)
                .map(Self::Listed)
                .map_err(inspection_error),
            Operation::Read(_) => ReadReply::from_value(result)
                .map(Self::Read)
                .map_err(inspection_error),
        }
    }

    pub fn to_value(&self) -> Value {
        match self {
            Self::Listed(result) => json!(result),
            Self::Read(result) => json!(result),
        }
    }

    pub fn catalogue_id(&self) -> core::Id {
        match self {
            Self::Listed(result) => *result.catalogue_id(),
            Self::Read(result) => *result.catalogue_id(),
        }
    }

    pub fn matches(&self, request: &Operation) -> bool {
        match (self, request) {
            (Self::Listed(result), Operation::List(kind)) => {
                result.kind() == kind
                    && result
                        .skills()
                        .iter()
                        .map(|skill| skill.source())
                        .chain(result.rules().iter().map(|rule| rule.source()))
                        .all(|source| {
                            source.role() == &Role::Project && source.ancestor() == &Some(0)
                        })
            }
            (Self::Read(result), Operation::Read(selection)) => {
                result.catalogue_id() == selection.catalogue_id()
                    && result.item_id() == selection.item_id()
                    && result.path() == selection.path()
            }
            _ => false,
        }
    }
}

pub struct Reply {
    query: Query,
    pub inspection: Inspection,
}

impl Reply {
    pub fn new(query: Query, inspection: Inspection) -> Self {
        Self { query, inspection }
    }

    fn matches(&self, request: &Request) -> bool {
        self.query == request.query
            && self.inspection.matches(&request.operation)
            && match &self.inspection {
                Inspection::Listed(result) => {
                    result.workspace_id().as_uuid() == request.query.workspace_id.as_uuid()
                }
                Inspection::Read(_) => true,
            }
    }

    pub fn parse_for(request: &Request, bytes: &[u8]) -> Result<Self> {
        let mut value = wire::parse(bytes, REPLY_LIMITS).map_err(|error| match error {
            wire::Error::InvalidJson | wire::Error::DuplicateKey => Error::Invalid,
            _ => Error::Limit,
        })?;
        codec::exact_keys(&value, REPLY_FIELDS)?;
        if value["operation"].as_str() != Some(request.operation.name()) {
            return Err(Error::Invalid);
        }
        let inspection = Inspection::parse(&request.operation, value["result"].take())?;
        let reply = Self::new(Query::parse(&value)?, inspection);
        if !reply.matches(request) {
            return Err(Error::Invalid);
        }
        Ok(reply)
    }

    pub fn encode_for(&self, request: &Request) -> Result<String> {
        if !self.matches(request) {
            return Err(Error::Invalid);
        }
        let mut value = self.query.value();
        value["operation"] = json!(request.operation.name());
        value["result"] = self.inspection.to_value();
        wire::encode(&value, REPLY_LIMITS).map_err(|_| Error::Limit)
    }
}

fn inspection_error(error: core::Error) -> Error {
    match error {
        core::Error::Limit => Error::Limit,
        _ => Error::Invalid,
    }
}

#[cfg(test)]
mod tests;
