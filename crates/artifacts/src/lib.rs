//! Current artifact values. Parsing and opening a file never authorize publication.
mod file;
mod io;
pub mod limits;
mod request;
mod types;
pub use file::{Cancellation, SelectedFile};
pub use io::{IoOwner, Resources};
pub use request::{Close, Open};
pub use types::{Id, Kind, RelativePath, Stamp, Token};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
    Entropy,
    Unsupported,
    Changed,
    Io,
    Busy,
    Cancelled,
    Closed,
    Internal,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid artifact input",
            Self::Limit => "artifact budget exceeded",
            Self::Entropy => "artifact token generation failed",
            Self::Unsupported => "artifact backend unavailable",
            Self::Changed => "artifact changed; open again",
            Self::Io => "artifact IO failed",
            Self::Busy => "artifact IO busy",
            Self::Cancelled => "artifact operation cancelled",
            Self::Closed => "artifact owner closed",
            Self::Internal => "artifact worker failed",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
