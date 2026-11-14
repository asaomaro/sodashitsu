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
    pub fn release(&mut self, bytes: usize) -> Result<()> {
        self.scratch = self
            .scratch
            .checked_sub(bytes)
            .ok_or(Error(ErrorKind::Internal))?;
        Ok(())
    }
}

/// Flat fallible storage. Capacity, not just length, is charged to scratch.
pub(super) struct Storage<T> {
    values: Vec<T>,
    bytes: usize,
}
impl<T> Storage<T> {
    pub fn new() -> Self {
        Self {
            values: Vec::new(),
            bytes: 0,
        }
    }
    pub fn push(&mut self, value: T, budget: &mut Budget) -> Result<()> {
        if self.values.len() == self.values.capacity() {
            let size = std::mem::size_of::<T>();
            if size == 0 {
                return Err(Error(ErrorKind::Internal));
            }
            let target = self.values.capacity().saturating_mul(2).max(4);
            let target_bytes = target
                .checked_mul(size)
                .ok_or(Error(ErrorKind::ScratchLimit))?;
            let extra = target_bytes
                .checked_sub(self.bytes)
                .ok_or(Error(ErrorKind::Internal))?;
            budget.reserve(extra)?;
            if self
                .values
                .try_reserve_exact(target - self.values.len())
                .is_err()
            {
                budget.release(extra)?;
                return Err(Error(ErrorKind::Allocation));
            }
            let actual = self
                .values
                .capacity()
                .checked_mul(size)
                .ok_or(Error(ErrorKind::ScratchLimit))?;
            if actual > target_bytes {
                budget.reserve(actual - target_bytes)?;
            } else {
                budget.release(target_bytes - actual)?;
            }
            self.bytes = actual;
        }
        self.values.push(value);
        Ok(())
    }
    pub fn pop(&mut self) -> Option<T> {
        self.values.pop()
    }
    pub fn len(&self) -> usize {
        self.values.len()
    }
    pub fn as_slice(&self) -> &[T] {
        &self.values
    }
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.values
    }
    pub fn truncate(&mut self, len: usize) {
        self.values.truncate(len);
    }
    pub fn discard(self, budget: &mut Budget) -> Result<()> {
        let bytes = self.bytes;
        drop(self);
        budget.release(bytes)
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
