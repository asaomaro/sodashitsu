//! Bounded standard UTF-8 JSON values. No JavaScript value normalization.
use serde::{
    Deserializer,
    de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Map, Number, Value};
use std::{fmt, io::Write};
pub const DEFAULT_INPUT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_OUTPUT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_DEPTH: usize = 64;
pub const MAX_NODES: usize = 65_536;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub input_bytes: usize,
    pub output_bytes: usize,
    pub max_depth: usize,
    pub max_nodes: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            input_bytes: DEFAULT_INPUT_BYTES,
            output_bytes: MAX_OUTPUT_BYTES,
            max_depth: 48,
            max_nodes: MAX_NODES,
        }
    }
}
impl Limits {
    pub fn validate(self) -> Result<()> {
        if !(1..=MAX_INPUT_BYTES).contains(&self.input_bytes)
            || !(1..=MAX_OUTPUT_BYTES).contains(&self.output_bytes)
            || !(1..=MAX_DEPTH).contains(&self.max_depth)
            || !(1..=MAX_NODES).contains(&self.max_nodes)
        {
            return Err(Error::InvalidLimits);
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidLimits,
    InvalidJson,
    DuplicateKey,
    InputLimit,
    OutputLimit,
    DepthLimit,
    NodeLimit,
    Allocation,
}
impl Error {
    fn message(self) -> &'static str {
        match self {
            Self::InvalidLimits => "invalid JSON limits",
            Self::InvalidJson => "invalid JSON",
            Self::DuplicateKey => "duplicate JSON object key",
            Self::InputLimit => "JSON input exceeds byte limit",
            Self::OutputLimit => "JSON output exceeds byte limit",
            Self::DepthLimit => "JSON exceeds depth limit",
            Self::NodeLimit => "JSON exceeds node limit",
            Self::Allocation => "JSON output allocation failed",
        }
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
struct Budget {
    limits: Limits,
    nodes: usize,
    failure: Option<Error>,
}
impl Budget {
    fn new(limits: Limits) -> Self {
        Self {
            limits,
            nodes: 0,
            failure: None,
        }
    }
    fn enter(&mut self, depth: usize) -> Result<()> {
        let error = if depth > self.limits.max_depth {
            Some(Error::DepthLimit)
        } else if self.nodes >= self.limits.max_nodes {
            Some(Error::NodeLimit)
        } else {
            None
        };
        if let Some(error) = error {
            self.failure = Some(error);
            return Err(error);
        }
        self.nodes += 1;
        Ok(())
    }
    fn de_error<E: de::Error>(&mut self, error: Error) -> E {
        self.failure = Some(error);
        E::custom(error.message())
    }
}
struct Seed<'a> {
    budget: &'a mut Budget,
    depth: usize,
}
impl<'de> DeserializeSeed<'de> for Seed<'_> {
    type Value = Value;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> std::result::Result<Value, D::Error> {
        self.budget.enter(self.depth).map_err(de::Error::custom)?;
        d.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for Seed<'_> {
    type Value = Value;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a standard JSON value")
    }
    fn visit_bool<E: de::Error>(self, value: bool) -> std::result::Result<Value, E> {
        Ok(Value::Bool(value))
    }
    fn visit_i64<E: de::Error>(self, value: i64) -> std::result::Result<Value, E> {
        Ok(Value::Number(value.into()))
    }
    fn visit_u64<E: de::Error>(self, value: u64) -> std::result::Result<Value, E> {
        Ok(Value::Number(value.into()))
    }
    fn visit_f64<E: de::Error>(self, value: f64) -> std::result::Result<Value, E> {
        Number::from_f64(value)
            .map(Value::Number)
            .ok_or_else(|| self.budget.de_error(Error::InvalidJson))
    }
    fn visit_str<E: de::Error>(self, value: &str) -> std::result::Result<Value, E> {
        Ok(Value::String(value.to_owned()))
    }
    fn visit_string<E: de::Error>(self, value: String) -> std::result::Result<Value, E> {
        Ok(Value::String(value))
    }
    fn visit_unit<E: de::Error>(self) -> std::result::Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_none<E: de::Error>(self) -> std::result::Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut access: A) -> std::result::Result<Value, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = access.next_element_seed(Seed {
            budget: self.budget,
            depth: self.depth + 1,
        })? {
            values.push(value);
        }
        Ok(Value::Array(values))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> std::result::Result<Value, A::Error> {
        let mut values = Map::new();
        while let Some(key) = access.next_key::<String>()? {
            if values.contains_key(&key) {
                return Err(self.budget.de_error(Error::DuplicateKey));
            }
            let value = access.next_value_seed(Seed {
                budget: self.budget,
                depth: self.depth + 1,
            })?;
            values.insert(key, value);
        }
        Ok(Value::Object(values))
    }
}
pub fn parse(bytes: &[u8], limits: Limits) -> Result<Value> {
    limits.validate()?;
    if bytes.len() > limits.input_bytes {
        return Err(Error::InputLimit);
    }
    let mut budget = Budget::new(limits);
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let result = Seed {
        budget: &mut budget,
        depth: 1,
    }
    .deserialize(&mut deserializer);
    let value = result.map_err(|_| budget.failure.unwrap_or(Error::InvalidJson))?;
    deserializer.end().map_err(|_| Error::InvalidJson)?;
    Ok(value)
}
fn walk_value(value: &Value, budget: &mut Budget, depth: usize) -> Result<()> {
    budget.enter(depth)?;
    match value {
        Value::String(s) if s.len() > budget.limits.output_bytes => return Err(Error::OutputLimit),
        Value::Array(values) => {
            if values.len() > budget.limits.max_nodes - budget.nodes {
                return Err(Error::NodeLimit);
            }
            for value in values {
                walk_value(value, budget, depth + 1)?;
            }
        }
        Value::Object(values) => {
            if values.len() > budget.limits.max_nodes - budget.nodes {
                return Err(Error::NodeLimit);
            }
            for (key, value) in values {
                if key.len() > budget.limits.output_bytes {
                    return Err(Error::OutputLimit);
                }
                walk_value(value, budget, depth + 1)?;
            }
        }
        _ => (),
    }
    Ok(())
}
struct Writer {
    bytes: Vec<u8>,
    limit: usize,
    failure: Option<Error>,
}
impl Write for Writer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > self.limit - self.bytes.len() {
            self.failure = Some(Error::OutputLimit);
            return Err(std::io::Error::other("JSON output byte limit"));
        }
        let needed = self.bytes.len() + bytes.len();
        if needed > self.bytes.capacity() {
            let capacity = self
                .bytes
                .capacity()
                .max(256)
                .saturating_mul(2)
                .max(needed)
                .min(self.limit);
            if self
                .bytes
                .try_reserve_exact(capacity - self.bytes.len())
                .is_err()
            {
                self.failure = Some(Error::Allocation);
                return Err(std::io::Error::other("JSON allocation"));
            }
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
/// Checks structure and returns its node count. Actual serialized byte size
/// (including escaping and punctuation) is enforced by encode.
pub fn validate(value: &Value, limits: Limits) -> Result<usize> {
    limits.validate()?;
    let mut budget = Budget::new(limits);
    walk_value(value, &mut budget, 1)?;
    Ok(budget.nodes)
}

pub fn encode(value: &Value, limits: Limits) -> Result<String> {
    limits.validate()?;
    validate(value, limits)?;
    let mut writer = Writer {
        bytes: Vec::new(),
        limit: limits.output_bytes,
        failure: None,
    };
    serde_json::to_writer(&mut writer, value)
        .map_err(|_| writer.failure.unwrap_or(Error::InvalidJson))?;
    writer.bytes.shrink_to_fit();
    Ok(String::from_utf8(writer.bytes).expect("JSON serializer produces UTF-8"))
}
