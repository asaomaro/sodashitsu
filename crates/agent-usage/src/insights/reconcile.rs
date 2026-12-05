use super::Counts;
use std::collections::VecDeque;
const MAX_SAFE: u64 = 9_007_199_254_740_991;
const MAX_PREFIX: usize = 8192;

/// One session's explicit-response prefix; backend streams sessions sequentially.
pub struct SessionAccumulator {
    floor: i64,
    first: Option<i64>,
    prefix: VecDeque<(i64, [u64; 4])>,
    sum: [u64; 4],
    lost: Option<(i64, [u64; 4])>,
    valid: bool,
}
impl SessionAccumulator {
    pub fn new(retained_from_ms: i64, first_observed_ms: Option<i64>) -> Self {
        Self {
            floor: retained_from_ms,
            first: first_observed_ms,
            prefix: VecDeque::new(),
            sum: [0; 4],
            lost: None,
            valid: true,
        }
    }
    pub fn push_response(&mut self, at_ms: i64, counts: Counts) -> bool {
        if self.prefix.back().is_some_and(|(at, _)| *at > at_ms) {
            self.valid = false;
            return false;
        }
        let Some(input) = counts.input.checked_add(counts.cache_write) else {
            self.valid = false;
            return false;
        };
        let values = [input, counts.output, counts.cache_read, counts.cache_write];
        for (i, n) in values.into_iter().enumerate() {
            let Some(sum) = self.sum[i].checked_add(n).filter(|v| *v <= MAX_SAFE) else {
                self.valid = false;
                return false;
            };
            self.sum[i] = sum;
        }
        let mut complete = true;
        if self.prefix.len() == MAX_PREFIX {
            self.lost = self.prefix.pop_front();
            complete = false;
        }
        self.prefix.push_back((at_ms, self.sum));
        complete
    }
    pub fn reconcile(&self, start_ms: i64, end_ms: i64, counts: Counts) -> Option<Counts> {
        if !self.valid || end_ms < start_ms {
            return None;
        }
        if start_ms == 0 {
            if self.first.is_none_or(|at| at <= self.floor) || self.lost.is_some() {
                return None;
            }
        } else if start_ms < self.floor || self.lost.is_some_and(|(at, _)| start_ms <= at) {
            return None;
        }
        let prefix_at = |at| {
            self.prefix
                .iter()
                .rev()
                .find(|(stamp, _)| *stamp <= at)
                .map(|(_, sum)| *sum)
                .or_else(|| {
                    self.lost
                        .filter(|(stamp, _)| *stamp <= at)
                        .map(|(_, sum)| sum)
                })
                .unwrap_or([0; 4])
        };
        let begin = prefix_at(start_ms);
        let end = prefix_at(end_ms);
        let mut input = [
            counts.input,
            counts.output,
            counts.cache_read,
            counts.cache_write,
        ];
        for i in 0..4 {
            input[i] = input[i].saturating_sub(end[i].checked_sub(begin[i])?);
        }
        Some(Counts {
            input: input[0],
            output: input[1],
            cache_read: input[2],
            cache_write: input[3],
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn subtracts_explicit_cache_write_in_input_and_honors_intervals() {
        let mut p = SessionAccumulator::new(0, Some(1));
        assert!(p.push_response(
            10,
            Counts {
                input: 50,
                output: 20,
                cache_read: 20,
                cache_write: 10
            }
        ));
        let cumulative = Counts {
            input: 80,
            output: 30,
            cache_read: 20,
            cache_write: 10,
        };
        assert_eq!(
            p.reconcile(0, 20, cumulative),
            Some(Counts {
                input: 20,
                output: 10,
                cache_read: 0,
                cache_write: 0
            })
        );
        assert_eq!(p.reconcile(10, 20, cumulative), Some(cumulative));
    }
    #[test]
    fn partial_prefix_never_double_counts() {
        let mut p = SessionAccumulator::new(10, Some(1));
        for at in 1..=8193 {
            p.push_response(
                at,
                Counts {
                    input: 1,
                    ..Counts::default()
                },
            );
        }
        assert!(p.reconcile(0, 8200, Counts::default()).is_none());
        assert!(p.reconcile(1, 8200, Counts::default()).is_none());
        assert!(p.reconcile(20, 8200, Counts::default()).is_some());
    }
    #[test]
    fn sentinel_rejects_first_observation_on_exclusive_floor() {
        let counts = Counts {
            input: 10,
            ..Counts::default()
        };
        let on_floor = SessionAccumulator::new(100, Some(100));
        let after_floor = SessionAccumulator::new(100, Some(101));
        assert_eq!(on_floor.reconcile(0, 200, counts), None);
        assert_eq!(after_floor.reconcile(0, 200, counts), Some(counts));
    }
}
