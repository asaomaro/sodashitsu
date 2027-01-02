use crate::{Now, Result};

/// Internal-app mode: display set/byte/send/action rate limiting is disabled (2027-01-02).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RunRates;

impl RunRates {
    pub(crate) fn new() -> Self {
        Self
    }
    pub(crate) fn set(&mut self, _bytes: usize, _now: Now) -> Result<()> {
        Ok(())
    }
    pub(crate) fn send(&mut self, _now: Now) -> Result<()> {
        Ok(())
    }
}

#[derive(Debug, Default)]
pub struct ActionRate;

impl ActionRate {
    pub fn new() -> Self {
        Self
    }
    pub fn admit(&mut self, _now: Now) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits;

    fn now(ms: u64) -> Now {
        Now::new(ms, 0).unwrap()
    }

    #[test]
    fn internal_display_rates_allow_burst_sets_and_actions() {
        let mut rates = RunRates::new();
        for _ in 0..100 {
            rates.set(limits::OWNER_BYTES, now(0)).unwrap();
            rates.send(now(0)).unwrap();
        }
        let mut action = ActionRate::new();
        for _ in 0..100 {
            action.admit(now(0)).unwrap();
        }
    }
}
