//! Current bounded app values. Parsing is not authorization; this crate has no IO.
mod commands;
pub mod limits;
mod types;
pub use commands::{AuthorResult, Definition, Register};
pub use types::{Id, OperationName};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
    Entropy,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid app input",
            Self::Limit => "app budget exceeded",
            Self::Entropy => "app identity generation failed",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

fn json_error(error: sodashitsu_protocol::json::Error) -> Error {
    use sodashitsu_protocol::json::Error as E;
    match error {
        E::InvalidJson | E::DuplicateKey => Error::Invalid,
        _ => Error::Limit,
    }
}
