use super::{Error, Result, bound_text_capacity, json_failure};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{MapAccess, Visitor, value::MapAccessDeserializer},
};
use sodashitsu_protocol::{json, pane_invocation::parse_id};
use std::{fmt, marker::PhantomData, time::Duration};
use uuid::Uuid;

// The input may use six JSON bytes per escaped byte of an action.
pub const MAX_DRAFT_BYTES: usize = 112 * 1024;
const MAX_LABEL_CHARACTERS: usize = 100;
pub const MAX_ACTION_BYTES: usize = 16 * 1024;
const MAX_TIMEOUT_SECONDS: u32 = 86_400;
const MAX_INTERVAL_MINUTES: u32 = 525_600;
const MILLIS_PER_MINUTE: u64 = 60_000;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(try_from = "u64")]
pub struct UtcMillis(u64);

impl UtcMillis {
    pub const MAX: u64 = 253_402_300_799_999;

    pub fn new(value: u64) -> Result<Self> {
        if value <= Self::MAX {
            Ok(Self(value))
        } else {
            Err(Error::Invalid)
        }
    }

    pub fn value(self) -> u64 {
        self.0
    }
}

impl TryFrom<u64> for UtcMillis {
    type Error = Error;

    fn try_from(value: u64) -> Result<Self> {
        Self::new(value)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(try_from = "String")]
pub struct Id(Uuid);

impl Id {
    pub fn new(id: Uuid) -> Result<Self> {
        if id.is_nil() {
            return Err(Error::Invalid);
        }
        Ok(Self(id))
    }

    pub fn parse(raw: &str) -> Result<Self> {
        Self::new(parse_id(raw).ok_or(Error::Invalid)?)
    }

    pub fn uuid(self) -> Uuid {
        self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl TryFrom<String> for Id {
    type Error = Error;

    fn try_from(raw: String) -> Result<Self> {
        Self::parse(&raw)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Trigger {
    Once {
        at_ms: UtcMillis,
    },
    Interval {
        start_ms: UtcMillis,
        every_minutes: u32,
    },
}

impl Trigger {
    fn next(self, time: UtcMillis, inclusive: bool) -> Option<UtcMillis> {
        match self {
            Self::Once { at_ms } => inclusive.then_some(at_ms),
            Self::Interval {
                start_ms,
                every_minutes,
            } => {
                if time < start_ms {
                    return Some(start_ms);
                }
                let step = u64::from(every_minutes) * MILLIS_PER_MINUTE;
                let elapsed = time.0 - start_ms.0;
                let quotient = elapsed / step;
                let offset = if inclusive && elapsed % step == 0 {
                    quotient
                } else {
                    quotient + 1
                };
                UtcMillis::new(start_ms.0.checked_add(offset.checked_mul(step)?)?).ok()
            }
        }
    }
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Agent { pane_id: Id, text: String },
    Command { workspace_id: Id, command: String },
}

impl Action {
    pub fn input(&self) -> &str {
        match self {
            Self::Agent { text, .. } => text,
            Self::Command { command, .. } => command,
        }
    }
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct RawDraft {
    label: String,
    enabled: bool,
    #[serde(deserialize_with = "named")]
    trigger: Trigger,
    #[serde(deserialize_with = "named")]
    action: Action,
    timeout_seconds: u32,
}

#[derive(Clone, Serialize, PartialEq, Eq)]
#[serde(transparent)]
pub struct Draft(RawDraft);

impl Draft {
    pub fn new(
        label: String,
        enabled: bool,
        trigger: Trigger,
        action: Action,
        timeout_seconds: u32,
    ) -> Result<Self> {
        Self::validate(
            RawDraft {
                label,
                enabled,
                trigger,
                action,
                timeout_seconds,
            },
            true,
        )
    }

    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let limits = json::Limits {
            input_bytes: MAX_DRAFT_BYTES,
            output_bytes: MAX_DRAFT_BYTES,
            max_depth: 8,
            max_nodes: 32,
        };
        let value = json::parse(bytes, limits).map_err(json_failure)?;
        Self::from_value(value)
    }

    fn from_value(value: serde_json::Value) -> Result<Self> {
        if !value.is_object() {
            return Err(Error::Invalid);
        }
        let raw = serde_json::from_value(value).map_err(|_| Error::Invalid)?;
        Self::validate(raw, true)
    }

    fn validate(mut raw: RawDraft, normalize_input: bool) -> Result<Self> {
        if raw.label.chars().count() > MAX_LABEL_CHARACTERS
            || raw.action.input().len() > MAX_ACTION_BYTES
        {
            return Err(Error::Limit);
        }
        if raw.label.trim().is_empty()
            || raw.label.chars().any(char::is_control)
            || raw.action.input().trim().is_empty()
            || raw.action.input().contains('\0')
            || !(1..=MAX_TIMEOUT_SECONDS).contains(&raw.timeout_seconds)
            || matches!(raw.trigger, Trigger::Interval { every_minutes, .. }
                if !(1..=MAX_INTERVAL_MINUTES).contains(&every_minutes))
        {
            return Err(Error::Invalid);
        }
        bound_text_capacity(&mut raw.label, MAX_LABEL_CHARACTERS * 4);
        match &mut raw.action {
            Action::Agent { text, .. } => {
                if normalize_input {
                    strip_paste_markers(text)?;
                }
                if text.trim().is_empty()
                    || text.chars().any(|character| {
                        character.is_control() && !matches!(character, '\r' | '\n' | '\t')
                    })
                {
                    return Err(Error::Invalid);
                }
                bound_text_capacity(text, MAX_ACTION_BYTES);
            }
            Action::Command { command, .. } => bound_text_capacity(command, MAX_ACTION_BYTES),
        }
        Ok(Self(raw))
    }

    pub fn label(&self) -> &str {
        &self.0.label
    }

    pub fn enabled(&self) -> bool {
        self.0.enabled
    }

    pub fn trigger(&self) -> Trigger {
        self.0.trigger
    }

    pub fn action(&self) -> &Action {
        &self.0.action
    }

    pub fn timeout(&self) -> Duration {
        Duration::from_secs(u64::from(self.0.timeout_seconds))
    }

    pub fn initial_time(&self, now: UtcMillis) -> Option<UtcMillis> {
        self.0
            .enabled
            .then(|| self.0.trigger.next(now, true))
            .flatten()
    }

    pub fn following_time(&self, now: UtcMillis) -> Option<UtcMillis> {
        self.0
            .enabled
            .then(|| self.0.trigger.next(now, false))
            .flatten()
    }

    pub(super) fn disable(&mut self) {
        self.0.enabled = false;
    }
}

fn strip_paste_markers(text: &mut String) -> Result<()> {
    const BEGIN: &[u8] = b"\x1b[200~";
    const END: &[u8] = b"\x1b[201~";
    if text.as_bytes().contains(&0x1b) {
        // Removing a marker can complete an enclosing marker. A single stack
        // pass removes both, while preserving the surrounding UTF-8.
        let mut cleaned = Vec::with_capacity(text.len());
        for byte in text.bytes() {
            cleaned.push(byte);
            if cleaned.ends_with(BEGIN) || cleaned.ends_with(END) {
                cleaned.truncate(cleaned.len() - BEGIN.len());
            }
        }
        *text = String::from_utf8(cleaned).map_err(|_| Error::Invalid)?;
    }
    Ok(())
}

impl<'de> Deserialize<'de> for Draft {
    fn deserialize<D: Deserializer<'de>>(decoder: D) -> std::result::Result<Self, D::Error> {
        Self::validate(named(decoder)?, false).map_err(serde::de::Error::custom)
    }
}

fn named<'de, D, T>(decoder: D) -> std::result::Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Named<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Named<T> {
        type Value = T;

        fn expecting(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
            output.write_str("a schedule object")
        }

        fn visit_map<A: MapAccess<'de>>(self, entries: A) -> std::result::Result<T, A::Error> {
            T::deserialize(MapAccessDeserializer::new(entries))
        }
    }
    decoder.deserialize_map(Named(PhantomData))
}

#[cfg(test)]
mod tests;
