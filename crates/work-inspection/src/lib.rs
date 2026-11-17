//! Readonly inspection candidates. Neither metadata nor IDs grant execution.
mod catalogue;
mod codec;
mod contract;
mod io;
pub mod limits;
pub mod metadata;
mod sources;
pub use catalogue::{Catalogue, inspect};
pub use contract::*;
pub use sodashitsu_workspace_files::{Error, Expiry, FilePath, Id, Result, Text, Version};
pub use sources::TrustedSources;
