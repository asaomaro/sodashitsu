//! Current task values. Preparing instructions never authorizes a process.
mod codec;
pub mod extension_operator;
mod file;
mod io;
mod kind;
pub mod limits;
pub mod machine_launch;
pub mod machine_operator;
pub mod operator;
mod status;
mod values;
#[cfg(target_os = "linux")]
pub use file::MachineMcp;
pub use file::{InitialLaunch, Prepared};
pub use io::{IoOwner, Resources};
pub use kind::{Kind, Kinds};
pub use sodashitsu_artifacts::Cancellation;
pub use sodashitsu_artifacts::{Id, RelativePath};
pub use status::{ErrorCode, SaveEffect, State, Status, StatusInput};
pub use values::{Prepare, Target, TaskRef};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
    Unsupported,
    Changed,
    Unavailable,
    Io,
    Busy,
    Cancelled,
    Closed,
    Internal,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid task value",
            Self::Limit => "task budget exceeded",
            Self::Unsupported => "task backend unavailable",
            Self::Changed => "task input changed",
            Self::Unavailable => "task kind unavailable",
            Self::Io => "task IO failed",
            Self::Busy => "task IO busy",
            Self::Cancelled => "task operation cancelled",
            Self::Closed => "task owner closed",
            Self::Internal => "task worker failed",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
pub(crate) fn artifact(error: sodashitsu_artifacts::Error) -> Error {
    use sodashitsu_artifacts::Error as E;
    match error {
        E::Limit => Error::Limit,
        E::Invalid => Error::Invalid,
        E::Changed => Error::Changed,
        E::Unsupported => Error::Unsupported,
        E::Io => Error::Io,
        E::Busy => Error::Busy,
        E::Cancelled => Error::Cancelled,
        E::Closed => Error::Closed,
        E::Entropy | E::Internal => Error::Internal,
    }
}
