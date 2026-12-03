//! Bounded current display values. This crate performs no process or file IO.
pub mod limits;
mod model;
mod rate;
mod types;
mod wire;
pub use model::{
    Closed, ClosedReason, Metadata, Model, Now, Owner, OwnerInfo, PreparedAction, PreparedSend,
    Scope, Snapshot, Usage,
};
pub use rate::ActionRate;
pub use types::{
    Action, ActionName, Content, Data, Dock, Edge, Format, Id, Kind, Name, Target, Title,
};
pub use wire::{Close, Command, Send, Set};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
    Unsupported,
    Entropy,
    NotFound,
    Conflict,
    ScriptDisabled,
    RateLimited,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid display input",
            Self::Limit => "display budget exceeded",
            Self::Unsupported => "unsupported display operation",
            Self::Entropy => "display identity generation failed",
            Self::NotFound => "display target not found",
            Self::Conflict => "display target conflicts with current state",
            Self::ScriptDisabled => "script display is disabled",
            Self::RateLimited => "display rate exceeded",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

fn json_error(error: sodashitsu_protocol::json::Error) -> Error {
    use sodashitsu_protocol::json::Error as E;
    match error {
        E::InvalidJson | E::DuplicateKey => Error::Invalid,
        E::InvalidLimits
        | E::InputLimit
        | E::OutputLimit
        | E::DepthLimit
        | E::NodeLimit
        | E::Allocation => Error::Limit,
    }
}
