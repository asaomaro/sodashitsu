pub const CATALOG_BYTES: usize = 64 * 1024;
pub const PROFILES: usize = 32;
pub const LABEL_BYTES: usize = 128;
pub const TARGET_BYTES: usize = 512;
pub const DIRECTORY_BYTES: usize = 4096;
pub const REQUEST_BYTES: usize = 8 * 1024;
pub const HEADER_BYTES: usize = 36;
pub const DATA_BYTES: usize = 16 * 1024;
pub const CONTROL_BYTES: usize = 4 * 1024;
pub const CHANNELS: usize = 16;
pub const CREDIT: usize = 64 * 1024;
pub const CONTROL_QUEUE: usize = 128;
pub const CONTROL_QUEUE_BYTES: usize = 512 * 1024;
pub const RECORDS: usize = 64;
pub const OWNER_RECORDS: usize = 8;
pub const RECEIPT_MS: u64 = 15 * 60 * 1000;
/// Bounded tombstones prevent channel UUID reuse during a physical link's lifetime.
/// Exhaustion requires closing that link, never dropping its UUID history in place.
pub const LIFETIME_CHANNELS: usize = 4096;
