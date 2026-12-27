//! Bounded /proc collection. Never reads argv, environ, executable paths, or cwd.
#[cfg(target_os = "linux")]
use super::parse::{self, Cpu, Stat};
#[cfg(not(target_os = "linux"))]
use super::parse::{Cpu, Stat};
use crate::runtime::panes::ResourceRoot;
use sodashitsu_persist::{Error, Kind, Result, Stage, operation::Context};
#[cfg(target_os = "linux")]
use sodashitsu_protocol::resource_monitor::MAX_PROCESSES;
use sodashitsu_protocol::resource_monitor::{SAFE_INTEGER, System};
use std::collections::BTreeSet;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
#[cfg(target_os = "linux")]
use std::{collections::BTreeMap, fs::OpenOptions, io::Read, os::unix::fs::OpenOptionsExt};

const FILE_LIMIT: usize = 64 * 1024;
const PID_LIMIT: usize = 4096;
const DEPTH_LIMIT: usize = 64;

#[derive(Clone)]
pub(super) struct OwnedStat {
    pub stat: Stat,
    pub pane: Option<uuid::Uuid>,
}
#[derive(Clone)]
pub(super) struct Sample {
    pub system: System,
    pub cpu: Option<Cpu>,
    pub at: Instant,
    pub processes: Option<Vec<OwnedStat>>,
    pub partial: bool,
    pub server_start: u64,
    pub proofs: Vec<(uuid::Uuid, uuid::Uuid, u32, u64)>,
}

#[cfg(target_os = "linux")]
fn read(path: &str) -> Option<String> {
    let flags =
        rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::CLOEXEC;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits() as i32)
        .open(path)
        .ok()?;
    let mut bytes = Vec::new();
    file.take((FILE_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > FILE_LIMIT {
        return None;
    }
    String::from_utf8(bytes).ok()
}
#[cfg(target_os = "linux")]
fn stat(pid: u32) -> Option<Stat> {
    let stat = parse::process_stat(read(&format!("/proc/{pid}/stat"))?.as_bytes())?;
    (stat.pid == pid).then_some(stat)
}
fn bounded_u64(value: u64) -> Option<u64> {
    (value <= SAFE_INTEGER).then_some(value)
}
fn clean_hostname(value: &str) -> Option<String> {
    let value = value.trim_end_matches(['\r', '\n']);
    (!value.is_empty() && value.len() <= 255 && !value.chars().any(char::is_control))
        .then(|| value.to_owned())
}
#[cfg(target_os = "linux")]
fn number(value: &str) -> Option<f64> {
    let value = value.parse::<f64>().ok()?;
    (value.is_finite() && value >= 0.0 && value <= SAFE_INTEGER as f64).then_some(value)
}
#[cfg(target_os = "linux")]
fn physical_cpus(text: &str) -> Option<u32> {
    let mut cores = BTreeSet::new();
    let mut processors = 0usize;
    for block in text.split("\n\n") {
        let mut processor = false;
        let mut package = None;
        let mut core = None;
        for line in block.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            match key.trim() {
                "processor" => processor = true,
                "physical id" => package = value.trim().parse::<u32>().ok(),
                "core id" => core = value.trim().parse::<u32>().ok(),
                _ => {}
            }
        }
        if processor {
            processors += 1;
            cores.insert((package?, core?));
        }
    }
    (processors > 0)
        .then(|| u32::try_from(cores.len()).ok())
        .flatten()
        .filter(|count| *count > 0)
}
fn unavailable() -> Error {
    Error::new(Kind::Unsupported, Stage::Read)
}

#[cfg(target_os = "linux")]
fn ancestry(
    row: &Stat,
    all: &BTreeMap<u32, Stat>,
    roots: &BTreeSet<u32>,
    verified: &BTreeMap<u32, (u64, uuid::Uuid)>,
    server: &Stat,
) -> Option<(Option<uuid::Uuid>, BTreeSet<u32>)> {
    let mut pid = row.pid;
    let mut younger = row.start;
    let mut visited = BTreeSet::new();
    for _ in 0..DEPTH_LIMIT {
        if !visited.insert(pid) {
            return None;
        }
        let current = all.get(&pid)?;
        if current.start > younger {
            return None;
        }
        if roots.contains(&pid) {
            let (start, owner) = verified.get(&pid)?;
            return (current.start == *start).then_some((Some(*owner), visited));
        }
        if pid == server.pid && current.start == server.start {
            return Some((None, visited));
        }
        if current.parent == 0 {
            return None;
        }
        younger = current.start;
        pid = current.parent;
    }
    None
}

#[cfg(target_os = "linux")]
pub(super) fn sample(
    context: &Context,
    roots: &[ResourceRoot],
    include_processes: bool,
) -> Result<Sample> {
    context.ensure_live()?;
    let sampled_at_ms = u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| unavailable())?
            .as_millis(),
    )
    .ok()
    .and_then(bounded_u64)
    .ok_or_else(unavailable)?;
    let at = Instant::now();
    let cpu_text = read("/proc/stat");
    let cpu = cpu_text.as_deref().and_then(parse::host_cpu);
    let cpu_count = cpu_text
        .as_deref()
        .map(|text| {
            text.lines()
                .filter(|line| {
                    line.strip_prefix("cpu")
                        .is_some_and(|s| s.as_bytes().first().is_some_and(u8::is_ascii_digit))
                })
                .count()
        })
        .and_then(|count| u32::try_from(count).ok())
        .filter(|count| *count > 0);
    let (memory_total_bytes, mut memory_available_bytes) = read("/proc/meminfo")
        .as_deref()
        .map(parse::memory)
        .unwrap_or((None, None));
    let memory_invalid = memory_total_bytes
        .zip(memory_available_bytes)
        .is_some_and(|(total, available)| available > total);
    if memory_invalid {
        memory_available_bytes = None;
    }
    let hostname = read("/proc/sys/kernel/hostname")
        .as_deref()
        .and_then(clean_hostname);
    let release = read("/proc/sys/kernel/osrelease").ok_or_else(unavailable)?;
    let is_wsl = release.to_ascii_lowercase().contains("microsoft");
    let uptime_seconds = read("/proc/uptime")
        .as_deref()
        .and_then(|s| number(s.split_ascii_whitespace().next()?));
    let load_average = read("/proc/loadavg").as_deref().and_then(|s| {
        let mut f = s.split_ascii_whitespace();
        Some([number(f.next()?)?, number(f.next()?)?, number(f.next()?)?])
    });
    let server_pid = std::process::id();
    let server = stat(server_pid).ok_or_else(unavailable)?;
    let page = u64::try_from(rustix::param::page_size())
        .ok()
        .filter(|v| *v > 0)
        .ok_or_else(unavailable)?;
    let server_rss_bytes = server.rss_pages.checked_mul(page).and_then(bounded_u64);
    let physical_cpu_count = read("/proc/cpuinfo").as_deref().and_then(physical_cpus);
    let system = System {
        version: 1,
        sampled_at_ms,
        cpu_percent: None,
        cpu_count,
        physical_cpu_count,
        memory_total_bytes,
        memory_available_bytes,
        server_rss_bytes,
        uptime_seconds,
        load_average,
        hostname,
        is_wsl,
    };
    if !include_processes {
        return Ok(Sample {
            system,
            cpu,
            at,
            processes: None,
            partial: false,
            server_start: server.start,
            proofs: Vec::new(),
        });
    }

    let mut verified = BTreeMap::new();
    let mut partial = memory_invalid;
    for root in roots {
        context.ensure_live()?;
        match root.probe.resource_root_identity(context.deadline()) {
            Ok((pid, start)) if pid == root.pid => {
                verified.insert(pid, (start, root.pane));
            }
            _ => partial = true,
        }
    }
    let mut all = BTreeMap::new();
    let entries = std::fs::read_dir("/proc").map_err(|_| unavailable())?;
    for (index, entry) in entries.enumerate() {
        if index >= PID_LIMIT {
            partial = true;
            break;
        }
        if index % 32 == 0 {
            context.ensure_live()?;
        }
        let Ok(entry) = entry else {
            partial = true;
            continue;
        };
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|p| *p > 0)
        else {
            continue;
        };
        if let Some(row) = stat(pid) {
            all.insert(pid, row);
        } else {
            partial = true;
        }
    }
    // Server and owned roots are mandatory candidates even if enumeration hit its cap.
    all.insert(server.pid, server.clone());
    for &pid in verified.keys() {
        if let Some(row) = stat(pid) {
            all.insert(pid, row);
        }
    }
    let mut selected = vec![OwnedStat {
        stat: server.clone(),
        pane: None,
    }];
    let mut stable = BTreeMap::new();
    let root_pids: BTreeSet<_> = roots.iter().map(|root| root.pid).collect();
    for (index, row) in all.values().enumerate() {
        if index % 32 == 0 {
            context.ensure_live()?;
        }
        if row.pid == server_pid {
            continue;
        }
        if let Some((pane, visited)) = ancestry(row, &all, &root_pids, &verified, &server) {
            if selected.len() == MAX_PROCESSES {
                partial = true;
                break;
            }
            let valid_path = visited.iter().all(|pid| {
                *stable.entry(*pid).or_insert_with(|| {
                    all.get(pid).is_some_and(|before| {
                        stat(*pid).is_some_and(|after| {
                            after.start == before.start && after.parent == before.parent
                        })
                    })
                })
            });
            if valid_path {
                selected.push(OwnedStat {
                    stat: row.clone(),
                    pane,
                });
            } else {
                partial = true;
            }
        }
    }
    for root in roots {
        context.ensure_live()?;
        let stable = root
            .probe
            .resource_root_identity(context.deadline())
            .ok()
            .is_some_and(|(pid, start)| {
                verified
                    .get(&pid)
                    .is_some_and(|(old, pane)| *old == start && *pane == root.pane)
            });
        if !stable {
            selected.retain(|row| row.pane != Some(root.pane));
            partial = true;
        }
    }
    if !stat(server_pid).is_some_and(|after| after.start == server.start) {
        return Err(unavailable());
    }
    let proofs = roots
        .iter()
        .filter_map(|root| {
            verified.iter().find_map(|(pid, (start, pane))| {
                (*pane == root.pane && selected.iter().any(|row| row.pane == Some(*pane)))
                    .then_some((root.pane, root.run, *pid, *start))
            })
        })
        .collect();
    Ok(Sample {
        system,
        cpu,
        at,
        processes: Some(selected),
        partial,
        server_start: server.start,
        proofs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(pid: u32, parent: u32, start: u64) -> Stat {
        Stat {
            pid,
            parent,
            name: "test".into(),
            ticks: 0,
            start,
            threads: 1,
            rss_pages: 0,
        }
    }
    #[test]
    fn ancestry_excludes_unowned_cycles_reused_roots_and_newer_parents() {
        let server = row(10, 1, 5);
        let pane = uuid::Uuid::from_u128(7);
        let root = row(11, 10, 7);
        let child = row(12, 11, 9);
        let mut all = BTreeMap::from([(10, server.clone()), (11, root), (12, child.clone())]);
        let roots = BTreeSet::from([11]);
        let mut verified = BTreeMap::from([(11, (7, pane))]);
        assert_eq!(
            ancestry(&child, &all, &roots, &verified, &server)
                .unwrap()
                .0,
            Some(pane)
        );
        verified.insert(11, (8, pane));
        assert!(ancestry(&child, &all, &roots, &verified, &server).is_none());
        verified.clear();
        assert!(ancestry(&child, &all, &roots, &verified, &server).is_none());
        all.insert(11, row(11, 12, 7));
        assert!(ancestry(&child, &all, &BTreeSet::new(), &verified, &server).is_none());
        all.insert(11, row(11, 10, 10));
        assert!(ancestry(&child, &all, &BTreeSet::new(), &verified, &server).is_none());
    }
    #[test]
    fn physical_topology_is_not_guessed_when_ids_are_missing() {
        assert_eq!(
            physical_cpus(
                "processor: 0\nphysical id: 0\ncore id: 2\n\nprocessor: 1\nphysical id: 0\ncore id: 2\n"
            ),
            Some(1)
        );
        assert_eq!(physical_cpus("processor: 0\n"), None);
        assert_eq!(number("NaN"), None);
        assert_eq!(clean_hostname("host\n"), Some("host".into()));
        assert_eq!(clean_hostname("bad\u{1}name\n"), None);
    }
}

#[cfg(target_os = "linux")]
pub(super) fn verify(
    context: &Context,
    sample: &Sample,
    roots: &[ResourceRoot],
) -> Result<BTreeSet<uuid::Uuid>> {
    context.ensure_live()?;
    if !stat(std::process::id()).is_some_and(|now| now.start == sample.server_start) {
        return Err(unavailable());
    }
    let mut valid = BTreeSet::new();
    for root in roots {
        context.ensure_live()?;
        if !root.binding.is_current() {
            continue;
        }
        if let Some((_, _, pid, start)) = sample
            .proofs
            .iter()
            .find(|(pane, run, _, _)| *pane == root.pane && *run == root.run)
            && root.probe.resource_root_identity(context.deadline()).ok() == Some((*pid, *start))
        {
            valid.insert(root.pane);
        }
    }
    Ok(valid)
}

#[cfg(not(target_os = "linux"))]
pub(super) fn sample(
    context: &Context,
    _roots: &[ResourceRoot],
    include_processes: bool,
) -> Result<Sample> {
    context.ensure_live()?;
    let sampled_at_ms = u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| unavailable())?
            .as_millis(),
    )
    .ok()
    .and_then(bounded_u64)
    .ok_or_else(unavailable)?;
    let at = Instant::now();
    let cpu_count = std::thread::available_parallelism()
        .ok()
        .and_then(|n| u32::try_from(n.get()).ok());
    #[cfg(windows)]
    let hostname = std::env::var("COMPUTERNAME")
        .ok()
        .and_then(|v| clean_hostname(&v));
    #[cfg(all(unix, not(target_os = "linux")))]
    let hostname = nix::unistd::gethostname()
        .ok()
        .and_then(|v| v.into_string().ok())
        .and_then(|v| clean_hostname(&v));
    #[cfg(not(any(windows, unix)))]
    let hostname = None;
    #[cfg(windows)]
    let (memory_total_bytes, memory_available_bytes, uptime_seconds, load_average, cpu) = {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::SystemInformation::{
            GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
        };
        use windows_sys::Win32::System::Threading::GetSystemTimes;
        let mut mem: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        mem.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        let (total, avail) = if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
            (bounded_u64(mem.ullTotalPhys), bounded_u64(mem.ullAvailPhys))
        } else {
            (None, None)
        };
        let uptime = Some((unsafe { GetTickCount64() } as f64) / 1000.0);
        let mut idle: FILETIME = unsafe { std::mem::zeroed() };
        let mut kernel: FILETIME = unsafe { std::mem::zeroed() };
        let mut user: FILETIME = unsafe { std::mem::zeroed() };
        let ft = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | (f.dwLowDateTime as u64);
        let cpu = if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0 {
            let idle_v = ft(idle);
            let kernel_v = ft(kernel);
            let user_v = ft(user);
            Cpu::from_windows(user_v, kernel_v.saturating_sub(idle_v), idle_v)
        } else {
            None
        };
        (total, avail, uptime, None, cpu)
    };
    #[cfg(target_os = "macos")]
    let (memory_total_bytes, memory_available_bytes, uptime_seconds, load_average, cpu) = {
        let mut memsize: u64 = 0;
        let mut len = std::mem::size_of::<u64>();
        let total = if unsafe {
            nix::libc::sysctlbyname(
                c"hw.memsize".as_ptr(),
                (&mut memsize as *mut u64).cast(),
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        } == 0
        {
            bounded_u64(memsize)
        } else {
            None
        };
        let mut boottime: nix::libc::timeval = unsafe { std::mem::zeroed() };
        let mut bt_len = std::mem::size_of::<nix::libc::timeval>();
        let uptime = if unsafe {
            nix::libc::sysctlbyname(
                c"kern.boottime".as_ptr(),
                (&mut boottime as *mut nix::libc::timeval).cast(),
                &mut bt_len,
                std::ptr::null_mut(),
                0,
            )
        } == 0
            && boottime.tv_sec > 0
        {
            let now_secs = (sampled_at_ms as f64) / 1000.0;
            let boot_secs = boottime.tv_sec as f64 + (boottime.tv_usec as f64) / 1_000_000.0;
            Some((now_secs - boot_secs).max(0.0))
        } else {
            None
        };
        let mut avgs = [0.0f64; 3];
        let load = if unsafe { nix::libc::getloadavg(avgs.as_mut_ptr(), 3) } == 3
            && avgs.iter().all(|v| v.is_finite() && *v >= 0.0)
        {
            Some(avgs)
        } else {
            None
        };
        (total, None, uptime, load, None)
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let (memory_total_bytes, memory_available_bytes, uptime_seconds, load_average, cpu) =
        (None, None, None, None, None);
    let system = System {
        version: 1,
        sampled_at_ms,
        cpu_percent: None,
        cpu_count,
        physical_cpu_count: None,
        memory_total_bytes,
        memory_available_bytes,
        server_rss_bytes: None,
        uptime_seconds,
        load_average,
        hostname,
        is_wsl: false,
    };
    Ok(Sample {
        system,
        cpu,
        at,
        processes: include_processes.then(Vec::new),
        partial: false,
        server_start: 0,
        proofs: Vec::new(),
    })
}

#[cfg(not(target_os = "linux"))]
pub(super) fn verify(
    context: &Context,
    _sample: &Sample,
    _roots: &[ResourceRoot],
) -> Result<BTreeSet<uuid::Uuid>> {
    context.ensure_live()?;
    Ok(BTreeSet::new())
}
