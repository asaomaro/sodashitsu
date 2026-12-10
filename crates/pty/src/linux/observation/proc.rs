use super::{E, Result};
use rustix::{
    fd::OwnedFd,
    fs::{self, AtFlags, Mode, OFlags},
    process::{self, Pid},
};
use std::{
    collections::BTreeSet,
    io::Read,
    os::fd::AsFd,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const FILE_BYTES: usize = 4096;
pub(super) const PROCESS_LIMIT: usize = 32;
// Codex with its Node launcher and MCP can use 64 threads with 24 available CPUs.
pub(super) const THREAD_LIMIT: usize = 128;
pub(super) const DEPTH_LIMIT: usize = 8;
pub(super) struct Budget<'a> {
    deadline: Instant,
    closed: &'a AtomicBool,
    bytes: usize,
    processes: usize,
    threads: usize,
}
impl<'a> Budget<'a> {
    pub fn new(deadline: Instant, closed: &'a AtomicBool) -> Self {
        Self {
            deadline: deadline.min(Instant::now() + Duration::from_secs(1)),
            closed,
            bytes: 0,
            processes: 0,
            threads: 0,
        }
    }
    pub fn check(&self) -> Result<()> {
        if self.closed.load(Ordering::Acquire) {
            Err(E::Closed)
        } else if Instant::now() >= self.deadline {
            Err(E::Deadline)
        } else {
            Ok(())
        }
    }
    fn charge(&mut self, n: usize) -> Result<()> {
        self.check()?;
        self.bytes = self.bytes.checked_add(n).ok_or(E::Limit)?;
        if self.bytes > 128 * 1024 {
            Err(E::Limit)
        } else {
            Ok(())
        }
    }
}
fn openat(fd: impl AsFd, path: &str, directory: bool) -> Result<OwnedFd> {
    fs::openat(
        fd,
        path,
        OFlags::RDONLY
            | OFlags::CLOEXEC
            | OFlags::NOFOLLOW
            | OFlags::NONBLOCK
            | if directory {
                OFlags::DIRECTORY
            } else {
                OFlags::empty()
            },
        Mode::empty(),
    )
    .map_err(|_| E::Unavailable)
}
fn content(dir: impl AsFd, name: &str, budget: &mut Budget<'_>) -> Result<Vec<u8>> {
    budget.check()?;
    let fd = openat(dir, name, false)?;
    let mut output = Vec::new();
    std::fs::File::from(fd)
        .take((FILE_BYTES + 1) as u64)
        .read_to_end(&mut output)
        .map_err(|_| E::Unavailable)?;
    budget.charge(output.len())?;
    if output.len() > FILE_BYTES {
        return Err(E::Limit);
    }
    Ok(output)
}
fn parse_pane_environment(bytes: &[u8]) -> Result<[std::ffi::OsString; 4]> {
    const LIMIT: usize = 64 * 1024;
    const KEYS: [&[u8]; 4] = [
        b"SODA_PANE_SOCKET",
        b"SODA_PANE_ID",
        b"SODA_PANE_RUN_ID",
        b"SODA_PANE_CAPABILITY",
    ];
    if bytes.len() > LIMIT || bytes.last() != Some(&0) {
        return Err(E::Limit);
    }
    let mut values: [Option<std::ffi::OsString>; 4] = Default::default();
    for field in bytes.split(|b| *b == 0).filter(|s| !s.is_empty()) {
        let Some(eq) = field.iter().position(|b| *b == b'=') else {
            return Err(E::Unavailable);
        };
        if let Some(i) = KEYS.iter().position(|key| *key == &field[..eq]) {
            if values[i].is_some() || eq + 1 == field.len() {
                return Err(E::Unavailable);
            }
            let text = std::str::from_utf8(&field[eq + 1..]).map_err(|_| E::Unavailable)?;
            values[i] = Some(std::ffi::OsString::from(text));
        }
    }
    let [Some(a), Some(b), Some(c), Some(d)] = values else {
        return Err(E::Unavailable);
    };
    Ok([a, b, c, d])
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Stat {
    pub pid: u32,
    pub ppid: u32,
    pub pgrp: u32,
    pub session: u32,
    pub tty: i32,
    pub start: u64,
}
impl Stat {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let left = bytes
            .iter()
            .position(|b| *b == b'(')
            .ok_or(E::Unavailable)?;
        let right = bytes
            .iter()
            .rposition(|b| *b == b')')
            .ok_or(E::Unavailable)?;
        if left == 0 || right <= left {
            return Err(E::Unavailable);
        }
        let pid = std::str::from_utf8(&bytes[..left])
            .map_err(|_| E::Unavailable)?
            .trim()
            .parse()
            .map_err(|_| E::Unavailable)?;
        let rest = std::str::from_utf8(&bytes[right + 1..]).map_err(|_| E::Unavailable)?;
        let f: Vec<_> = rest.split_ascii_whitespace().take(21).collect();
        if f.len() < 20 || ["Z", "X", "x", "T", "t"].contains(&f[0]) {
            return Err(E::Unavailable);
        }
        let number = |n: usize| f[n].parse::<u32>().map_err(|_| E::Unavailable);
        let result = Self {
            pid,
            ppid: number(1)?,
            pgrp: number(2)?,
            session: number(3)?,
            tty: f[4].parse().map_err(|_| E::Unavailable)?,
            start: f[19].parse().map_err(|_| E::Unavailable)?,
        };
        if result.pid == 0 || result.session == 0 || result.pgrp == 0 {
            return Err(E::Unavailable);
        }
        Ok(result)
    }
    pub fn same_terminal(&self, other: &Self) -> bool {
        self.session == other.session && self.tty != 0 && self.tty == other.tty
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Identity {
    directory_dev: u64,
    directory_ino: u64,
    exe_dev: u64,
    exe_ino: u64,
}

pub(crate) struct Root {
    process: Arc<Process>,
}
impl Root {
    pub(super) fn capture(pid: u32, budget: &mut Budget<'_>) -> Result<Self> {
        let process = Process::open(pid, budget)?;
        if process.stat.session != pid || process.stat.tty == 0 {
            return Err(E::Unavailable);
        }
        Ok(Self {
            process: Arc::new(process),
        })
    }
    pub(super) fn check(&self, budget: &mut Budget<'_>) -> Result<()> {
        // A session leader may exec another program without losing ownership of this PTY.
        // Its birth/directory remain pinned; executable changes belong to the sampled agent.
        let now = Stat::parse(&content(&self.process.dir, "stat", budget)?)?;
        if now != self.process.stat {
            return Err(E::Changed);
        }
        budget.check()
    }
    pub(super) fn stat(&self) -> &Stat {
        &self.process.stat
    }
    pub(super) fn process(&self) -> Arc<Process> {
        self.process.clone()
    }
    pub(super) fn current(&self, budget: &mut Budget<'_>) -> Result<Arc<Process>> {
        self.check(budget)?;
        let dir = self.process.dir.try_clone().map_err(|_| E::Unavailable)?;
        let current = Process::from_directory(dir, self.process.stat.pid, budget)?;
        if current.stat != self.process.stat {
            return Err(E::Changed);
        }
        Ok(Arc::new(current))
    }
}
pub(super) struct Process {
    dir: OwnedFd,
    pub stat: Stat,
    pub identity: Identity,
}
impl Process {
    pub fn open(pid: u32, budget: &mut Budget<'_>) -> Result<Self> {
        budget.check()?;
        let dir = fs::open(
            format!("/proc/{pid}"),
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|_| E::Unavailable)?;
        Self::from_directory(dir, pid, budget)
    }
    fn from_directory(dir: OwnedFd, pid: u32, budget: &mut Budget<'_>) -> Result<Self> {
        budget.check()?;
        budget.processes += 1;
        if budget.processes > PROCESS_LIMIT {
            return Err(E::Limit);
        }
        let stat = Stat::parse(&content(&dir, "stat", budget)?)?;
        if stat.pid != pid {
            return Err(E::Changed);
        }
        let metadata = fs::fstat(&dir).map_err(|_| E::Unavailable)?;
        let exe = fs::statat(&dir, "exe", AtFlags::empty()).map_err(|_| E::Unavailable)?;
        budget.check()?;
        Ok(Self {
            dir,
            stat,
            identity: Identity {
                directory_dev: metadata.st_dev,
                directory_ino: metadata.st_ino,
                exe_dev: exe.st_dev,
                exe_ino: exe.st_ino,
            },
        })
    }
    pub fn check(&self, budget: &mut Budget<'_>) -> Result<()> {
        let now = Stat::parse(&content(&self.dir, "stat", budget)?)?;
        self.check_executable()?;
        budget.check()?;
        if now != self.stat {
            return Err(E::Changed);
        }
        Ok(())
    }
    pub fn pane_environment(&self, budget: &mut Budget<'_>) -> Result<[std::ffi::OsString; 4]> {
        const LIMIT: usize = 64 * 1024;
        let uid = rustix::process::geteuid().as_raw();
        let same_uid = || {
            fs::fstat(&self.dir)
                .map(|s| s.st_uid == uid)
                .unwrap_or(false)
        };
        if !same_uid() {
            return Err(E::Changed);
        }
        self.check(budget)?;
        let fd = openat(&self.dir, "environ", false)?;
        let mut bytes = Vec::new();
        std::fs::File::from(fd)
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| E::Unavailable)?;
        budget.charge(bytes.len())?;
        let values = parse_pane_environment(&bytes)?;
        self.check(budget)?;
        if !same_uid() {
            return Err(E::Changed);
        }
        Ok(values)
    }

    pub fn check_same_uid(&self, budget: &mut Budget<'_>) -> Result<()> {
        self.check(budget)?;
        let owner = fs::fstat(&self.dir).map_err(|_| E::Unavailable)?.st_uid;
        if owner != rustix::process::geteuid().as_raw() {
            return Err(E::Changed);
        }
        budget.check()
    }

    pub fn check_executable(&self) -> Result<()> {
        // The pinned proc directory continues to name this birth, even if the PID is reused.
        let stat = fs::statat(&self.dir, "exe", AtFlags::empty()).map_err(|_| E::Unavailable)?;
        self.check_executable_stat(&stat)
    }

    fn check_executable_stat(&self, stat: &fs::Stat) -> Result<()> {
        if stat.st_dev != self.identity.exe_dev || stat.st_ino != self.identity.exe_ino {
            return Err(E::Changed);
        }
        Ok(())
    }

    /// Keep the inode alive even if the actor execs and its original file is removed.
    /// This must run in the bounded worker, where following the proc link is allowed.
    pub fn pin_executable(&self) -> Result<OwnedFd> {
        let fd = fs::openat(
            &self.dir,
            "exe",
            OFlags::PATH | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|_| E::Unavailable)?;
        let stat = fs::fstat(&fd).map_err(|_| E::Unavailable)?;
        self.check_executable_stat(&stat)?;
        Ok(fd)
    }

    pub fn same_birth(&self, other: &Self) -> bool {
        self.identity.directory_dev == other.identity.directory_dev
            && self.identity.directory_ino == other.identity.directory_ino
            && self.stat.pid == other.stat.pid
            && self.stat.start == other.stat.start
    }

    pub fn in_group(&self, group: u32) -> bool {
        self.stat.pgrp == group
            && i32::try_from(self.stat.pid)
                .ok()
                .and_then(Pid::from_raw)
                .and_then(|pid| process::getpgid(Some(pid)).ok())
                .is_some_and(|current| current.as_raw_pid() as u32 == group)
            && fs::readlinkat_raw(&self.dir, "exe", &mut [0; 1][..]).is_ok()
    }

    pub fn children(&self, budget: &mut Budget<'_>) -> Result<Vec<u32>> {
        budget.check()?;
        let task = openat(&self.dir, "task", true)?;
        let mut entries = fs::Dir::new(task).map_err(|_| E::Unavailable)?;
        let mut children = BTreeSet::new();
        let mut seen = false;
        while let Some(entry) = entries.read() {
            budget.check()?;
            let entry = entry.map_err(|_| E::Unavailable)?;
            let name = entry.file_name().to_bytes();
            if name == b"." || name == b".." {
                continue;
            }
            seen = true;
            budget.threads += 1;
            if budget.threads > THREAD_LIMIT {
                return Err(E::Limit);
            }
            budget.charge(name.len() + 24)?;
            let tid = std::str::from_utf8(name).map_err(|_| E::Unavailable)?;
            if tid.is_empty() || !tid.bytes().all(|b| b.is_ascii_digit()) {
                return Err(E::Changed);
            }
            let bytes = content(&self.dir, &format!("task/{tid}/children"), budget)?;
            let text = std::str::from_utf8(&bytes).map_err(|_| E::Unavailable)?;
            for value in text.split_ascii_whitespace() {
                let pid: u32 = value.parse().map_err(|_| E::Unavailable)?;
                if pid == 0 {
                    return Err(E::Changed);
                }
                children.insert(pid);
                if children.len() > PROCESS_LIMIT {
                    return Err(E::Limit);
                }
            }
        }
        if !seen {
            return Err(E::Unavailable);
        }
        Ok(children.into_iter().collect())
    }
    pub fn working_directory(&self, budget: &mut Budget<'_>) -> Result<std::path::PathBuf> {
        use std::os::unix::ffi::OsStrExt as _;

        budget.check()?;
        let mut link = [0u8; FILE_BYTES + 1];
        let length =
            fs::readlinkat_raw(&self.dir, "cwd", &mut link[..]).map_err(|_| E::Unavailable)?;
        budget.charge(length)?;
        if length > FILE_BYTES {
            return Err(E::Limit);
        }
        let bytes = &link[..length];
        if !bytes.starts_with(b"/") {
            return Err(E::Unavailable);
        }
        let path = std::path::PathBuf::from(std::ffi::OsStr::from_bytes(bytes));
        if bytes.ends_with(b" (deleted)") {
            let actual =
                fs::statat(&self.dir, "cwd", AtFlags::empty()).map_err(|_| E::Unavailable)?;
            let named = fs::stat(&path).map_err(|_| E::Unavailable)?;
            budget.check()?;
            if (actual.st_dev, actual.st_ino) != (named.st_dev, named.st_ino) {
                return Err(E::Unavailable);
            }
        }
        Ok(path)
    }

    pub fn open_working_directory(&self, budget: &mut Budget<'_>) -> Result<OwnedFd> {
        budget.check()?;
        fs::openat(
            &self.dir,
            "cwd",
            OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|_| E::Unavailable)
    }

    pub fn arguments(&self, budget: &mut Budget<'_>) -> Result<Vec<Vec<u8>>> {
        let bytes = content(&self.dir, "cmdline", budget)?;
        if bytes.is_empty() || !bytes.ends_with(&[0]) {
            return Err(E::Changed);
        }
        let args = bytes[..bytes.len() - 1]
            .split(|b| *b == 0)
            .map(|arg| arg.to_vec())
            .collect::<Vec<_>>();
        self.check(budget)?;
        Ok(args)
    }
    pub fn executable_matches(&self, path: &std::path::Path) -> bool {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path)
            .is_ok_and(|m| m.dev() == self.identity.exe_dev && m.ino() == self.identity.exe_ino)
    }
    pub fn names(&self, budget: &mut Budget<'_>) -> Result<Names> {
        budget.check()?;
        let mut link = [0u8; FILE_BYTES + 1];
        let len =
            fs::readlinkat_raw(&self.dir, "exe", &mut link[..]).map_err(|_| E::Unavailable)?;
        budget.charge(len)?;
        if len > FILE_BYTES {
            return Err(E::Limit);
        }
        let exe = &link[..len];
        if exe.ends_with(b" (deleted)") {
            return Err(E::Unavailable);
        }
        let executable = basename(exe);
        // Read through EOF, or one byte beyond the budget, without assuming a short read is EOF.
        let fd = openat(&self.dir, "cmdline", false)?;
        let mut bytes = Vec::new();
        std::fs::File::from(fd)
            .take((FILE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| E::Unavailable)?;
        budget.charge(bytes.len())?;
        let complete = bytes.len() <= FILE_BYTES;
        let prefix = &bytes[..bytes.len().min(FILE_BYTES)];
        let end = prefix.iter().position(|b| *b == 0).ok_or(E::Limit)?;
        let argv0 = basename(&prefix[..end]);
        let raw = content(&self.dir, "stat", budget)?;
        let left = raw.iter().position(|b| *b == b'(').ok_or(E::Unavailable)?;
        let right = raw.iter().rposition(|b| *b == b')').ok_or(E::Unavailable)?;
        let comm = if right > left {
            std::str::from_utf8(&raw[left + 1..right])
                .ok()
                .map(str::to_owned)
        } else {
            None
        };
        let runtime_wrapper =
            super::wrapper::identify_with_eof(exe, prefix, comm.as_deref(), complete);
        self.check(budget)?;
        Ok(Names {
            executable,
            argv0,
            comm,
            runtime_wrapper,
        })
    }
}
fn basename(bytes: &[u8]) -> Option<String> {
    let name = bytes.rsplit(|b| *b == b'/').next()?;
    let text = std::str::from_utf8(name).ok()?;
    (!text.is_empty() && !text.chars().any(char::is_control)).then(|| text.to_owned())
}
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Names {
    pub executable: Option<String>,
    pub argv0: Option<String>,
    pub comm: Option<String>,
    pub runtime_wrapper: Option<crate::RuntimeWrapper>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_environment_rejects_missing_duplicate_empty_and_malformed() {
        let good = b"UNRELATED=x\0SODA_PANE_SOCKET=s\0SODA_PANE_ID=p\0SODA_PANE_RUN_ID=r\0SODA_PANE_CAPABILITY=c\0";
        let result = parse_pane_environment(good).unwrap();
        assert_eq!(
            result.map(|v| v.into_string().unwrap()),
            ["s", "p", "r", "c"]
        );
        assert!(parse_pane_environment(&good[..good.len() - 1]).is_err());
        assert!(parse_pane_environment(b"SODA_PANE_SOCKET=s\0").is_err());
        let mut duplicate = good.to_vec();
        duplicate.extend_from_slice(b"SODA_PANE_ID=q\0");
        assert!(parse_pane_environment(&duplicate).is_err());
        let empty =
            b"SODA_PANE_SOCKET=\0SODA_PANE_ID=p\0SODA_PANE_RUN_ID=r\0SODA_PANE_CAPABILITY=c\0";
        assert!(parse_pane_environment(empty).is_err());
        let invalid =
            b"SODA_PANE_SOCKET=\xff\0SODA_PANE_ID=p\0SODA_PANE_RUN_ID=r\0SODA_PANE_CAPABILITY=c\0";
        assert!(parse_pane_environment(invalid).is_err());
        let mut oversized = good.to_vec();
        oversized.resize(64 * 1024 + 1, 0);
        assert!(parse_pane_environment(&oversized).is_err());
        let mut malformed = good.to_vec();
        malformed.extend_from_slice(b"badfield\0");
        assert!(parse_pane_environment(&malformed).is_err());
    }
    #[test]
    fn cooperative_budget_is_global_capped_and_checks_actual_close() {
        let closed = AtomicBool::new(false);
        let mut budget = Budget::new(Instant::now() + Duration::from_secs(600), &closed);
        assert!(budget.deadline <= Instant::now() + Duration::from_secs(1));
        budget.charge(64 * 1024).unwrap();
        budget.charge(64 * 1024).unwrap();
        assert_eq!(budget.charge(1), Err(E::Limit));
        let budget = Budget::new(Instant::now() - Duration::from_millis(1), &closed);
        assert_eq!(budget.check(), Err(E::Deadline));
        let budget = Budget::new(Instant::now() + Duration::from_secs(1), &closed);
        closed.store(true, Ordering::Release);
        assert_eq!(budget.check(), Err(E::Closed));
    }
    #[test]
    fn session_tty_and_birth_are_distinct_identity_materials() {
        let value = Stat {
            pid: 42,
            ppid: 12,
            pgrp: 42,
            session: 42,
            tty: 34816,
            start: 10,
        };
        assert!(value.same_terminal(&value));
        assert!(!value.same_terminal(&Stat {
            session: 43,
            ..value
        }));
        assert!(!value.same_terminal(&Stat {
            tty: 34817,
            ..value
        }));
        assert!(!Stat { tty: 0, ..value }.same_terminal(&Stat { tty: 0, ..value }));
        assert!(value != Stat { start: 11, ..value });
    }
}
