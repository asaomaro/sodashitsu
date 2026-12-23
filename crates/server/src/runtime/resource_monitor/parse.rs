//! Linux proc numeric parsing, independent of IO and publication.
use sodashitsu_protocol::resource_monitor::SAFE_INTEGER;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cpu {
    fields: [u64; 8],
}

#[cfg(not(target_os = "linux"))]
impl Cpu {
    pub(super) fn from_windows(user: u64, kernel_busy: u64, idle: u64) -> Option<Self> {
        let fields = [user, 0, kernel_busy, idle, 0, 0, 0, 0];
        fields
            .iter()
            .try_fold(0u64, |sum, value| sum.checked_add(*value))?;
        Some(Self { fields })
    }
}

pub(super) fn host_cpu(text: &str) -> Option<Cpu> {
    let mut fields = text.lines().next()?.split_ascii_whitespace();
    if fields.next()? != "cpu" {
        return None;
    }
    let values = fields
        .take(8)
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if values.len() < 4 {
        return None;
    }
    let mut counters = [0; 8];
    counters[..values.len()].copy_from_slice(&values);
    counters
        .iter()
        .try_fold(0u64, |sum, value| sum.checked_add(*value))?;
    Some(Cpu { fields: counters })
}

pub(super) fn cpu_percent(before: Cpu, after: Cpu) -> Option<f64> {
    let mut delta = [0u64; 8];
    for (i, value) in delta.iter_mut().enumerate() {
        *value = after.fields[i].checked_sub(before.fields[i])?;
    }
    let total = delta
        .iter()
        .try_fold(0u64, |sum, value| sum.checked_add(*value))?;
    let idle = delta[3].checked_add(delta[4])?;
    if total == 0 || idle > total {
        return None;
    }
    Some((total - idle) as f64 * 100.0 / total as f64)
}

pub(super) fn memory(text: &str) -> (Option<u64>, Option<u64>) {
    let number = |name: &str| {
        text.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            if key != name {
                return None;
            }
            let mut fields = value.split_ascii_whitespace();
            let kib = fields.next()?.parse::<u64>().ok()?;
            if fields.next()? != "kB" || fields.next().is_some() {
                return None;
            }
            kib.checked_mul(1024).filter(|value| *value <= SAFE_INTEGER)
        })
    };
    (number("MemTotal"), number("MemAvailable"))
}

#[derive(Clone, Debug)]
pub(super) struct Stat {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
    pub ticks: u64,
    pub start: u64,
    pub threads: u32,
    pub rss_pages: u64,
}

pub(super) fn process_stat(bytes: &[u8]) -> Option<Stat> {
    let text = std::str::from_utf8(bytes).ok()?;
    let left = text.find('(')?;
    let right = text.rfind(')')?;
    if right <= left || !text[right + 1..].starts_with(' ') {
        return None;
    }
    let pid = text[..left].trim().parse::<u32>().ok().filter(|v| *v > 0)?;
    let raw_name = &text[left + 1..right];
    if raw_name.is_empty() || raw_name.len() > 128 || raw_name.chars().any(char::is_control) {
        return None;
    }
    let fields: Vec<_> = text[right + 1..]
        .split_ascii_whitespace()
        .take(22)
        .collect();
    if fields.len() != 22 || !matches!(fields[0], "R" | "S" | "D" | "I" | "T" | "t" | "W" | "P") {
        return None;
    }
    let parent = fields[1].parse().ok()?;
    let ticks = fields[11]
        .parse::<u64>()
        .ok()?
        .checked_add(fields[12].parse().ok()?)?;
    let threads = fields[17].parse().ok()?;
    let start = fields[19]
        .parse::<u64>()
        .ok()
        .filter(|v| *v <= SAFE_INTEGER)?;
    let rss_pages = fields[21].parse::<u64>().ok()?;
    Some(Stat {
        pid,
        parent,
        name: raw_name.to_owned(),
        ticks,
        start,
        threads,
        rss_pages,
    })
}

pub(super) fn process_cpu(
    old: &Stat,
    new: &Stat,
    elapsed: f64,
    ticks_per_second: u64,
) -> Option<f64> {
    if old.pid != new.pid
        || old.start != new.start
        || elapsed <= 0.0
        || !elapsed.is_finite()
        || ticks_per_second == 0
    {
        return None;
    }
    let ticks = new.ticks.checked_sub(old.ticks)?;
    let value = ticks as f64 * 100.0 / ticks_per_second as f64 / elapsed;
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_percent_counts_guest_once_and_handles_missing_or_regression() {
        let first = host_cpu("cpu 100 20 30 40 10 5 5 2 90 10\n").unwrap();
        let next = host_cpu("cpu 120 20 40 50 10 5 5 2 100 10\n").unwrap();
        assert_eq!(cpu_percent(first, next), Some(75.0));
        assert_eq!(cpu_percent(next, first), None);
        assert_eq!(cpu_percent(first, first), None);
        let mixed = host_cpu("cpu 99 20 100 50 10 5 5 2\n").unwrap();
        assert_eq!(cpu_percent(first, mixed), None);
        assert_eq!(memory("MemTotal: 12 kB\n"), (Some(12288), None));
    }
    #[test]
    fn process_names_parentheses_and_pid_reuse_are_checked() {
        let make = |pid, start, user| {
            format!("{pid} (a ) name) S 1 2 3 4 5 6 7 8 9 10 {user} 3 0 0 0 0 2 0 {start} 0 3")
        };
        let a = process_stat(make(9, 42, 100).as_bytes()).unwrap();
        let b = process_stat(make(9, 42, 300).as_bytes()).unwrap();
        assert_eq!(a.name, "a ) name");
        assert_eq!(process_cpu(&a, &b, 1.0, 100), Some(200.0));
        let replaced = process_stat(make(9, 43, 300).as_bytes()).unwrap();
        assert_eq!(process_cpu(&a, &replaced, 1.0, 100), None);
        assert!(process_stat(b"9 (bad\nname) S 1").is_none());
    }
}
