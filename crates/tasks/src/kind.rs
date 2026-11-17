use crate::{Error, Result, codec, limits};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::ffi::OsString;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Claude,
    Codex,
    Muse,
    Agy,
    Copilot,
}
impl Kind {
    pub const ALL: [Self; 5] = [
        Self::Claude,
        Self::Codex,
        Self::Muse,
        Self::Agy,
        Self::Copilot,
    ];
    pub fn parse(text: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.name() == text)
            .ok_or(Error::Invalid)
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Muse => "muse",
            Self::Agy => "agy",
            Self::Copilot => "copilot",
        }
    }
    /// Literal argv, never a shell command. The snapshot is the instruction source.
    pub fn initial_args(self, snapshot: &str) -> Result<Vec<OsString>> {
        if snapshot.len() > limits::FILE_BYTES {
            return Err(Error::Limit);
        }
        if snapshot.is_empty() || snapshot.contains('\0') {
            return Err(Error::Invalid);
        }
        let prefix = "Carry out the following task in this project. The instructions below are the checked file snapshot; do not reread the task file to obtain these instructions.\n\n";
        debug_assert!(prefix.len() <= limits::PROMPT_PREFIX_BYTES);
        let prompt = OsString::from(format!("{prefix}{snapshot}"));
        Ok(match self {
            Self::Agy => vec!["--prompt-interactive".into(), prompt],
            Self::Copilot => vec!["-i".into(), prompt],
            _ => vec![prompt],
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Availability {
    kind: Kind,
    available: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Kinds {
    kinds: [Availability; 5],
}
impl Kinds {
    pub fn new(available: [bool; 5]) -> Self {
        Self {
            kinds: std::array::from_fn(|i| Availability {
                kind: Kind::ALL[i],
                available: available[i],
            }),
        }
    }
    pub fn available(&self, kind: Kind) -> bool {
        self.kinds.iter().any(|v| v.kind == kind && v.available)
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(codec::parse(bytes)?)
    }
    /// Input must originate in a duplicate-rejecting parser.
    pub fn from_value(value: Value) -> Result<Self> {
        codec::keys(&value, &["kinds"])?;
        let values = value["kinds"].as_array().ok_or(Error::Invalid)?;
        if values.len() != 5 {
            return Err(Error::Invalid);
        }
        let mut available = [false; 5];
        for (i, value) in values.iter().enumerate() {
            codec::keys(value, &["kind", "available"])?;
            if codec::text(&value["kind"])? != Kind::ALL[i].name() {
                return Err(Error::Invalid);
            }
            available[i] = value["available"].as_bool().ok_or(Error::Invalid)?;
        }
        Ok(Self::new(available))
    }
}
