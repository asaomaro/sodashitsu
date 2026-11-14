//! Shared monotonic clock and byte pacing. Locks are never held across await.
use crate::flow::{
    DebtBucket, INPUT_BYTE_RATE, MIN_CHUNK_CHARGE, REQUEST_RATE, Rate, STDERR_BYTE_RATE,
    TOTAL_INPUT_BYTE_RATE, TokenBucket,
};
use std::sync::{Arc, Mutex};
use tokio::time::{Duration, Instant};
struct Shared {
    epoch: Instant,
    bucket: Mutex<DebtBucket>,
}
#[derive(Clone)]
pub struct SharedInput(Arc<Shared>);
impl Default for SharedInput {
    fn default() -> Self {
        Self::new()
    }
}
impl SharedInput {
    pub fn new() -> Self {
        Self::with_rate(TOTAL_INPUT_BYTE_RATE)
    }
    pub fn with_rate(rate: Rate) -> Self {
        Self(Arc::new(Shared {
            epoch: Instant::now(),
            bucket: Mutex::new(DebtBucket::new(rate)),
        }))
    }
    fn consume(&self, n: u32) -> u64 {
        let mut bucket = self.0.bucket.lock().unwrap_or_else(|p| p.into_inner());
        bucket.consume(millis(self.0.epoch.elapsed()), n)
    }
}
#[derive(Clone)]
pub struct ReadLimits {
    stdout: Rate,
    stderr: Rate,
    requests: Rate,
    total: SharedInput,
}
impl ReadLimits {
    pub fn standard(total: SharedInput) -> Self {
        Self::new(INPUT_BYTE_RATE, STDERR_BYTE_RATE, REQUEST_RATE, total)
    }
    /// Explicit tuning. A production host must choose standard limits and share
    /// one SharedInput across all its runs; this primitive does not enforce policy.
    pub fn new(stdout: Rate, stderr: Rate, requests: Rate, total: SharedInput) -> Self {
        Self {
            stdout,
            stderr,
            requests,
            total,
        }
    }
    pub(super) fn stdout(&self) -> BytePacer {
        BytePacer::new(self.stdout, self.total.0.epoch, Some(self.total.clone()))
    }
    pub(super) fn stderr(&self) -> BytePacer {
        BytePacer::new(self.stderr, self.total.0.epoch, None)
    }
    pub(super) fn lines(&self) -> LinePacer {
        LinePacer {
            epoch: self.total.0.epoch,
            bucket: TokenBucket::new(self.requests),
            retry_ms: 1000u64.div_ceil(u64::from(self.requests.per_sec())),
        }
    }
}
fn millis(duration: Duration) -> u64 {
    duration.as_millis().min(u128::from(u64::MAX)) as u64
}
pub(super) struct BytePacer {
    epoch: Instant,
    bucket: DebtBucket,
    total: Option<SharedInput>,
    charged_at: Instant,
    wait_ms: u64,
}
impl BytePacer {
    fn new(rate: Rate, epoch: Instant, total: Option<SharedInput>) -> Self {
        Self {
            epoch,
            bucket: DebtBucket::new(rate),
            total,
            charged_at: Instant::now(),
            wait_ms: 0,
        }
    }
    pub fn charge(&mut self, bytes: usize) {
        let n = u32::try_from(bytes)
            .expect("bounded transport chunk")
            .max(MIN_CHUNK_CHARGE);
        self.charged_at = Instant::now();
        self.wait_ms = self
            .bucket
            .consume(millis(self.epoch.elapsed()), n)
            .max(self.total.as_ref().map_or(0, |t| t.consume(n)));
    }
    /// Cap each timer at 60 s and re-evaluate, avoiding huge deadline additions.
    pub fn remaining(&self) -> Duration {
        Duration::from_millis(
            self.wait_ms
                .saturating_sub(millis(self.charged_at.elapsed()))
                .min(60_000),
        )
    }
}
pub(super) struct LinePacer {
    epoch: Instant,
    bucket: TokenBucket,
    retry_ms: u64,
}
impl LinePacer {
    pub fn take(&mut self) -> bool {
        self.bucket.take(millis(self.epoch.elapsed()), 1)
    }
    pub fn retry(&self) -> Duration {
        Duration::from_millis(self.retry_ms)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn rate(n: u32) -> Rate {
        Rate::new(n, n).unwrap()
    }
    #[tokio::test(start_paused = true)]
    async fn shared_epoch_total_and_processing_time() {
        let total = SharedInput::with_rate(rate(1024));
        let limits = ReadLimits::new(rate(4096), rate(4096), rate(1), total.clone());
        let mut a = limits.stdout();
        let mut b = limits.stdout();
        a.charge(1);
        assert!(a.remaining().is_zero());
        tokio::time::advance(Duration::from_millis(250)).await;
        b.charge(1);
        assert_eq!(b.remaining(), Duration::from_millis(750));
        tokio::time::advance(Duration::from_millis(500)).await;
        assert_eq!(b.remaining(), Duration::from_millis(250));
        tokio::time::advance(Duration::from_millis(250)).await;
        assert!(b.remaining().is_zero());
        let mut stderr = limits.stderr();
        stderr.charge(1);
        assert!(stderr.remaining().is_zero());
        a.charge(1);
        assert_eq!(a.remaining(), Duration::from_millis(1000));
    }
    #[tokio::test(start_paused = true)]
    async fn minimum_charge_stderr_and_line_refill() {
        let limits = ReadLimits::new(rate(1024), rate(1024), rate(1), SharedInput::new());
        let mut p = limits.stderr();
        p.charge(1);
        p.charge(1);
        assert_eq!(p.remaining(), Duration::from_secs(1));
        let mut line = limits.lines();
        assert!(line.take());
        assert!(!line.take());
        assert_eq!(line.retry(), Duration::from_secs(1));
        tokio::time::advance(Duration::from_secs(1)).await;
        assert!(line.take());
        assert!(p.remaining().is_zero());
    }
}
