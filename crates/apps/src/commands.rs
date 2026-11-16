use crate::{Error, Id, OperationName, Result, limits, types::*};
use serde::Serialize;
use serde_json::Value;
use sodashitsu_protocol::json as native;
use std::{collections::BTreeSet, fmt};

#[derive(Clone, PartialEq, Serialize)]
pub struct Definition {
    name: OperationName,
    description: String,
    input_schema: Value,
}
impl Definition {
    pub fn name(&self) -> &OperationName {
        &self.name
    }
    pub fn description(&self) -> &str {
        &self.description
    }
    pub fn input_schema(&self) -> &Value {
        &self.input_schema
    }
}
impl fmt::Debug for Definition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Definition([redacted])")
    }
}

/// Current app.register parameters; no unchecked Deserialize implementation.
/// ```compile_fail
/// let _: sodashitsu_apps::Register = serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone, PartialEq, Serialize)]
pub struct Register {
    operations: Vec<Definition>,
    #[serde(skip)]
    encoded_bytes: usize,
    #[serde(skip)]
    schema_bytes: usize,
}
impl Register {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(
            native::parse(
                bytes,
                budget(
                    limits::REGISTER_BYTES,
                    limits::REGISTER_DEPTH,
                    limits::REGISTER_NODES,
                ),
            )
            .map_err(crate::json_error)?,
        )
    }
    pub fn from_value(value: Value) -> Result<Self> {
        let encoded_bytes = bounded(
            &value,
            budget(
                limits::REGISTER_BYTES,
                limits::REGISTER_DEPTH,
                limits::REGISTER_NODES,
            ),
        )?;
        let mut map = object(value)?;
        keys(&map, &["operations"])?;
        let Some(Value::Array(values)) = map.remove("operations") else {
            return Err(Error::Invalid);
        };
        if values.len() > limits::OPERATIONS {
            return Err(Error::Limit);
        }
        let mut names = BTreeSet::new();
        let mut operations = Vec::with_capacity(values.len());
        let mut schema_bytes = 0usize;
        for value in values {
            let mut fields = object(value)?;
            keys(&fields, &["name", "description", "input_schema"])?;
            let name = OperationName::parse(&text(fields.remove("name"))?)?;
            if !names.insert(name.clone()) {
                return Err(Error::Invalid);
            }
            let label = text(fields.remove("description"))?;
            description(&label)?;
            let schema = fields.remove("input_schema").ok_or(Error::Invalid)?;
            if !schema.is_object() {
                return Err(Error::Invalid);
            }
            let cost = bounded(
                &schema,
                budget(
                    limits::SCHEMA_BYTES,
                    limits::REGISTER_DEPTH,
                    limits::REGISTER_NODES,
                ),
            )?;
            schema_bytes = schema_bytes.checked_add(cost).ok_or(Error::Limit)?;
            if schema_bytes > limits::SCHEMAS_BYTES {
                return Err(Error::Limit);
            }
            operations.push(Definition {
                name,
                description: label,
                input_schema: schema,
            });
        }
        Ok(Self {
            operations,
            encoded_bytes,
            schema_bytes,
        })
    }
    pub fn operations(&self) -> &[Definition] {
        &self.operations
    }
    pub fn encoded_bytes(&self) -> usize {
        self.encoded_bytes
    }
    pub fn schema_bytes(&self) -> usize {
        self.schema_bytes
    }
}
impl fmt::Debug for Register {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Register")
            .field("operations", &self.operations.len())
            .field("encoded_bytes", &self.encoded_bytes)
            .finish()
    }
}

#[derive(Clone)]
enum Outcome {
    Success(Value),
    Failed(String),
}
/// A validated author response. It is not proof of target permission or delivery.
#[derive(Clone)]
pub struct AuthorResult {
    call_id: Id,
    outcome: Outcome,
    encoded_bytes: usize,
}
impl AuthorResult {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(
            native::parse(
                bytes,
                budget(
                    limits::RESULT_BYTES,
                    limits::RESULT_DEPTH,
                    limits::RESULT_NODES,
                ),
            )
            .map_err(crate::json_error)?,
        )
    }
    pub fn from_value(value: Value) -> Result<Self> {
        let encoded_bytes = bounded(
            &value,
            budget(
                limits::RESULT_BYTES,
                limits::RESULT_DEPTH,
                limits::RESULT_NODES,
            ),
        )?;
        let mut map = object(value)?;
        let ok = map
            .get("ok")
            .and_then(Value::as_bool)
            .ok_or(Error::Invalid)?;
        keys(
            &map,
            if ok {
                &["call_id", "ok", "result"]
            } else {
                &["call_id", "ok", "error"]
            },
        )?;
        let call_id = Id::parse(&text(map.remove("call_id"))?)?;
        let outcome = if ok {
            Outcome::Success(map.remove("result").ok_or(Error::Invalid)?)
        } else {
            let error = text(map.remove("error"))?;
            if error.is_empty() {
                return Err(Error::Invalid);
            }
            if error.len() > limits::DESCRIPTION_BYTES
                || error.chars().count() > limits::DESCRIPTION_SCALARS
            {
                return Err(Error::Limit);
            }
            Outcome::Failed(error)
        };
        Ok(Self {
            call_id,
            outcome,
            encoded_bytes,
        })
    }
    pub fn call_id(&self) -> Id {
        self.call_id
    }
    pub fn ok(&self) -> bool {
        matches!(self.outcome, Outcome::Success(_))
    }
    pub fn result(&self) -> Option<&Value> {
        match &self.outcome {
            Outcome::Success(value) => Some(value),
            _ => None,
        }
    }
    pub fn error(&self) -> Option<&str> {
        match &self.outcome {
            Outcome::Failed(value) => Some(value),
            _ => None,
        }
    }
    pub fn encoded_bytes(&self) -> usize {
        self.encoded_bytes
    }
}
impl fmt::Debug for AuthorResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthorResult")
            .field("call_id", &self.call_id)
            .field("ok", &self.ok())
            .field("encoded_bytes", &self.encoded_bytes)
            .finish()
    }
}
