use super::{Result, budget::Budget};
use std::cmp::Ordering;
/// Fallible in-place heapsort. No panic/unordered comparator escape on budget exhaustion.
pub(super) fn sort<T>(
    values: &mut [T],
    budget: &mut Budget,
    mut compare: impl FnMut(&T, &T, &mut Budget) -> Result<Ordering>,
) -> Result<()> {
    fn sift<T>(
        values: &mut [T],
        mut root: usize,
        end: usize,
        budget: &mut Budget,
        compare: &mut impl FnMut(&T, &T, &mut Budget) -> Result<Ordering>,
    ) -> Result<()> {
        loop {
            let Some(mut child) = root
                .checked_mul(2)
                .and_then(|n| n.checked_add(1))
                .filter(|&n| n < end)
            else {
                return Ok(());
            };
            budget.charge(1)?;
            if child + 1 < end
                && compare(&values[child], &values[child + 1], budget)? == Ordering::Less
            {
                child += 1;
            }
            if compare(&values[root], &values[child], budget)? != Ordering::Less {
                return Ok(());
            }
            values.swap(root, child);
            root = child;
        }
    }
    for root in (0..values.len() / 2).rev() {
        sift(values, root, values.len(), budget, &mut compare)?;
    }
    for end in (1..values.len()).rev() {
        budget.charge(1)?;
        values.swap(0, end);
        sift(values, 0, end, budget, &mut compare)?;
    }
    Ok(())
}
