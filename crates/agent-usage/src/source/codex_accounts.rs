//! Account-only bounded reverse reads. Source identities and bytes stay internal.
use super::{Metadata, ParentDir, Record, Search, Sources, codex, record_metadata};
use crate::{
    READ_BYTES,
    codex_accounts::{CodexAccountLimits, codex_limit_record},
};
use sodashitsu_persist::{Result, file::Identity, operation::Context};
use sodashitsu_protocol::json::{self, Limits};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const DAYS: usize = 14;
const NAMES: usize = 12;
const CANDIDATES: usize = 4;
const TAIL: u64 = 16 * 1024 * 1024;
const FIRST: usize = 256 * 1024;
const LINE: usize = 2 * 1024 * 1024;
const PER_FILE: Duration = Duration::from_secs(2);
#[derive(Clone, PartialEq, Eq)]
struct Candidate {
    parent: PathBuf,
    directory: Identity,
    name: OsString,
    metadata: Metadata,
}
struct Named {
    parent: PathBuf,
    directory: Identity,
    name: OsString,
}
#[derive(Default)]
pub struct CodexAccountsScan {
    configured_root: Option<PathBuf>,
    fingerprint: Vec<Candidate>,
    candidates: Vec<Candidate>,
    index: usize,
    memo: Vec<(Candidate, Instant, bool)>,
    completed: bool,
    offset: u64,
    floor: u64,
    first: bool,
    carry: Vec<u8>,
    oversized: bool,
    tail_fragment: bool,
    spent: Duration,
    partial: bool,
}
#[derive(Default)]
pub struct CodexAccountsObservation {
    pub limits: Option<CodexAccountLimits>,
    pub scanning: bool,
    pub partial: bool,
}
fn candidates(sources: &Sources, context: &Context, search: &mut Search) -> Result<Vec<Candidate>> {
    let mut names = Vec::new();
    let mut days = 0usize;
    codex::days(
        context,
        search,
        sources.codex.as_deref(),
        |_, day, entries| {
            days += 1;
            for name in entries.iter().rev() {
                if name
                    .to_str()
                    .is_some_and(|s| s.starts_with("rollout-") && s.ends_with(".jsonl"))
                {
                    names.push(Named {
                        parent: day.path().to_owned(),
                        directory: day.identity(),
                        name: name.clone(),
                    });
                    if names.len() == NAMES {
                        break;
                    }
                }
            }
            Ok((names.len() == NAMES || days == DAYS).then_some(()))
        },
    )?;
    let mut found = Vec::new();
    for named in names {
        let Some(parent) = search.available(ParentDir::open_exact(context, &named.parent))? else {
            search.partial = true;
            continue;
        };
        if parent.identity() != named.directory {
            search.partial = true;
            search.changed = true;
            continue;
        }
        let Some(metadata) = record_metadata(context, search, &parent, Path::new(&named.name))?
        else {
            search.partial = true;
            continue;
        };
        parent.verify_current(context)?;
        found.push(Candidate {
            parent: named.parent,
            directory: named.directory,
            name: named.name,
            metadata,
        });
    }
    found.sort_by(|a, b| b.metadata.mtime.cmp(&a.metadata.mtime));
    Ok(found)
}
fn parse_line(bytes: &[u8]) -> Option<CodexAccountLimits> {
    let row = json::parse(
        bytes,
        Limits {
            input_bytes: LINE,
            output_bytes: LINE,
            max_depth: 24,
            max_nodes: 8192,
        },
    )
    .ok()?;
    codex_limit_record(&row)
}
impl CodexAccountsScan {
    fn begin(&mut self) {
        let size = self.candidates[self.index].metadata.len;
        self.offset = size;
        self.floor = size.saturating_sub(TAIL);
        self.first = true;
        self.carry.clear();
        self.oversized = false;
        self.tail_fragment = false;
        self.spent = Duration::ZERO;
    }
    fn next(&mut self, no_limits: bool) {
        if no_limits {
            self.memo.push((
                self.candidates[self.index].clone(),
                Instant::now() + Duration::from_secs(60),
                self.floor > 0,
            ));
            if self.memo.len() > 64 {
                if let Some((oldest, _)) = self
                    .memo
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, (_, expiry, _))| *expiry)
                {
                    self.memo.remove(oldest);
                }
            }
        }
        self.index += 1;
        self.carry.clear();
        self.oversized = false;
        self.tail_fragment = false;
        self.spent = Duration::ZERO;
        if self.index < self.candidates.len() {
            self.begin();
        } else {
            self.completed = true;
        }
    }
    fn consume(&mut self, bytes: &[u8], at_eof: bool) -> Option<CodexAccountLimits> {
        let mut iter = bytes.iter().rev();
        if at_eof {
            match iter.next() {
                Some(b'\n') => {}
                Some(_) => self.tail_fragment = true,
                None => {}
            }
        }
        for &byte in iter {
            if byte == b'\n' {
                if self.tail_fragment {
                    self.tail_fragment = false;
                } else if !self.oversized && !self.carry.is_empty() {
                    self.carry.reverse();
                    let result = parse_line(&self.carry);
                    self.carry.clear();
                    if result.is_some() {
                        return result;
                    }
                }
                self.carry.clear();
                self.oversized = false;
            } else if !self.tail_fragment && !self.oversized {
                if self.carry.len() == LINE {
                    self.carry.clear();
                    self.oversized = true;
                } else {
                    self.carry.push(byte);
                }
            }
        }
        None
    }
}
impl Sources {
    pub fn read_codex_accounts(
        &self,
        context: &Context,
        scan: &mut CodexAccountsScan,
    ) -> Result<CodexAccountsObservation> {
        context.ensure_live()?;
        if self.invalid_codex_root || self.codex.is_none() {
            *scan = CodexAccountsScan::default();
            return Ok(CodexAccountsObservation {
                limits: None,
                scanning: false,
                partial: true,
            });
        }
        let mut search = Search::default();
        let current = candidates(self, context, &mut search)?;
        scan.memo.retain(|(_, expiry, _)| *expiry > Instant::now());
        if scan.completed || scan.configured_root != self.codex || scan.fingerprint != current {
            let memo = if scan.configured_root == self.codex {
                std::mem::take(&mut scan.memo)
            } else {
                Vec::new()
            };
            let selected = current
                .iter()
                .filter(|candidate| !memo.iter().any(|(old, _, _)| old == *candidate))
                .take(CANDIDATES)
                .cloned()
                .collect();
            let memo_partial = current.iter().any(|candidate| {
                memo.iter()
                    .any(|(old, _, bounded)| old == candidate && *bounded)
            });
            *scan = CodexAccountsScan {
                configured_root: self.codex.clone(),
                fingerprint: current,
                candidates: selected,
                memo,
                partial: search.partial || search.changed || memo_partial,
                ..Default::default()
            };
            if !scan.candidates.is_empty() {
                scan.begin();
            } else {
                scan.completed = true;
            }
        } else {
            scan.partial |= search.partial || search.changed;
        }
        if scan.index >= scan.candidates.len() {
            return Ok(CodexAccountsObservation {
                limits: None,
                scanning: false,
                partial: scan.partial,
            });
        }
        if scan.spent >= PER_FILE {
            scan.partial = true;
            scan.next(false);
            return Ok(CodexAccountsObservation {
                limits: None,
                scanning: scan.index < scan.candidates.len(),
                partial: true,
            });
        }
        let active_start = Instant::now();
        let remaining_time = PER_FILE.saturating_sub(scan.spent);
        let deadline = active_start + remaining_time;
        search.cutoff = Some(Instant::now() + remaining_time);
        let candidate = scan.candidates[scan.index].clone();
        let Some(parent) = search.available(ParentDir::open_exact(context, &candidate.parent))?
        else {
            *scan = CodexAccountsScan::default();
            return Ok(CodexAccountsObservation {
                limits: None,
                scanning: true,
                partial: true,
            });
        };
        if parent.identity() != candidate.directory {
            *scan = CodexAccountsScan::default();
            return Ok(CodexAccountsObservation {
                limits: None,
                scanning: true,
                partial: true,
            });
        }
        let Some(record) = Record::open(
            context,
            &mut search,
            &parent,
            Path::new(&candidate.name),
            candidate.metadata,
        )?
        else {
            *scan = CodexAccountsScan::default();
            return Ok(CodexAccountsObservation {
                limits: None,
                scanning: true,
                partial: true,
            });
        };
        let mut budget = READ_BYTES.saturating_sub(search.bytes);
        if scan.first {
            budget = budget.min(FIRST);
        }
        let mut result = None;
        while scan.offset > scan.floor && budget > 0 && Instant::now() < deadline {
            context.ensure_live()?;
            let count = ((scan.offset - scan.floor) as usize).min(budget).min(FIRST);
            let start = scan.offset - count as u64;
            let Some(bytes) = search.window(context, &record.file, start, count)? else {
                scan.partial = true;
                break;
            };
            result = scan.consume(&bytes, scan.first);
            scan.offset = start;
            scan.first = false;
            budget -= count;
            if result.is_some() {
                break;
            }
        }
        if !record.still_named(context, &mut search)? {
            *scan = CodexAccountsScan::default();
            return Ok(CodexAccountsObservation {
                limits: None,
                scanning: true,
                partial: true,
            });
        }
        parent.verify_current(context)?;
        context.ensure_live()?;
        scan.spent = scan
            .spent
            .saturating_add(Instant::now().saturating_duration_since(active_start));
        if scan.spent >= PER_FILE {
            scan.partial = true;
            scan.next(false);
            return Ok(CodexAccountsObservation {
                limits: None,
                scanning: scan.index < scan.candidates.len(),
                partial: true,
            });
        }
        if let Some(limits) = result {
            scan.completed = true;
            return Ok(CodexAccountsObservation {
                limits: Some(limits),
                scanning: false,
                partial: scan.partial,
            });
        }
        if scan.offset == scan.floor {
            if scan.floor == 0 && !scan.tail_fragment && !scan.oversized && !scan.carry.is_empty() {
                scan.carry.reverse();
                if let Some(limits) = parse_line(&scan.carry) {
                    scan.carry.clear();
                    scan.completed = true;
                    return Ok(CodexAccountsObservation {
                        limits: Some(limits),
                        scanning: false,
                        partial: scan.partial,
                    });
                }
            }
            if scan.floor > 0 {
                scan.partial = true;
            }
            scan.next(true);
        }
        Ok(CodexAccountsObservation {
            limits: None,
            scanning: scan.index < scan.candidates.len(),
            partial: scan.partial,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::tests::{Temporary, run};
    use serde_json::json;
    use std::{fs, io::Write};
    fn rate(n: f64) -> String {
        json!({"type":"event_msg","timestamp":"2026-01-01T00:00:00Z","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":n,"window_minutes":300}}}}).to_string()
    }
    #[test]
    fn reverse_reader_handles_fragment_boundaries_and_oversized_lines() {
        let mut scan = CodexAccountsScan::default();
        let content = format!(
            "\n{}\n{}\n{{\"unfinished\"",
            rate(4.0),
            "x".repeat(LINE + 1)
        );
        let bytes = content.as_bytes();
        let split = bytes.len() - FIRST;
        assert!(scan.consume(&bytes[split..], true).is_none());
        let result = scan.consume(&bytes[..split], false).unwrap();
        assert_eq!(result.primary.unwrap().used_percent, 4.0);
        assert!(scan.carry.len() <= LINE);
    }
    #[tokio::test]
    async fn continuation_appends_replacement_refresh_and_memo() {
        let home = Temporary::new();
        let dir = home.0.join(".codex/sessions/2026/01/01");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rollout-a.jsonl");
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let mut f = fs::File::create(&path).unwrap();
            writeln!(f, "{}", rate(3.0)).unwrap();
            for _ in 0..6 {
                writeln!(
                    f,
                    "{{\"type\":\"irrelevant\",\"v\":\"{}\"}}",
                    "x".repeat(700_000)
                )
                .unwrap();
            }
            drop(f);
            let mut scan = CodexAccountsScan::default();
            let first = sources.read_codex_accounts(ctx, &mut scan)?;
            assert!(first.scanning && first.limits.is_none());
            let mut found = None;
            for _ in 0..6 {
                let o = sources.read_codex_accounts(ctx, &mut scan)?;
                if o.limits.is_some() {
                    found = o.limits;
                    break;
                }
                assert!(o.scanning);
            }
            assert_eq!(found.unwrap().primary.unwrap().used_percent, 3.0);
            // A completed scan refreshes, and an append changes the current candidate.
            let mut f = fs::OpenOptions::new().append(true).open(&path).unwrap();
            writeln!(f, "{}", rate(7.0)).unwrap();
            drop(f);
            let updated = sources.read_codex_accounts(ctx, &mut scan)?;
            assert_eq!(updated.limits.unwrap().primary.unwrap().used_percent, 7.0);
            fs::rename(&path, path.with_extension("old")).unwrap();
            fs::write(&path, format!("{}\n", rate(9.0))).unwrap();
            let replaced = sources.read_codex_accounts(ctx, &mut scan)?;
            assert_eq!(replaced.limits.unwrap().primary.unwrap().used_percent, 9.0);
            fs::write(&path, "{}\n").unwrap();
            let empty = sources.read_codex_accounts(ctx, &mut scan)?;
            assert!(empty.limits.is_none());
            assert_eq!(scan.memo.len(), 1);
            let again = sources.read_codex_accounts(ctx, &mut scan)?;
            assert!(again.limits.is_none() && !again.scanning);
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn exhausted_sixteen_mib_tail_is_partial_even_when_memoized() {
        let home = Temporary::new();
        let dir = home.0.join(".codex/sessions/2026/01/01");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rollout-a.jsonl");
        let mut f = fs::File::create(path).unwrap();
        f.write_all(&vec![b'x'; 17 * 1024 * 1024]).unwrap();
        writeln!(f).unwrap();
        drop(f);
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let mut scan = CodexAccountsScan::default();
            let mut last = CodexAccountsObservation::default();
            for _ in 0..8 {
                last = sources.read_codex_accounts(ctx, &mut scan)?;
                if !last.scanning {
                    break;
                }
            }
            assert!(!last.scanning && last.limits.is_none() && last.partial);
            assert_eq!(scan.memo.len(), 1);
            let cached = sources.read_codex_accounts(ctx, &mut scan)?;
            assert!(!cached.scanning && cached.partial);
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn idle_between_queries_does_not_spend_file_budget() {
        let home = Temporary::new();
        let dir = home.0.join(".codex/sessions/2026/01/01");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rollout-a.jsonl");
        let mut f = fs::File::create(path).unwrap();
        writeln!(f, "{}", rate(12.0)).unwrap();
        writeln!(
            f,
            "{{\"type\":\"irrelevant\",\"text\":\"{}\"}}",
            "x".repeat(700_000)
        )
        .unwrap();
        drop(f);
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let mut scan = CodexAccountsScan::default();
            let first = sources.read_codex_accounts(ctx, &mut scan)?;
            assert!(first.scanning);
            let spent_before = scan.spent;
            std::thread::sleep(Duration::from_millis(2100));
            assert_eq!(scan.spent, spent_before);
            let next = sources.read_codex_accounts(ctx, &mut scan)?;
            assert_eq!(next.limits.unwrap().primary.unwrap().used_percent, 12.0);
            assert!(!next.partial);
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn window_expansion_finds_a_record_beyond_four_mib() {
        let home = Temporary::new();
        let dir = home.0.join(".codex/sessions/2026/01/01");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rollout-a.jsonl");
        let mut f = fs::File::create(path).unwrap();
        writeln!(f, "{}", rate(11.0)).unwrap();
        for _ in 0..10 {
            writeln!(
                f,
                "{{\"type\":\"irrelevant\",\"v\":\"{}\"}}",
                "x".repeat(700_000)
            )
            .unwrap();
        }
        drop(f);
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let mut scan = CodexAccountsScan::default();
            let first = sources.read_codex_accounts(ctx, &mut scan)?;
            assert!(first.scanning && first.limits.is_none());
            let mut result = None;
            for _ in 0..6 {
                let next = sources.read_codex_accounts(ctx, &mut scan)?;
                if next.limits.is_some() {
                    result = next.limits;
                    break;
                }
            }
            assert_eq!(result.unwrap().primary.unwrap().used_percent, 11.0);
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn candidate_metadata_order_and_unreadable_file_are_bounded() {
        let home = Temporary::new();
        let dir = home.0.join(".codex/sessions/2026/01/01");
        fs::create_dir_all(&dir).unwrap();
        let older = dir.join("rollout-z.jsonl");
        let newer = dir.join("rollout-a.jsonl");
        fs::write(&older, format!("{}\n", rate(1.0))).unwrap();
        fs::write(&newer, format!("{}\n", rate(2.0))).unwrap();
        let base = std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        fs::File::open(&older)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(base))
            .unwrap();
        fs::File::open(&newer)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(base + Duration::from_secs(10)))
            .unwrap();
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let mut scan = CodexAccountsScan::default();
            let result = sources.read_codex_accounts(ctx, &mut scan)?;
            assert_eq!(result.limits.unwrap().primary.unwrap().used_percent, 2.0);
            Ok(())
        })
        .await;
    }
    #[test]
    fn reverse_reader_skips_other_limit_and_finds_latest_valid() {
        let mut scan = CodexAccountsScan::default();
        let other = json!({"type":"event_msg","payload":{"type":"token_count","rate_limits":{"limit_id":"other","primary":{"used_percent":55}}}});
        let bytes = format!("\n{}\n{}\n{}\n", rate(2.0), rate(5.0), other);
        let result = scan.consume(bytes.as_bytes(), true).unwrap();
        assert_eq!(result.primary.unwrap().used_percent, 5.0);
    }
    #[tokio::test]
    async fn latest_matching_record_ignores_unfinished_and_other_limits() {
        let home = Temporary::new();
        let dir = home.0.join(".codex/sessions/2026/01/01");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rollout-a.jsonl");
        fs::write(&path,format!("{}\n{}\n{}",rate(3.0),json!({"type":"event_msg","payload":{"type":"token_count","rate_limits":{"limit_id":"other","primary":{"used_percent":99}}}}),rate(8.0))).unwrap();
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let result = sources.read_codex_accounts(ctx, &mut CodexAccountsScan::default())?;
            assert_eq!(result.limits.unwrap().primary.unwrap().used_percent, 3.0);
            Ok(())
        })
        .await;
    }
}
