//! Local current-package management. A reference is neither an approval nor a sandbox.
mod artifact;
mod checked_source;
mod store;
pub use artifact::verify_in;
pub use checked_source::{CheckedSource, Placement};
use sodashitsu_extension_host::store::StoreError;
pub use sodashitsu_extension_host::store::edit::ConfigLocation;
use sodashitsu_persist::{Error as IoError, Kind};
pub use store::{
    Accepted, Action, ArtifactMonitor, ArtifactReport, ArtifactState, ChangeReport, InstallReport,
    ListItem, ListReport, ListStatus, ManagedId, PackageMonitor, PackageResult, Store,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Format(crate::Error),
    Registration(StoreError),
    Persistence(IoError),
    Conflict,
    NotManaged,
    Integrity,
    Scope,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "package management rejected: {self:?}")
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
impl From<IoError> for Error {
    fn from(e: IoError) -> Self {
        Self::Persistence(e)
    }
}
impl From<StoreError> for Error {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::Persistence(e) => Self::Persistence(e),
            other => Self::Registration(other),
        }
    }
}
impl From<crate::Error> for Error {
    fn from(e: crate::Error) -> Self {
        Self::Format(e)
    }
}
pub(crate) fn lift<T>(value: Result<T>) -> sodashitsu_persist::Result<Result<T>> {
    match value {
        Err(Error::Persistence(e)) => Err(e),
        other => Ok(other),
    }
}
pub(crate) fn interrupted(error: &Error) -> bool {
    matches!(error,Error::Persistence(e) if matches!(e.kind,Kind::Cancelled|Kind::TimedOut|Kind::Finished|Kind::WorkerLost|Kind::WorkerPanic|Kind::OperationMismatch|Kind::Unsupported))
}
