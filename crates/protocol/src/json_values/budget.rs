use super::{Error, ErrorKind, Limits, Result, Stats};
pub(super) struct Budget {
    pub limits: Limits,
    pub stats: Stats,
    remaining: u64,
    scratch: usize,
}
impl Budget {
    pub fn new(limits: Limits) -> Result<Self> {
        limits.validate()?;
        Ok(Self {
            limits,
            stats: Stats::default(),
            remaining: limits.work_units,
            scratch: 0,
        })
    }
    pub fn charge(&mut self, units: usize) -> Result<()> {
        let units = u64::try_from(units).map_err(|_| Error(ErrorKind::WorkLimit))?;
        self.remaining = self
            .remaining
            .checked_sub(units)
            .ok_or(Error(ErrorKind::WorkLimit))?;
        self.stats.work_units = self.limits.work_units - self.remaining;
        Ok(())
    }
    #[allow(dead_code)] // The indexed walker in T2 uses these reservation capabilities.
    pub fn reserve(&mut self, bytes: usize) -> Result<()> {
        let next = self
            .scratch
            .checked_add(bytes)
            .ok_or(Error(ErrorKind::ScratchLimit))?;
        if next > self.limits.scratch_bytes {
            return Err(Error(ErrorKind::ScratchLimit));
        }
        self.scratch = next;
        self.stats.peak_scratch_bytes = self.stats.peak_scratch_bytes.max(next);
        Ok(())
    }
    #[allow(dead_code)]
    pub fn release(&mut self, bytes: usize) -> Result<()> {
        self.scratch = self
            .scratch
            .checked_sub(bytes)
            .ok_or(Error(ErrorKind::Internal))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scratch_reservations_fail_before_increment_and_release_preserves_peak() {
        let mut budget = Budget::new(Limits {
            scratch_bytes: 8,
            ..Limits::default()
        })
        .unwrap();
        budget.reserve(8).unwrap();
        assert_eq!(budget.reserve(1).unwrap_err().0, ErrorKind::ScratchLimit);
        assert_eq!(budget.scratch, 8);
        budget.release(8).unwrap();
        assert_eq!(budget.scratch, 0);
        assert_eq!(budget.stats.peak_scratch_bytes, 8);
        assert_eq!(budget.release(1).unwrap_err().0, ErrorKind::Internal);
        assert_eq!(
            budget.reserve(usize::MAX).unwrap_err().0,
            ErrorKind::ScratchLimit
        );
    }
}
