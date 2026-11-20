//! Schedule definitions and UTC time for native Sodashitsu.
mod definition;
mod state;
pub use definition::{Action, Draft, Id, MAX_ACTION_BYTES, MAX_DRAFT_BYTES, Trigger, UtcMillis};
pub use state::{ACTIVE_LIMIT, MAX_DOCUMENT_BYTES};
pub use state::{Completion, Document, Job, ResultKind, Run, RunState, StartMode, Started};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
    NotFound,
    Conflict,
    Busy,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid schedule data",
            Self::Limit => "schedule limit exceeded",
            Self::NotFound => "schedule or run not found",
            Self::Conflict => "schedule state changed",
            Self::Busy => "schedule is running or capacity exhausted",
        })
    }
}

impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

fn json_failure(error: sodashitsu_protocol::json::Error) -> Error {
    use sodashitsu_protocol::json::Error as Json;
    match error {
        Json::InputLimit
        | Json::OutputLimit
        | Json::DepthLimit
        | Json::NodeLimit
        | Json::Allocation => Error::Limit,
        _ => Error::Invalid,
    }
}

fn bound_text_capacity(text: &mut String, maximum: usize) {
    if text.capacity() > maximum {
        *text = text.as_str().to_owned();
    }
}
