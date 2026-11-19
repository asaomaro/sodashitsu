//! Schedule definitions and UTC time for native Sodashitsu.
mod definition;
pub use definition::{Action, Draft, Id, MAX_DRAFT_BYTES, Trigger, UtcMillis};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid schedule data",
            Self::Limit => "schedule limit exceeded",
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
