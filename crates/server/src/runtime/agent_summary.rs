//! Bounded state for native conversation summaries.
mod executor;
mod jobs;
pub(super) use jobs::Service;
#[cfg(test)]
pub(super) use jobs::{Input, Mode, Plan, Point};
pub(super) mod record;
pub(super) mod sessions;
