//! Shared command and result values for fixed-project execution.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fmt, time::Duration};

pub const COMMAND_BYTES: usize = 16 * 1024;
pub const OUTPUT_BYTES: usize = 64 * 1024;
pub const MAX_TIMEOUT: Duration = Duration::from_secs(300);
pub const START_BYTES: usize = 112 * 1024;
pub const REPLY_BYTES: usize = 800 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
}

type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, PartialEq, Eq)]
pub struct CommandText(Box<str>);

impl CommandText {
    pub fn new(text: Box<str>) -> Result<Self> {
        if text.len() > COMMAND_BYTES {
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

impl fmt::Debug for CommandText {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str("CommandText([redacted])")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeout(Duration);

impl Timeout {
    pub fn from_millis(milliseconds: u64) -> Result<Self> {
        let value = Duration::from_millis(milliseconds);
        if value.is_zero() || value > MAX_TIMEOUT {
            return Err(Error::Invalid);
        }
        Ok(Self(value))
    }

    pub fn duration(self) -> Duration {
        self.0
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum State {
    Accepted,
    Exited { code: u8, output: Output },
    Signalled { signal: u8, output: Output },
    Cancelled { output: Output },
    TimedOut { output: Output },
    StartFailed,
    CaptureFailed,
    CleanupFailed,
    ResultExpired,
}

impl State {
    pub fn from_value(value: Value) -> Result<Self> {
        let fields = value.as_object().ok_or(Error::Invalid)?.len();
        let result: State = serde_json::from_value(value).map_err(|_| Error::Invalid)?;
        if fields != result.fields() {
            return Err(Error::Invalid);
        }
        result.validate()?;
        Ok(result)
    }

    pub fn to_value(&self) -> Result<Value> {
        self.validate()?;
        serde_json::to_value(self).map_err(|_| Error::Invalid)
    }

    fn fields(&self) -> usize {
        match self {
            Self::Exited { .. } | Self::Signalled { .. } => 3,
            Self::Cancelled { .. } | Self::TimedOut { .. } => 2,
            _ => 1,
        }
    }

    fn validate(&self) -> Result<()> {
        let output = match self {
            Self::Signalled { signal, .. } if !(1..=64).contains(signal) => {
                return Err(Error::Invalid);
            }
            Self::Exited { output, .. }
            | Self::Signalled { output, .. }
            | Self::Cancelled { output }
            | Self::TimedOut { output } => output,
            _ => return Ok(()),
        };
        for text in [&output.stdout, &output.stderr] {
            // A replacement character can come from one invalid source byte.
            // All other characters require their full UTF-8 width.
            let source_minimum: usize = text
                .chars()
                .map(|ch| {
                    if ch == char::REPLACEMENT_CHARACTER {
                        1
                    } else {
                        ch.len_utf8()
                    }
                })
                .sum();
            if source_minimum > OUTPUT_BYTES {
                return Err(Error::Limit);
            }
        }
        Ok(())
    }
}
