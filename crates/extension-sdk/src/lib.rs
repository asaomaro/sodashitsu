//! Current Rust extension SDK. Standard NDJSON; no old wire adapters.
pub mod artifact;
pub mod codec;
pub mod task;
pub use sodashitsu_apps::{AppCall, CallTarget};
mod runtime;
mod stdio;
pub use runtime::{CallOptions, Client, CloseReport, Options, Session};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    InvalidInput,
    Busy,
    Protocol,
    ObservationLimit,
    Truncated,
    ClosedBeforeSend,
    TimedOutBeforeSend,
    OutcomeUnknown,
    Transport,
    Unsupported,
    AlreadyClaimed,
    ShutdownIncomplete,
    Business,
    Internal,
}

/// Host error text is available explicitly, never through automatic diagnostics.
#[derive(Clone, PartialEq, Eq)]
pub struct ServiceError {
    code: String,
    message: String,
}
impl ServiceError {
    pub fn code(&self) -> &str {
        &self.code
    }
    pub fn message(&self) -> &str {
        &self.message
    }
}
impl fmt::Debug for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ServiceError([redacted])")
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Error {
    kind: ErrorKind,
    service: Option<ServiceError>,
}
impl Error {
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }
    pub fn service(&self) -> Option<&ServiceError> {
        self.service.as_ref()
    }
    pub(crate) fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            service: None,
        }
    }
    pub(crate) fn business(error: ServiceError) -> Self {
        Self {
            kind: ErrorKind::Business,
            service: Some(error),
        }
    }
}
impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SdkError")
            .field("kind", &self.kind)
            .finish()
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "extension SDK: {:?}", self.kind)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
