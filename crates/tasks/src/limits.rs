//! Task-specific budgets; artifact file limits do not authorize task input sizes.
pub const REQUEST_BYTES: usize = 16 * 1024;
// A response adds fields to an already accepted, JSON-escaped relative path.
pub const REPLY_BYTES: usize = 32 * 1024;
pub const REQUEST_DEPTH: usize = 4;
pub const REQUEST_NODES: usize = 128;
pub const FILE_BYTES: usize = 64 * 1024;
pub const PROMPT_PREFIX_BYTES: usize = 2 * 1024;
pub const RECORDS: usize = 64;
pub const RECORDS_PER_RUN: usize = 8;
pub const IO_ACTIVE: usize = 2;
pub const IO_QUEUE: usize = 8;
pub const IO_TIMEOUT_MS: u64 = 5_000;
pub const START_TIMEOUT_MS: u64 = 15_000;
pub const RECORD_TTL_MS: u64 = 900_000;
pub const PATH_ENTRIES: usize = 64;
pub const PATH_BYTES: usize = 64 * 1024;
pub const EXECUTABLE_BYTES: usize = 4096;
