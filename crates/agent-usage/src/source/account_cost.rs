//! Bounded continuation of account-only record scans.
use super::{Metadata, ParentDir, Record, Search, Sources, record_metadata_with_limit};
use crate::{
    READ_BYTES,
    account_cost::{self, AccountCostLedger},
};
use serde::{
    Deserialize, Deserializer,
    de::{IgnoredAny, MapAccess, Visitor},
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sodashitsu_persist::{Result, file::Identity, operation::Context};
use sodashitsu_protocol::json::{self, Limits};
use std::{
    ffi::OsString,
    fmt,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const TAIL: usize = 512 * 1024;
const WEEKLY: usize = 1024 * 1024;
const CYCLE: usize = 64 * 1024 * 1024;
const ACTIVE: Duration = Duration::from_millis(2500);
#[derive(Clone)]
struct Candidate {
    parent: PathBuf,
    directory: Identity,
    name: OsString,
    id: String,
    metadata: Metadata,
}
#[derive(Default)]
pub struct AccountCostScan {
    root: Option<PathBuf>,
    root_id: Option<Identity>,
    config: Option<PathBuf>,
    config_key: Option<String>,
    config_id: Option<Identity>,
    candidates: Vec<Candidate>,
    index: usize,
    bytes: usize,
    spent: Duration,
    as_of: i64,
    partial: bool,
    started: bool,
    ledger: AccountCostLedger,
}
impl AccountCostScan {
    pub fn as_of_ms(&self) -> Option<i64> {
        self.started.then_some(self.as_of)
    }
}
pub enum AccountCostObservation {
    Scanning,
    Complete {
        ledger: AccountCostLedger,
        partial: bool,
        as_of_ms: i64,
    },
}

fn normalized(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::RootDir => out.push("/"),
            Component::Normal(s) => out.push(s),
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => (),
            _ => return None,
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::tests::{Temporary, run};
    use std::{fs, os::unix::fs::symlink};
    #[test]
    fn numeric_indices_precede_nonindices_in_projection() {
        let input = br#"{"modelUsage":{"z":{},"10":{},"2":{},"01":{},"1":{}}}"#;
        let names: Vec<_> = ordered(input, "modelUsage")
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        assert_eq!(names, ["1", "2", "10", "z", "01"]);
        let mut text = String::from("{\"sessions\":{");
        for i in 0..4097 {
            if i > 0 {
                text.push(',');
            }
            text.push_str(&format!("\"name{i}\":{{}}"));
        }
        text.push_str(",\"9\":{},\"1\":{}}}");
        let entries = ordered(text.as_bytes(), "sessions");
        assert_eq!(entries[0].0, "1");
        assert_eq!(entries[1].0, "9");
        assert!(!entries.iter().take(4096).any(|(k, _)| k == "name4096"));
    }
    #[tokio::test]
    async fn verified_cost_weekly_live_and_missing_price_are_distinct() {
        let home = Temporary::new();
        let config = home.0.join(".claude");
        let project = config.join("projects/a");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("s1.jsonl"), b"{\"type\":\"cost-state\",\"sessionId\":\"s1\",\"totalCostUSD\":10,\"modelUsage\":{\"a\":{\"costUSD\":3,\"effort\":\"high\"},\"b\":{\"costUSD\":7}}}\n").unwrap();
        fs::write(project.join("s2.jsonl"), b"{\"type\":\"assistant\"}\n").unwrap();
        fs::write(config.join("weekly-usage.json"), b"{\"sessions\":{\"s1\":{\"date\":\"2026-01-01\",\"cost\":12},\"s3\":{\"date\":\"2026-01-01\",\"cost\":4}}}").unwrap();
        symlink(project.join("s1.jsonl"), project.join("unsafe.jsonl")).unwrap();
        let config_key = key(&config);
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let mut scan = AccountCostScan::default();
            let observation = sources.read_account_cost(ctx, &config_key, &mut scan)?;
            let AccountCostObservation::Complete {
                mut ledger,
                partial,
                ..
            } = observation
            else {
                panic!("small scan must finish")
            };
            assert!(partial); // linked record refused
            ledger.merge_live("s1", 14.0, i64::MAX);
            let result = ledger.finish();
            assert_eq!(result.total_usd, Some(18.0));
            assert_eq!(result.sessions, 3);
            assert_eq!(result.unpriced_sessions, 1);
            let model = |name: &str| result.by_model.iter().find(|r| r.label == name).unwrap();
            assert_eq!((model("a").usd, model("b").usd), (3.0, 7.0));
            assert_eq!((model("不明").usd, model("不明").sessions), (8.0, 2));
            let effort = |name: &str| result.by_effort.iter().find(|r| r.label == name).unwrap();
            assert_eq!((effort("high").usd, effort("不明").usd), (3.0, 15.0));
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn continuation_progresses_without_publishing_partial_totals() {
        let home = Temporary::new();
        let config = home.0.join(".claude");
        let project = config.join("projects/a");
        fs::create_dir_all(&project).unwrap();
        let mut data = vec![b' '; TAIL - 100];
        data.push(b'\n');
        data.extend_from_slice(b"{\"type\":\"cost-state\",\"totalCostUSD\":0}\n");
        for n in 0..10 {
            fs::write(project.join(format!("s{n}.jsonl")), &data).unwrap();
        }
        let config_key = key(&config);
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let mut scan = AccountCostScan::default();
            assert!(matches!(
                sources.read_account_cost(ctx, &config_key, &mut scan)?,
                AccountCostObservation::Scanning
            ));
            let first = scan.as_of_ms();
            assert!(first.is_some());
            let AccountCostObservation::Complete {
                ledger, as_of_ms, ..
            } = sources.read_account_cost(ctx, &config_key, &mut scan)?
            else {
                panic!("second slice must finish")
            };
            assert_eq!(Some(as_of_ms), first);
            let result = ledger.finish();
            assert_eq!(result.sessions, 10);
            assert_eq!(result.total_usd, Some(0.0));
            Ok(())
        })
        .await;
    }
    #[tokio::test]
    async fn replaced_root_discards_accumulated_costs() {
        let home = Temporary::new();
        let config = home.0.join(".claude");
        let project = config.join("projects/a");
        fs::create_dir_all(&project).unwrap();
        let mut data = vec![b' '; TAIL - 100];
        data.push(b'\n');
        data.extend_from_slice(b"{\"type\":\"cost-state\",\"totalCostUSD\":7}\n");
        for n in 0..10 {
            fs::write(project.join(format!("s{n}.jsonl")), &data).unwrap();
        }
        let config_key = key(&config);
        let sources = Sources::new(Some(home.0.clone()), None, None);
        run(move |ctx| {
            let mut scan = AccountCostScan::default();
            assert!(matches!(
                sources.read_account_cost(ctx, &config_key, &mut scan)?,
                AccountCostObservation::Scanning
            ));
            fs::rename(config.join("projects"), config.join("old-projects")).unwrap();
            fs::create_dir(config.join("projects")).unwrap();
            let AccountCostObservation::Complete {
                ledger, partial, ..
            } = sources.read_account_cost(ctx, &config_key, &mut scan)?
            else {
                panic!("root replacement must complete")
            };
            assert!(partial);
            let result = ledger.finish();
            assert_eq!(result.sessions, 0);
            assert_eq!(result.total_usd, None);
            Ok(())
        })
        .await;
    }
}
fn key(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let hash = Sha256::digest(path.as_os_str().as_bytes());
    hash[..8].iter().map(|b| format!("{b:02x}")).collect()
}
fn ms(meta: Metadata) -> i64 {
    meta.mtime
        .0
        .saturating_mul(1000)
        .saturating_add(meta.mtime.1 / 1_000_000)
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|v| v.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

// Deserialize only the target object's entries in source order. The full input
// is first validated by the duplicate-key-rejecting bounded protocol parser.
struct Ordered(Vec<(String, Value)>);
impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Ordered;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("object")
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut m: A,
            ) -> std::result::Result<Ordered, A::Error> {
                let mut out = Vec::new();
                while let Some((k, v)) = m.next_entry::<String, Value>()? {
                    out.push((k, v));
                }
                Ok(Ordered(out))
            }
        }
        d.deserialize_map(V)
    }
}
fn ordered(bytes: &[u8], field: &str) -> Vec<(String, Value)> {
    struct Root<'a>(&'a str);
    impl<'de> serde::de::DeserializeSeed<'de> for Root<'_> {
        type Value = Vec<(String, Value)>;
        fn deserialize<D: Deserializer<'de>>(
            self,
            d: D,
        ) -> std::result::Result<Self::Value, D::Error> {
            struct V<'a>(&'a str);
            impl<'de> Visitor<'de> for V<'_> {
                type Value = Vec<(String, Value)>;
                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("object")
                }
                fn visit_map<A: MapAccess<'de>>(
                    self,
                    mut m: A,
                ) -> std::result::Result<Self::Value, A::Error> {
                    let mut out = Vec::new();
                    while let Some(k) = m.next_key::<String>()? {
                        if k == self.0 {
                            let raw = m.next_value::<Box<serde_json::value::RawValue>>()?;
                            out = serde_json::from_str::<Ordered>(raw.get())
                                .map(|v| v.0)
                                .unwrap_or_default();
                        } else {
                            m.next_value::<IgnoredAny>()?;
                        }
                    }
                    Ok(out)
                }
            }
            d.deserialize_map(V(self.0))
        }
    }
    use serde::de::DeserializeSeed;
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let mut out = Root(field)
        .deserialize(&mut deserializer)
        .unwrap_or_default();
    fn index(s: &str) -> Option<u32> {
        let n: u32 = s.parse().ok()?;
        (n != u32::MAX && n.to_string() == s).then_some(n)
    }
    out.sort_by(|(a, _), (b, _)| match (index(a), index(b)) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        _ => std::cmp::Ordering::Equal,
    });
    out
}
fn parse(bytes: &[u8], max: usize) -> Option<Value> {
    json::parse(
        bytes,
        Limits {
            input_bytes: max,
            output_bytes: max,
            max_depth: 24,
            max_nodes: 65536,
        },
    )
    .ok()
}
fn complete(scan: &mut AccountCostScan) -> AccountCostObservation {
    let partial = scan.partial;
    let as_of_ms = scan.as_of;
    let mut ledger = std::mem::take(&mut scan.ledger);
    ledger.partial |= partial;
    *scan = AccountCostScan::default();
    AccountCostObservation::Complete {
        ledger,
        partial,
        as_of_ms,
    }
}
fn roots_current(ctx: &Context, search: &mut Search, scan: &AccountCostScan) -> Result<bool> {
    let Some(config) = scan.config.as_ref() else {
        return Ok(false);
    };
    let Some(dir) = search.available(ParentDir::open_exact(ctx, config))? else {
        return Ok(false);
    };
    if Some(dir.identity()) != scan.config_id {
        return Ok(false);
    }
    let project = search.available(ParentDir::open_child(ctx, &dir, Path::new("projects")))?;
    if project.as_ref().map(ParentDir::identity) != scan.root_id {
        return Ok(false);
    }
    if let Some(project) = project {
        project.verify_current(ctx)?;
    }
    dir.verify_current(ctx)?;
    Ok(true)
}

impl Sources {
    pub fn read_account_cost(
        &self,
        ctx: &Context,
        config_key: &str,
        scan: &mut AccountCostScan,
    ) -> Result<AccountCostObservation> {
        ctx.ensure_live()?;
        if scan.started && scan.config_key.as_deref() != Some(config_key) {
            *scan = AccountCostScan::default();
        }
        let started = Instant::now();
        let spent_before = scan.spent;
        let mut search = Search::default();
        search.cutoff = Some(started + ACTIVE.saturating_sub(scan.spent));
        if !scan.started {
            scan.started = true;
            scan.as_of = now();
            scan.config_key = Some(config_key.to_owned());
            let config = self
                .claude
                .iter()
                .filter_map(|root| normalized(root.parent()?))
                .find(|p| key(p) == config_key);
            let Some(config) = config else {
                scan.partial = true;
                return Ok(complete(scan));
            };
            let Some(config_dir) = search.root(ctx, &config)? else {
                scan.partial = true;
                return Ok(complete(scan));
            };
            scan.config_id = Some(config_dir.identity());
            scan.config = Some(config.clone());
            let root = config.join("projects");
            if let Some(root_dir) = search.child(ctx, &config_dir, Path::new("projects"))? {
                scan.root_id = Some(root_dir.identity());
                scan.root = Some(root);
                'projects: for name in search.names(ctx, &root_dir)? {
                    if !search.within_cutoff() {
                        break;
                    }
                    let Some(project) = search.child(ctx, &root_dir, Path::new(&name))? else {
                        continue;
                    };
                    for file in search.names(ctx, &project)? {
                        let Some(id) = file
                            .to_str()
                            .and_then(|s| s.strip_suffix(".jsonl"))
                            .filter(|s| account_cost::session(s))
                        else {
                            continue;
                        };
                        if scan.candidates.len() == 512 {
                            search.partial = true;
                            break 'projects;
                        }
                        let Some(meta) = record_metadata_with_limit(
                            ctx,
                            &mut search,
                            &project,
                            Path::new(&file),
                            (usize::MAX - 1) as u64,
                        )?
                        else {
                            continue;
                        };
                        scan.ledger.seen(id);
                        scan.candidates.push(Candidate {
                            parent: project.path().to_owned(),
                            directory: project.identity(),
                            name: file.clone(),
                            id: id.to_owned(),
                            metadata: meta,
                        });
                    }
                    project.verify_current(ctx)?;
                }
                root_dir.verify_current(ctx)?;
            }
            config_dir.verify_current(ctx)?;
            scan.partial |= search.partial || search.changed;
        }
        let Some(config) = scan.config.clone() else {
            scan.partial = true;
            return Ok(complete(scan));
        };
        let config_dir = search.available(ParentDir::open_exact(ctx, &config))?;
        if config_dir.as_ref().map(ParentDir::identity) != scan.config_id {
            scan.ledger = AccountCostLedger::default();
            scan.partial = true;
            return Ok(complete(scan));
        }
        if !roots_current(ctx, &mut search, scan)? {
            scan.ledger = AccountCostLedger::default();
            scan.partial = true;
            return Ok(complete(scan));
        }
        while scan.index < scan.candidates.len() && search.within_cutoff() {
            let candidate = scan.candidates[scan.index].clone();
            let count = (candidate.metadata.len as usize).min(TAIL);
            if count > READ_BYTES - search.bytes {
                break;
            }
            if count > CYCLE - scan.bytes {
                scan.partial = true;
                scan.index = scan.candidates.len();
                break;
            }
            scan.index += 1;
            let Some(parent) = search.available(ParentDir::open_exact(ctx, &candidate.parent))?
            else {
                scan.partial = true;
                continue;
            };
            if parent.identity() != candidate.directory {
                scan.partial = true;
                continue;
            }
            let Some(record) = Record::open_with_limit(
                ctx,
                &mut search,
                &parent,
                Path::new(&candidate.name),
                candidate.metadata,
                usize::MAX - 1,
            )?
            else {
                scan.partial = true;
                continue;
            };
            let start = candidate.metadata.len.saturating_sub(count as u64);
            let Some(data) = search.window(ctx, &record.file, start, count)? else {
                scan.partial = true;
                continue;
            };
            scan.bytes += count;
            if !record.still_named(ctx, &mut search)? {
                scan.partial = true;
                continue;
            }
            parent.verify_current(ctx)?;
            if !roots_current(ctx, &mut search, scan)? {
                scan.ledger = AccountCostLedger::default();
                scan.partial = true;
                return Ok(complete(scan));
            }
            if start > 0 {
                scan.partial = true;
            }
            for (n, line) in data.split_inclusive(|b| *b == b'\n').enumerate() {
                if (n == 0 && start > 0) || !line.ends_with(b"\n") {
                    continue;
                }
                if !line.windows(10).any(|s| s == b"cost-state") {
                    continue;
                }
                let Some(row) = parse(line, TAIL) else {
                    scan.partial = true;
                    continue;
                };
                if row.get("type").and_then(Value::as_str) == Some("cost-state")
                    && (row
                        .get("totalCostUSD")
                        .and_then(account_cost::number)
                        .is_none()
                        || row
                            .get("sessionId")
                            .is_some_and(|v| v.as_str() != Some(candidate.id.as_str())))
                {
                    scan.partial = true;
                    continue;
                }
                let at = row
                    .get("timestamp")
                    .and_then(crate::timestamp)
                    .unwrap_or_else(|| ms(candidate.metadata));
                scan.ledger
                    .record(&candidate.id, &row, &ordered(line, "modelUsage"), at);
            }
        }
        if !roots_current(ctx, &mut search, scan)? {
            scan.ledger = AccountCostLedger::default();
            scan.partial = true;
            return Ok(complete(scan));
        }
        scan.partial |= search.partial || search.changed;
        scan.spent += started.elapsed();
        if scan.spent >= ACTIVE {
            scan.partial = true;
            scan.index = scan.candidates.len();
        }
        if scan.index < scan.candidates.len() {
            return Ok(AccountCostObservation::Scanning);
        }
        if scan.spent >= ACTIVE {
            scan.partial = true;
            return Ok(complete(scan));
        }
        // weekly is processed at the next slice if this slice cannot fit it.
        let config_dir = config_dir.unwrap();
        if let Some(meta) = record_metadata_with_limit(
            ctx,
            &mut search,
            &config_dir,
            Path::new("weekly-usage.json"),
            WEEKLY as u64,
        )? {
            let count = meta.len as usize;
            if count > READ_BYTES - search.bytes && scan.spent < ACTIVE {
                return Ok(AccountCostObservation::Scanning);
            }
            if count > CYCLE - scan.bytes {
                scan.partial = true;
            } else if let Some(record) = Record::open_with_limit(
                ctx,
                &mut search,
                &config_dir,
                Path::new("weekly-usage.json"),
                meta,
                WEEKLY,
            )? {
                if let Some(bytes) = search.window(ctx, &record.file, 0, count)? {
                    if record.still_named(ctx, &mut search)? {
                        if parse(&bytes, WEEKLY).is_some() {
                            let rows = ordered(&bytes, "sessions");
                            if rows.len() > 4096 {
                                scan.partial = true;
                            }
                            for (id, row) in rows.into_iter().take(4096) {
                                let date = row.get("date").and_then(Value::as_str).unwrap_or("");
                                let valid_date = date.len() == 10
                                    && date.bytes().enumerate().all(|(i, b)| {
                                        if i == 4 || i == 7 {
                                            b == b'-'
                                        } else {
                                            b.is_ascii_digit()
                                        }
                                    });
                                if valid_date {
                                    if let Some(usd) =
                                        row.get("cost").and_then(account_cost::number)
                                    {
                                        scan.ledger.weekly(&id, usd, ms(meta));
                                    }
                                }
                            }
                        } else {
                            scan.partial = true;
                        }
                    } else {
                        scan.partial = true;
                    }
                } else {
                    scan.partial = true;
                }
            } else {
                scan.partial = true;
            }
        }
        if spent_before.saturating_add(started.elapsed()) >= ACTIVE {
            scan.partial = true;
        }
        if !roots_current(ctx, &mut search, scan)? {
            scan.ledger = AccountCostLedger::default();
            scan.partial = true;
            return Ok(complete(scan));
        }
        scan.partial |= search.partial || search.changed;
        Ok(complete(scan))
    }
}
