//! Pure Cursor parent-hook accounting. The owner supplies the report lifetime and time.
use sodashitsu_protocol::{
    agent_usage::{CursorUsage, MAX_TOKENS, Tokens},
    cursor_usage_report::{Counters, Report},
};
use std::collections::BTreeMap;

const MAX_GENERATIONS: usize = 4096;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Apply {
    Unchanged,
    Updated,
    Invalidated,
}
#[derive(Default)]
pub struct Accumulator {
    generations: BTreeMap<String, Option<Counters>>,
    total: Tokens,
    has_numbers: bool,
    invalid: bool,
    model: Option<sodashitsu_protocol::cursor_usage_report::ModelLabel>,
    effort: Option<sodashitsu_protocol::cursor_usage_report::Effort>,
    updated_at: Option<i64>,
}
impl Accumulator {
    pub fn invalid(&self) -> bool {
        self.invalid
    }
    pub fn snapshot(&self) -> Option<CursorUsage> {
        if (!self.has_numbers || self.invalid) && self.model.is_none() && self.effort.is_none() {
            return None;
        }
        Some(CursorUsage {
            model: self.model.clone(),
            effort: self.effort.clone(),
            tokens: (!self.invalid && self.has_numbers).then_some(self.total),
            updated_at: self.updated_at?,
        })
    }
    pub fn apply(&mut self, report: &Report, observed_at: i64) -> Apply {
        if !report.has_observation() || observed_at < 0 || observed_at.unsigned_abs() > MAX_TOKENS {
            return Apply::Unchanged;
        }
        let key = report.generation.as_str();
        if let Some(previous) = self.generations.get(key) {
            if *previous == report.counters || report.counters.is_none() {
                return Apply::Unchanged;
            }
            if previous.is_some() {
                return self.invalidate();
            }
        } else if self.generations.len() >= MAX_GENERATIONS {
            return self.invalidate();
        }
        let next = if let Some(c) = report.counters {
            if !c.valid() {
                return self.invalidate();
            }
            let Some(input) = c
                .input
                .checked_sub(c.cache_read)
                .and_then(|v| v.checked_sub(c.cache_write))
            else {
                return self.invalidate();
            };
            let add = |a: u64, b: u64| a.checked_add(b).filter(|n| *n <= MAX_TOKENS);
            let Some(tokens) = (|| {
                Some(Tokens {
                    input: add(self.total.input, input)?,
                    output: add(self.total.output, c.output)?,
                    cache_read: add(self.total.cache_read, c.cache_read)?,
                    cache_write: add(self.total.cache_write, c.cache_write)?,
                    total: add(self.total.total, c.input.checked_add(c.output)?)?,
                    reasoning: None,
                })
            })() else {
                return self.invalidate();
            };
            Some(tokens)
        } else {
            None
        };
        self.generations.insert(key.to_owned(), report.counters);
        if let Some(tokens) = next {
            self.total = tokens;
            self.has_numbers = true;
        }
        self.model = report.model.clone();
        self.effort = report.effort.clone();
        self.updated_at = Some(observed_at);
        Apply::Updated
    }
    fn invalidate(&mut self) -> Apply {
        if self.invalid {
            Apply::Unchanged
        } else {
            self.invalid = true;
            Apply::Invalidated
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::{
        agent_report::CursorSessionId,
        cursor_usage_report::{GenerationId, ModelLabel},
    };
    fn report(generation: &str, counters: Option<Counters>) -> Report {
        Report {
            session: CursorSessionId::parse("12345678-1234-4234-8234-123456789abc").unwrap(),
            generation: GenerationId::parse(generation).unwrap(),
            counters,
            model: Some(ModelLabel::parse("fixture").unwrap()),
            effort: None,
        }
    }
    #[test]
    fn empty_reports_do_not_consume_generations_or_block_later_numbers() {
        let mut state = Accumulator::default();
        for n in 0..=MAX_GENERATIONS {
            let mut empty = report(&format!("empty-{n}"), None);
            empty.model = None;
            assert_eq!(state.apply(&empty, 1), Apply::Unchanged);
        }
        assert!(!state.invalid());
        assert!(state.snapshot().is_none());
        let mut valid = report(
            "valid",
            Some(Counters {
                input: 10,
                output: 2,
                cache_read: 1,
                cache_write: 1,
            }),
        );
        valid.model = None;
        assert_eq!(state.apply(&valid, 2), Apply::Updated);
        let snapshot = state.snapshot().unwrap();
        assert_eq!(snapshot.tokens.unwrap().total, 12);
        assert_eq!(snapshot.updated_at, 2);
    }

    #[test]
    fn generation_and_checked_totals_have_bounded_fail_closed_limits() {
        let mut state = Accumulator::default();
        for n in 0..MAX_GENERATIONS {
            assert_eq!(
                state.apply(&report(&format!("generation-{n}"), None), 1),
                Apply::Updated
            );
        }
        assert_eq!(
            state.apply(&report("one-too-many", None), 2),
            Apply::Invalidated
        );
        assert!(state.invalid());
        let mut state = Accumulator::default();
        let max = Counters {
            input: MAX_TOKENS,
            output: 0,
            cache_read: 0,
            cache_write: 0,
        };
        assert_eq!(state.apply(&report("first", Some(max)), 1), Apply::Updated);
        assert_eq!(
            state.apply(&report("second", Some(Counters { input: 1, ..max })), 2),
            Apply::Invalidated
        );
        assert!(state.snapshot().unwrap().tokens.is_none());
    }
    #[test]
    fn new_observation_replaces_metadata_but_duplicate_does_not() {
        let mut state = Accumulator::default();
        let first = report("a", None);
        assert_eq!(state.apply(&first, 1), Apply::Updated);
        let mut changed = first.clone();
        changed.model = None;
        assert_eq!(state.apply(&changed, 2), Apply::Unchanged);
        assert!(state.snapshot().unwrap().model.is_some());
        changed.generation = GenerationId::parse("b").unwrap();
        changed.counters = Some(Counters {
            input: 10,
            output: 0,
            cache_read: 0,
            cache_write: 0,
        });
        assert_eq!(state.apply(&changed, 3), Apply::Updated);
        assert!(state.snapshot().unwrap().model.is_none());
    }
    #[test]
    fn deduplicates_and_keeps_invalid_sticky() {
        let mut state = Accumulator::default();
        let counters = Counters {
            input: 100,
            output: 20,
            cache_read: 10,
            cache_write: 5,
        };
        assert_eq!(state.apply(&report("a", None), 1), Apply::Updated);
        assert!(state.snapshot().unwrap().tokens.is_none());
        assert_eq!(state.apply(&report("a", Some(counters)), 2), Apply::Updated);
        let saved = state.snapshot().unwrap();
        assert_eq!(saved.tokens.unwrap().input, 85);
        assert_eq!(saved.updated_at, 2);
        assert_eq!(
            state.apply(&report("a", Some(counters)), 3),
            Apply::Unchanged
        );
        assert_eq!(state.snapshot().unwrap().updated_at, 2);
        assert_eq!(
            state.apply(
                &report(
                    "a",
                    Some(Counters {
                        output: 21,
                        ..counters
                    })
                ),
                4
            ),
            Apply::Invalidated
        );
        assert!(state.invalid());
        assert!(state.snapshot().unwrap().tokens.is_none());
        assert_eq!(state.apply(&report("b", Some(counters)), 5), Apply::Updated);
        assert!(state.snapshot().unwrap().tokens.is_none());
    }
}
