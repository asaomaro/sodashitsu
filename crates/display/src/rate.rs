use crate::{
    Error, Now, Result,
    limits::{self, Rate},
};

// 1 tokenを1000単位として整数演算する。経過時間の積はu128に収まる。
#[derive(Clone, Copy, Debug)]
struct Bucket {
    tokens: u128,
    last_ms: u64,
    rate: Rate,
}
impl Bucket {
    fn new(rate: Rate) -> Self {
        Self {
            tokens: u128::from(rate.burst) * 1000,
            last_ms: 0,
            rate,
        }
    }
    fn take(&mut self, cost: u64, now: Now) -> Result<()> {
        let elapsed = now
            .monotonic_ms()
            .checked_sub(self.last_ms)
            .ok_or(Error::Invalid)?;
        let tokens = (self.tokens + u128::from(elapsed) * u128::from(self.rate.per_second))
            .min(u128::from(self.rate.burst) * 1000);
        let cost = u128::from(cost) * 1000;
        if tokens < cost {
            return Err(Error::RateLimited);
        }
        self.tokens = tokens - cost;
        self.last_ms = now.monotonic_ms();
        Ok(())
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct RunRates {
    sets: Bucket,
    bytes: Bucket,
    sends: Bucket,
}
impl RunRates {
    pub(crate) fn new() -> Self {
        Self {
            sets: Bucket::new(limits::SET_RATE),
            bytes: Bucket::new(limits::SET_BYTE_RATE),
            sends: Bucket::new(limits::SEND_RATE),
        }
    }
    pub(crate) fn set(&mut self, bytes: usize, now: Now) -> Result<()> {
        let mut next = *self;
        next.sets.take(1, now)?;
        next.bytes
            .take(u64::try_from(bytes).map_err(|_| Error::Limit)?, now)?;
        *self = next;
        Ok(())
    }
    pub(crate) fn send(&mut self, now: Now) -> Result<()> {
        self.sends.take(1, now)
    }
}

/// 接続leaseが所有する一つのbucket。viewの再登録時には作り直さない。
#[derive(Debug)]
pub struct ActionRate(Bucket);
impl Default for ActionRate {
    fn default() -> Self {
        Self::new()
    }
}
impl ActionRate {
    pub fn new() -> Self {
        Self(Bucket::new(limits::ACTION_RATE))
    }
    pub fn admit(&mut self, now: Now) -> Result<()> {
        self.0.take(1, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn now(ms: u64) -> Now {
        Now::new(ms, 0).unwrap()
    }
    #[test]
    fn integer_refill_has_exact_boundary_and_no_overflow_or_clock_rewind() {
        let mut bucket = Bucket::new(limits::SET_RATE);
        for _ in 0..10 {
            bucket.take(1, now(0)).unwrap();
        }
        assert_eq!(bucket.take(1, now(99)), Err(Error::RateLimited));
        bucket.take(1, now(100)).unwrap();
        assert_eq!(bucket.take(1, now(99)), Err(Error::Invalid));
        bucket.take(1, now(u64::MAX)).unwrap();
        for _ in 1..10 {
            bucket.take(1, now(u64::MAX)).unwrap();
        }
        assert_eq!(bucket.take(1, now(u64::MAX)), Err(Error::RateLimited));
    }
    #[test]
    fn combined_debit_does_not_consume_set_tokens_on_byte_rejection() {
        let mut rates = RunRates::new();
        rates.set(limits::OWNER_BYTES, now(0)).unwrap();
        for _ in 0..10 {
            assert_eq!(rates.set(1, now(0)), Err(Error::RateLimited));
        }
        for _ in 1..10 {
            rates.set(0, now(0)).unwrap();
        }
        assert_eq!(rates.set(0, now(0)), Err(Error::RateLimited));
        rates.set(1, now(100)).unwrap();
    }
    #[test]
    fn action_bucket_lasts_until_its_connection_owner_drops_it() {
        let mut rate = ActionRate::new();
        for _ in 0..20 {
            rate.admit(now(0)).unwrap();
        }
        assert_eq!(rate.admit(now(49)), Err(Error::RateLimited));
        rate.admit(now(50)).unwrap();
        assert_eq!(rate.admit(now(50)), Err(Error::RateLimited));
        assert_eq!(rate.admit(now(49)), Err(Error::Invalid));
    }
}
