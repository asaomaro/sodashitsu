use super::{Error, ErrorKind, NormalizedJson, Result, budget::Budget};
pub(super) struct Output {
    text: String,
}
impl Output {
    pub fn new() -> Self {
        Self {
            text: String::new(),
        }
    }
    pub fn push(&mut self, text: &str, budget: &mut Budget) -> Result<()> {
        let needed = self
            .text
            .len()
            .checked_add(text.len())
            .ok_or(Error(ErrorKind::OutputLimit))?;
        if needed > budget.limits.output_bytes {
            return Err(Error(ErrorKind::OutputLimit));
        }
        budget.charge(text.len())?;
        if needed > self.text.capacity() {
            let target = needed
                .max(self.text.capacity().saturating_mul(2))
                .max(32)
                .min(budget.limits.output_bytes);
            self.text
                .try_reserve_exact(target - self.text.len())
                .map_err(|_| Error(ErrorKind::Allocation))?;
            if self.text.capacity() > budget.limits.output_bytes {
                return Err(Error(ErrorKind::OutputLimit));
            }
        }
        self.text.push_str(text);
        Ok(())
    }
    pub fn finish(self, mut budget: Budget) -> NormalizedJson {
        budget.stats.output_bytes = self.text.len();
        NormalizedJson {
            text: self.text.into_boxed_str(),
            stats: budget.stats,
        }
    }
}
