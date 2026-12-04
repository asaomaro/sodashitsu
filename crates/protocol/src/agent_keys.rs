//! Bounded named-key input for one currently observed agent.
use crate::pane_invocation::parse_id;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

pub const METHOD: &str = "agent_send_keys";
pub const REQUEST_BYTES: usize = 16 * 1024;
pub const REPLY_BYTES: usize = 1024;
pub const MAX_KEYS: usize = 256;
const MAX_INPUT_BYTES: usize = MAX_KEYS * 8;
const ESC: u8 = 0x1b;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct Target {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub agent_id: Uuid,
}

impl Target {
    pub fn new(workspace_id: Uuid, pane_id: Uuid, run_id: Uuid, agent_id: Uuid) -> Option<Self> {
        let ids = [workspace_id, pane_id, run_id, agent_id];
        if ids
            .iter()
            .enumerate()
            .any(|(index, id)| id.is_nil() || ids[..index].contains(id))
        {
            return None;
        }
        Some(Self {
            workspace_id,
            pane_id,
            run_id,
            agent_id,
        })
    }

    pub(crate) fn read(fields: &Map<String, Value>) -> Option<Self> {
        let id = |name| fields.get(name).and_then(Value::as_str).and_then(parse_id);
        Self::new(
            id("workspace_id")?,
            id("pane_id")?,
            id("run_id")?,
            id("agent_id")?,
        )
    }

    pub fn parameters(self, keys: &[String]) -> Value {
        json!({
            "workspace_id":self.workspace_id,
            "pane_id":self.pane_id,
            "run_id":self.run_id,
            "agent_id":self.agent_id,
            "keys":keys,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Invalid {
    Shape,
    Count,
    Key(usize),
}

#[derive(Debug, Eq, PartialEq)]
pub struct Request {
    pub target: Target,
    pub keys: KeySequence,
}

impl Request {
    /// The management envelope already bounds and parses the JSON.
    pub fn parse(value: &Value) -> Result<Self, Invalid> {
        let fields = value
            .as_object()
            .filter(|fields| fields.len() == 5)
            .ok_or(Invalid::Shape)?;
        let target = Target::read(fields).ok_or(Invalid::Shape)?;
        let keys = fields
            .get("keys")
            .and_then(Value::as_array)
            .ok_or(Invalid::Shape)?;
        let keys = KeySequence::from_names(keys.len(), keys.iter().map(Value::as_str))?;
        Ok(Self { target, keys })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case", deny_unknown_fields)]
pub enum Outcome {
    Written { bytes: usize },
    Partial { bytes: usize },
    Unwritten,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct Reply {
    pub target: Target,
    pub write: Outcome,
}

impl Reply {
    pub fn outcome(value: &Value, expected: Target, bytes: usize) -> Option<Outcome> {
        if !(1..=MAX_INPUT_BYTES).contains(&bytes) {
            return None;
        }
        let fields = value.as_object().filter(|fields| fields.len() == 2)?;
        let target = fields
            .get("target")?
            .as_object()
            .filter(|target| target.len() == 4)?;
        if Target::read(target)? != expected {
            return None;
        }
        let write = fields.get("write")?;
        let outcome = Outcome::deserialize(write).ok()?;
        let has_count = matches!(outcome, Outcome::Written { .. } | Outcome::Partial { .. });
        if write.as_object()?.len() != 1 + usize::from(has_count) {
            return None;
        }
        match outcome {
            Outcome::Written { bytes: actual } if actual != bytes => None,
            Outcome::Partial { bytes: actual } if actual == 0 || actual >= bytes => None,
            _ => Some(outcome),
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct KeySequence {
    standard: Vec<u8>,
    application: Vec<u8>,
}

impl KeySequence {
    pub fn parse(names: &[impl AsRef<str>]) -> Result<Self, Invalid> {
        Self::from_names(names.len(), names.iter().map(|name| Some(name.as_ref())))
    }

    fn from_names<'a>(
        count: usize,
        names: impl Iterator<Item = Option<&'a str>>,
    ) -> Result<Self, Invalid> {
        if !(1..=MAX_KEYS).contains(&count) {
            return Err(Invalid::Count);
        }
        let mut standard = Vec::with_capacity(count);
        let mut application = Vec::with_capacity(count);
        for (index, name) in names.enumerate() {
            let invalid = Invalid::Key(index);
            let key = name.and_then(KeySpec::parse).ok_or(invalid)?;
            key.encode(false, &mut standard).ok_or(invalid)?;
            key.encode(true, &mut application).ok_or(invalid)?;
        }
        Ok(Self {
            standard,
            application,
        })
    }

    pub fn bytes(&self, application_cursor: bool) -> &[u8] {
        if application_cursor {
            &self.application
        } else {
            &self.standard
        }
    }
}

#[derive(Clone, Copy)]
enum Key {
    Character(char),
    Arrow(u8),
    Function(u8),
    Enter,
    Escape,
    Backspace,
    Tab,
}

impl Key {
    fn parse(name: &str) -> Option<Self> {
        let normalized = name.to_lowercase();
        Some(match normalized.as_str() {
            "enter" | "return" => Self::Enter,
            "esc" | "escape" => Self::Escape,
            "backspace" | "bs" => Self::Backspace,
            "tab" => Self::Tab,
            "up" => Self::Arrow(b'A'),
            "down" => Self::Arrow(b'B'),
            "right" => Self::Arrow(b'C'),
            "left" => Self::Arrow(b'D'),
            "space" => Self::Character(' '),
            "minus" => Self::Character('-'),
            "comma" => Self::Character(','),
            "period" => Self::Character('.'),
            "slash" => Self::Character('/'),
            "backslash" => Self::Character('\\'),
            "quote" => Self::Character('\''),
            "double_quote" | "double-quote" => Self::Character('"'),
            "semicolon" => Self::Character(';'),
            "colon" => Self::Character(':'),
            "percent" => Self::Character('%'),
            "ampersand" => Self::Character('&'),
            "backtick" => Self::Character('\x60'),
            "plus" => Self::Character('+'),
            _ => match normalized.as_bytes() {
                [b'f', number @ b'1'..=b'9'] => Self::Function(number - b'0'),
                [b'f', b'1', number @ b'0'..=b'2'] => Self::Function(10 + number - b'0'),
                _ => {
                    let mut characters = name.chars();
                    let value = characters.next()?;
                    if characters.next().is_some() {
                        return None;
                    }
                    Self::Character(value)
                }
            },
        })
    }
}

#[derive(Clone, Copy)]
struct KeySpec {
    key: Key,
    shift: bool,
    alt: bool,
    ctrl: bool,
}

fn trim(name: &str) -> &str {
    // ECMAScript's String.trim omits NEL and includes the byte-order mark.
    name.trim_matches(|value: char| {
        value == '\u{feff}' || (value != '\u{85}' && value.is_whitespace())
    })
}

impl KeySpec {
    fn parse(name: &str) -> Option<Self> {
        let name = match trim(name) {
            "C-c" | "c-c" => "ctrl+c",
            "+" => "plus",
            other => other,
        };
        let mut key = None;
        let (mut shift, mut alt, mut ctrl) = (false, false, false);
        for part in name.split('+').map(trim) {
            match part.to_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "alt" | "option" | "meta" => alt = true,
                "shift" => shift = true,
                _ if key.is_none() => key = Some(Key::parse(part)?),
                _ => return None,
            }
        }
        let mut key = key?;
        if let Key::Character(value) = key
            && value.is_ascii_uppercase()
        {
            shift = true;
            key = Key::Character(value.to_ascii_lowercase());
        }
        Some(Self {
            key,
            shift,
            alt,
            ctrl,
        })
    }

    fn encode(self, application_cursor: bool, bytes: &mut Vec<u8>) -> Option<()> {
        let modifier = 1 + u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.ctrl);
        match self.key {
            Key::Arrow(last) => {
                if modifier > 1 {
                    bytes.extend([ESC, b'[', b'1', b';', b'0' + modifier, last]);
                } else {
                    bytes.extend([ESC, if application_cursor { b'O' } else { b'[' }, last]);
                }
            }
            Key::Function(number @ 1..=4) => {
                let last = b'P' + number - 1;
                if modifier > 1 {
                    bytes.extend([ESC, b'[', b'1', b';', b'0' + modifier, last]);
                } else {
                    bytes.extend([ESC, b'O', last]);
                }
            }
            Key::Function(number) => {
                let code = [15, 17, 18, 19, 20, 21, 23, 24][usize::from(number - 5)];
                bytes.extend([ESC, b'[', b'0' + code / 10, b'0' + code % 10]);
                if modifier > 1 {
                    bytes.extend([b';', b'0' + modifier]);
                }
                bytes.push(b'~');
            }
            Key::Enter | Key::Escape | Key::Backspace => {
                if self.ctrl || self.shift {
                    return None;
                }
                let value = match self.key {
                    Key::Enter => b'\r',
                    Key::Escape => ESC,
                    _ => 0x7f,
                };
                self.alt_prefix(bytes);
                bytes.push(value);
            }
            Key::Tab => {
                if self.ctrl || self.shift && self.alt {
                    return None;
                }
                if self.shift {
                    bytes.extend([ESC, b'[', b'Z']);
                } else {
                    self.alt_prefix(bytes);
                    bytes.push(b'\t');
                }
            }
            Key::Character(value) => {
                self.alt_prefix(bytes);
                if self.ctrl {
                    bytes.push(match value {
                        ' ' => 0,
                        '?' => 0x7f,
                        'a'..='z' | '@' | '['..='_' => value as u8 & 0x1f,
                        _ => return None,
                    });
                } else {
                    let value = if self.shift {
                        value.to_ascii_uppercase()
                    } else {
                        value
                    };
                    bytes.extend_from_slice(value.encode_utf8(&mut [0; 4]).as_bytes());
                }
            }
        }
        Some(())
    }

    fn alt_prefix(self, bytes: &mut Vec<u8>) {
        if self.alt {
            bytes.push(ESC);
        }
    }
}

#[cfg(test)]
mod tests;
