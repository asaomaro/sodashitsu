//! Pure host flow control. Does not authorize extensions or run an I/O pump.
mod outbox;
mod rate;
pub use outbox::{Delivery, Enqueued, InvalidLine, Outbox, Stats};
pub use rate::{DebtBucket, InvalidRate, Rate, TokenBucket};

pub const REQUEST_RATE: Rate = Rate::constant(50, 100);
pub const INPUT_BYTE_RATE: Rate = Rate::constant(2 * 1024 * 1024, 8 * 1024 * 1024);
pub const TOTAL_INPUT_BYTE_RATE: Rate = Rate::constant(8 * 1024 * 1024, 16 * 1024 * 1024);
pub const STDERR_BYTE_RATE: Rate = Rate::constant(256 * 1024, 1024 * 1024);
pub const MIN_CHUNK_CHARGE: u32 = 1024;
pub const PUMP_LINES: usize = 16;
pub const PUMP_MS: u64 = 8;
pub const BAD_LINES_MAX: usize = 20;
pub const OUT_QUEUE_LINES: usize = 512;
pub const OUT_QUEUE_BYTES: usize = 8 * 1024 * 1024;

#[cfg(feature = "controller")]
pub(crate) use outbox::TaggedOutbox;
