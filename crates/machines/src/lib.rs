//! Native machine data and finite transport rules. No authentication or OS authority.
#![forbid(unsafe_code)]
mod codec;
pub mod control;
pub mod flow;
mod token;
pub mod wire;
pub use token::ResumeToken;
pub mod limits;
mod operations;
mod profile;
mod registry;
pub use operations::{
    Admission, Book, Change, ChangeRequest, Failure, OperationRef, Record, SaveEffect, Status,
};
pub use profile::{Profile, RemoteDirectory, Target};
pub use registry::Catalog;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
    Changed,
    Conflict,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid machine data",
            Self::Limit => "machine budget exceeded",
            Self::Changed => "machine changed",
            Self::Conflict => "machine operation conflict",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
pub(crate) fn nonnil(id: Uuid) -> Result<Uuid> {
    if id.is_nil() {
        Err(Error::Invalid)
    } else {
        Ok(id)
    }
}
pub(crate) fn id(value: &str) -> Result<Uuid> {
    let id = nonnil(Uuid::parse_str(value).map_err(|_| Error::Invalid)?)?;
    if value != id.hyphenated().to_string() {
        return Err(Error::Invalid);
    }
    Ok(id)
}
