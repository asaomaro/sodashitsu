//! Bounded observations. Screen evidence never grants input or proves model readiness.
#![forbid(unsafe_code)]
mod detect;
pub mod limits;
mod manifests;
mod model;
mod process;
mod screen;
mod tracker;
pub use detect::{detect, editable_composer, explicit_approval_choice};
pub use model::{Agent, Evidence, Kind, Reply, Request, State, Status};
pub use screen::Screen;
pub use tracker::{GraphState, Observation, Tracker};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
    Unavailable,
    Changed,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid agent observation",
            Self::Limit => "agent observation budget exceeded",
            Self::Unavailable => "agent observation unavailable",
            Self::Changed => "agent observation target changed",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod test_support;
