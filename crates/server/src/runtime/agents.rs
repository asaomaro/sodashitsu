//! Actual readonly caller/Source/IO resources. HTTP/Hub wiring is a separate layer.
mod binding;
mod resources;
use crate::runtime::Error;
pub(in crate::runtime) use binding::{Context, Target};
pub(in crate::runtime) use resources::{Admission, Read, Resources, Work};
use std::time::Duration;
pub(super) const IO_TIMEOUT: Duration = Duration::from_secs(1);
pub(super) const MAX_ACTIVE: usize = 2;
pub(super) const STARTS_PER_SECOND: u32 = 8;
pub(super) const RUN_INTERVAL: Duration = Duration::from_millis(250);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime) enum Failure {
    Unauthorized,
    NotFound,
    Invalid,
    Changed,
    Busy,
    Cancelled,
    Internal,
}
pub(in crate::runtime) type Result<T> = std::result::Result<T, Failure>;
fn runtime(error: Error) -> Failure {
    match error {
        Error::Unauthorized => Failure::Unauthorized,
        Error::NotFound => Failure::NotFound,
        Error::Conflict => Failure::Changed,
        Error::Busy => Failure::Busy,
        Error::Closed => Failure::Cancelled,
        _ => Failure::Internal,
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
