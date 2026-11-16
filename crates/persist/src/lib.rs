//! Bounded persistence primitives. Domain schemas and authorization stay in
//! callers; optional runtime/IO features do not change the std-only default.
pub mod error;
#[cfg(feature = "runtime")]
pub mod operation;
pub use error::{Error, Kind, Stage, TargetEffect};
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(feature = "io")]
mod artifact;
#[cfg(feature = "io")]
pub mod atomic;
#[cfg(feature = "io")]
pub mod file;
#[cfg(feature = "io")]
pub mod lock;
