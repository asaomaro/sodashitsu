//! Readonly inspection candidates. Neither metadata nor IDs grant execution.
mod codec;
mod contract;
pub mod limits;
pub mod metadata;
pub use contract::*;
pub use sodashitsu_workspace_files::{Error, Expiry, FilePath, Id, Result, Text, Version};
