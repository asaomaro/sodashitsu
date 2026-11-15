//! Current native disabled-extension state. Old or invalid documents are rejected.
use serde_json::{Value, json};
use sodashitsu_protocol::json::{self as native, Limits};
use std::{collections::BTreeSet, fmt};
pub const FILE_BYTES: usize = 128 * 1024;
pub const KEYS_MAX: usize = 256;
pub const KNOWN_KEYS_MAX: usize = 1024;
pub const KEY_BYTES_MAX: usize = 137;
fn limits() -> Limits {
    Limits {
        input_bytes: FILE_BYTES,
        output_bytes: FILE_BYTES,
        max_depth: 3,
        max_nodes: KEYS_MAX + 3,
    }
}
fn id(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
}
fn valid_key(key: &str) -> bool {
    if key.len() > KEY_BYTES_MAX {
        return false;
    }
    if let Some(id_text) = key.strip_prefix("user:") {
        return id(id_text);
    }
    let Some((hash, id_text)) = key.strip_prefix("project:").and_then(|s| s.split_once(':')) else {
        return false;
    };
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && id(id_text)
}
pub(crate) fn validate_input(key: &str, known: &[String]) -> Result<(), StateError> {
    if known.len() > KNOWN_KEYS_MAX {
        return Err(StateError::Limit);
    }
    if !valid_key(key) || known.iter().any(|k| !valid_key(k)) {
        return Err(StateError::InvalidKey);
    }
    Ok(())
}
#[derive(Clone, Default, PartialEq, Eq)]
pub struct DisabledKeys(Vec<String>);
impl fmt::Debug for DisabledKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DisabledKeys")
            .field("count", &self.0.len())
            .finish()
    }
}
impl DisabledKeys {
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }
    pub fn contains(&self, key: &str) -> bool {
        self.0.iter().any(|k| k == key)
    }
    pub fn to_json(&self) -> String {
        // The private invariant bounds every key, node and byte below limits.
        let mut text = native::encode(&json!({"schema_version":1,"disabled":self.0}), limits())
            .expect("validated disabled state");
        text.push('\n');
        text
    }
    pub fn plan_set(
        &self,
        key: &str,
        disabled: bool,
        known: &[String],
    ) -> Result<Self, StateError> {
        validate_input(key, known)?;
        let known: BTreeSet<&str> = known.iter().map(String::as_str).collect();
        let mut set = self.0.clone();
        if disabled {
            if !self.contains(key) {
                set.push(key.to_owned());
            }
        } else {
            set.retain(|k| k != key);
        }
        set.retain(|k| known.contains(k.as_str()) || k.starts_with("project:"));
        let mut index = 0;
        while set.len() > KEYS_MAX && index < set.len() {
            if set[index].starts_with("project:") && !known.contains(set[index].as_str()) {
                set.remove(index);
            } else {
                index += 1;
            }
        }
        if set.len() > KEYS_MAX {
            return Err(StateError::Limit);
        }
        Ok(Self(set))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateError {
    InvalidKey,
    Limit,
}
impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidKey => "invalid disabled extension key",
            Self::Limit => "disabled extension state exceeds key limits",
        })
    }
}
impl std::error::Error for StateError {}
#[derive(Debug)]
pub enum StateLoad {
    Ok(DisabledKeys),
    Fail(String),
}
pub fn parse_state_json(text: &str) -> StateLoad {
    let failure = || StateLoad::Fail("extension-state.json: invalid current state".into());
    let Ok(Value::Object(mut object)) = native::parse(text.as_bytes(), limits()) else {
        return failure();
    };
    if object.len() != 2 || object.remove("schema_version").and_then(|v| v.as_u64()) != Some(1) {
        return failure();
    }
    let Some(Value::Array(values)) = object.remove("disabled") else {
        return failure();
    };
    if !object.is_empty() || values.len() > KEYS_MAX {
        return failure();
    }
    let mut seen = BTreeSet::new();
    let mut keys = Vec::with_capacity(values.len());
    for value in values {
        let Value::String(key) = value else {
            return failure();
        };
        if !valid_key(&key) || !seen.insert(key.clone()) {
            return failure();
        }
        keys.push(key);
    }
    StateLoad::Ok(DisabledKeys(keys))
}
