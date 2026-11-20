//! Readonly inspection candidates. Neither metadata nor IDs grant execution.
mod catalogue;
mod codec;
mod contract;
mod io;
pub mod limits;
pub mod metadata;
mod read;
mod sources;
pub use catalogue::{Catalogue, inspect, inspect_fixed};
pub use contract::*;
pub use read::read;
pub use sodashitsu_workspace_files::{Error, Expiry, FilePath, Id, Result, Text, Version};
pub use sources::TrustedSources;
