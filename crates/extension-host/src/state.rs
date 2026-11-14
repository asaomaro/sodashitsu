//! Ordered disabled keys. Corrupt reads fail closed; store writes may explicitly
//! rebuild corrupt data, but must never overwrite unreadable state.
use crate::config::fields::Fields;
use sodashitsu_protocol::raw_json::{Kind, Utf16String, parse_raw};
use std::fmt;
pub const FILE_BYTES: usize = 128 * 1024;
pub const KEYS_MAX: usize = 256;
#[derive(Clone, Default, PartialEq, Eq)]
pub struct DisabledKeys(Vec<Utf16String>);
impl fmt::Debug for DisabledKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DisabledKeys")
            .field("count", &self.0.len())
            .finish()
    }
}
impl DisabledKeys {
    pub fn iter(&self) -> impl Iterator<Item = &Utf16String> {
        self.0.iter()
    }
    pub fn contains(&self, key: &Utf16String) -> bool {
        self.0.contains(key)
    }
    pub fn to_json(&self) -> String {
        format!(
            "{{\"version\":1,\"disabled\":[{}]}}\n",
            self.0
                .iter()
                .map(Utf16String::to_json_string)
                .collect::<Vec<_>>()
                .join(",")
        )
    }
    pub fn plan_set(
        &self,
        key: &Utf16String,
        disabled: bool,
        known: &[Utf16String],
    ) -> Result<Self, StateError> {
        let length = char::decode_utf16(key.units().iter().copied()).count();
        if !(1..=160).contains(&length) {
            return Err(StateError::InvalidKey);
        }
        let mut set = self.0.clone();
        if disabled {
            if !set.contains(key) {
                set.push(key.clone());
            }
        } else {
            set.retain(|k| k != key);
        }
        let project = |key: &Utf16String| {
            key.units()
                .starts_with(&[112, 114, 111, 106, 101, 99, 116, 58])
        };
        set.retain(|k| known.contains(k) || project(k));
        let mut index = 0;
        while set.len() > KEYS_MAX && index < set.len() {
            if project(&set[index]) && !known.contains(&set[index]) {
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
            Self::Limit => "画面で無効にできる拡張は 256 件までです",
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
    let failure = |reason: &str| StateLoad::Fail(format!("extension-state.json: {reason}"));
    if text.len() > FILE_BYTES {
        return failure("大きすぎます");
    }
    let raw = match parse_raw(text) {
        Ok(r) => r,
        Err(_) => return failure("JSON として読めません"),
    };
    let keys = (|| {
        let f = Fields::new(raw)?;
        if f.has_unknown(&["version", "disabled"]) {
            return None;
        }
        let version = f.get("version")?;
        if version.kind() != Kind::Number || version.as_str().parse::<f64>().ok() != Some(1.0) {
            return None;
        }
        let array = f.get("disabled")?;
        if array.kind() != Kind::Array {
            return None;
        }
        let mut values = Vec::new();
        array.visit_array_values(|v| values.push(v)).ok()?;
        if values.len() > KEYS_MAX {
            return None;
        }
        let mut keys = Vec::new();
        for raw in values {
            let key = raw.string_utf16(320).ok()?;
            let count = char::decode_utf16(key.units().iter().copied()).count();
            if !(1..=160).contains(&count) {
                return None;
            }
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        Some(DisabledKeys(keys))
    })();
    match keys {
        Some(keys) => StateLoad::Ok(keys),
        None => failure("形が正しくありません"),
    }
}
