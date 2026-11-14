/// Positive rate and capacity. Invalid floating point/negative charges cannot be supplied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rate {
    per_sec: u32,
    burst: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidRate;
impl std::fmt::Display for InvalidRate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("rate and burst must be positive")
    }
}
impl std::error::Error for InvalidRate {}
impl Rate {
    pub fn new(per_sec: u32, burst: u32) -> Result<Self, InvalidRate> {
        if per_sec == 0 || burst == 0 {
            return Err(InvalidRate);
        }
        Ok(Self { per_sec, burst })
    }
    pub(super) const fn constant(per_sec: u32, burst: u32) -> Self {
        assert!(per_sec > 0 && burst > 0);
        Self { per_sec, burst }
    }
    pub const fn per_sec(self) -> u32 {
        self.per_sec
    }
    pub const fn burst(self) -> u32 {
        self.burst
    }
}
#[derive(Debug)]
struct Balance {
    rate: Rate,
    tokens: f64,
    last: Option<u64>,
}
impl Balance {
    fn new(rate: Rate) -> Self {
        Self {
            rate,
            tokens: f64::from(rate.burst),
            last: None,
        }
    }
    fn refill(&mut self, now: u64) {
        if let Some(last) = self.last
            && now > last
        {
            self.tokens = (self.tokens
                + ((now - last) as f64 / 1000.0) * f64::from(self.rate.per_sec))
            .min(f64::from(self.rate.burst));
        }
        if self.last.is_none_or(|last| now > last) {
            self.last = Some(now);
        }
    }
}
/// Caller supplies elapsed milliseconds. Clock rollback never refills the balance.
#[derive(Debug)]
pub struct TokenBucket(Balance);
impl TokenBucket {
    pub fn new(rate: Rate) -> Self {
        Self(Balance::new(rate))
    }
    pub fn take(&mut self, now_ms: u64, n: u32) -> bool {
        self.0.refill(now_ms);
        let n = f64::from(n);
        if n > self.0.tokens {
            return false;
        }
        self.0.tokens -= n;
        true
    }
    pub fn refund(&mut self, n: u32) {
        self.0.tokens = (self.0.tokens + f64::from(n)).min(f64::from(self.0.rate.burst));
    }
}
/// Accounts already received bytes even when this makes the balance negative.
#[derive(Debug)]
pub struct DebtBucket(Balance);
impl DebtBucket {
    pub fn new(rate: Rate) -> Self {
        Self(Balance::new(rate))
    }
    /// Milliseconds to wait, rounded up. Conversion saturates instead of wrapping.
    pub fn consume(&mut self, now_ms: u64, n: u32) -> u64 {
        self.0.refill(now_ms);
        self.0.tokens -= f64::from(n);
        if self.0.tokens < 0.0 {
            (-self.0.tokens / f64::from(self.0.rate.per_sec) * 1000.0).ceil() as u64
        } else {
            0
        }
    }
}
