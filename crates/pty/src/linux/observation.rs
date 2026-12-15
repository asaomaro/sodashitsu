//! Owned read-only OS evidence. No arbitrary-PID constructor or signal capability.
pub(super) mod proc;
mod wrapper;
use super::{Pty, SharedMaster};
use crate::{ForegroundStamp, ObservationError as E};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
type Result<T> = std::result::Result<T, E>;

#[derive(Clone)]
pub struct ObservationProbe {
    pid: u32,
    master: SharedMaster,
    closed: Arc<AtomicBool>,
    root: Arc<OnceLock<Arc<proc::Root>>>,
    output: Arc<super::io::Counters>,
    native_launch_image: Option<ProcessImage>,
}
impl ObservationProbe {
    /// The owned PTY root's PID and birth ticks, without foreground or input authority.
    pub fn resource_root_identity(&self, deadline: Instant) -> Result<(u32, u64)> {
        let _master = self.master()?;
        let mut budget = proc::Budget::new(deadline, &self.closed);
        let root = match self.root.get() {
            Some(root) => root.clone(),
            None => {
                let root = Arc::new(proc::Root::capture(self.pid, &mut budget)?);
                let _ = self.root.set(root);
                self.root.get().ok_or(E::Unavailable)?.clone()
            }
        };
        root.check(&mut budget)?;
        Ok((root.stat().pid, root.stat().start))
    }
    pub(super) fn new(pty: &Pty) -> Self {
        Self {
            pid: pty.pid,
            master: pty.master.clone(),
            closed: pty.closed.clone(),
            root: pty.observation_root.clone(),
            output: pty.counters.clone(),
            native_launch_image: pty.native_launch_image.clone(),
        }
    }
    pub fn native_launch_image(&self) -> Option<ProcessImage> {
        self.native_launch_image.clone()
    }
    fn master(&self) -> Result<Arc<super::Master>> {
        if self.closed.load(Ordering::Acquire) {
            return Err(E::Closed);
        }
        self.master
            .lock()
            .map_err(|_| E::Unavailable)?
            .clone()
            .ok_or(E::Closed)
    }
    pub fn foreground(&self) -> Result<ForegroundStamp> {
        let master = self.master()?;
        let pid = rustix::termios::tcgetpgrp(master.get_ref())
            .map_err(|_| E::Unavailable)?
            .as_raw_pid();
        if self.closed.load(Ordering::Acquire) {
            return Err(E::Closed);
        }
        Ok(ForegroundStamp(pid as u32))
    }

    pub fn geometry(&self) -> Result<crate::Geometry> {
        let master = self.master()?;
        super::owned::geometry(&master).map_err(|_| E::Unavailable)
    }

    pub fn output_sequence(&self) -> Result<u64> {
        if self.closed.load(Ordering::Acquire) {
            return Err(E::Closed);
        }
        self.output
            .output_epoch
            .try_lock()
            .map(|value| *value)
            .map_err(|_| E::Unavailable)
    }

    pub fn root_shell_directory(&self, deadline: Instant) -> Result<ProcessDirectory> {
        let sample = self.sample(deadline)?;
        self.root_shell_from_sample(&sample)?
            .pin_directory(deadline)
    }

    fn root_shell_from_sample<'a>(
        &self,
        sample: &'a ObservationSample,
    ) -> Result<&'a ProcessObservation> {
        let [root] = sample.processes.as_slice() else {
            return Err(E::Changed);
        };
        if sample.foreground != ForegroundStamp(self.pid)
            || root.pid() != self.pid
            || !root.executable_name().is_some_and(posix_shell_name)
        {
            return Err(E::Changed);
        }
        Ok(root)
    }

    /// Pin the singleton shell's directory and executable from the same sample.
    pub fn root_shell_evidence(
        &self,
        deadline: Instant,
    ) -> Result<(ProcessDirectory, ProcessImage)> {
        let mut sample = self.sample(deadline)?;
        let directory = self
            .root_shell_from_sample(&sample)?
            .pin_directory(deadline)?;
        sample.pin_images(deadline)?;
        self.root_shell_from_sample(&sample)?;
        let mut root = sample
            .into_processes()
            .into_iter()
            .next()
            .ok_or(E::Changed)?;
        let image = root.take_input_image().ok_or(E::Changed)?;
        Ok((directory, image))
    }

    /// A distinct foreground group identifies one job. The root shell group
    /// may run several commands without changing groups when job control is off.
    /// Distinguishes a known different foreground job from an unavailable PTY.
    pub fn foreground_job_matches(&self, group: u32) -> Result<bool> {
        Ok(group != self.pid && self.foreground()? == ForegroundStamp(group))
    }

    /// Root-only report evidence. No /proc access; None means a non-root job.
    pub fn cached_report_root_status(&self, process: &ProcessObservation) -> Result<Option<bool>> {
        let b = process.process.stat;
        if b.pid != self.pid {
            return Ok(None);
        }
        let root = self.root.get().ok_or(E::Unavailable)?;
        let a = root.stat();
        if b.pgrp != self.pid
            || b.session != self.pid
            || a.pid != b.pid
            || a.start != b.start
            || !a.same_terminal(&b)
        {
            return Ok(Some(false));
        }
        Ok(Some(self.foreground()? == ForegroundStamp(self.pid)))
    }

    pub fn has_foreground_job(&self, group: u32) -> bool {
        group != self.pid && self.foreground() == Ok(ForegroundStamp(group))
    }

    pub fn has_root_foreground(&self) -> bool {
        self.foreground() == Ok(ForegroundStamp(self.pid))
    }
    fn capture_foreground(&self, budget: &mut proc::Budget<'_>) -> Result<OwnedForeground> {
        budget.check()?;
        let root = match self.root.get() {
            Some(root) => root.clone(),
            None => {
                let root = Arc::new(proc::Root::capture(self.pid, budget)?);
                budget.check()?;
                let _ = self.root.set(root);
                self.root.get().ok_or(E::Unavailable)?.clone()
            }
        };
        root.check(budget)?;
        let foreground = self.foreground()?;
        let mut found = BTreeMap::new();
        found.insert(self.pid, root.current(budget)?);
        let leader = proc::Process::open(foreground.0, budget)?;
        if !leader.stat.same_terminal(root.stat()) || leader.stat.pgrp != foreground.0 {
            return Err(E::Changed);
        }
        let leader = Arc::new(leader);
        found.insert(foreground.0, leader.clone());
        // Verify ancestry without inspecting unrelated /proc entries.
        let mut current = leader.clone();
        let mut ancestors = BTreeSet::new();
        while current.stat.pid != self.pid {
            if !ancestors.insert(current.stat.pid)
                || current.stat.ppid == 0
                || ancestors.len() > proc::PROCESS_LIMIT
            {
                return Err(E::Changed);
            }
            let parent = if let Some(p) = found.get(&current.stat.ppid) {
                p.clone()
            } else {
                let p = Arc::new(proc::Process::open(current.stat.ppid, budget)?);
                if found.len() >= proc::PROCESS_LIMIT {
                    return Err(E::Limit);
                }
                found.insert(p.stat.pid, p.clone());
                p
            };
            if !parent.stat.same_terminal(root.stat()) {
                return Err(E::Changed);
            }
            current = parent;
        }
        Ok(OwnedForeground {
            root,
            foreground,
            leader,
            found,
        })
    }

    fn verify_foreground(
        &self,
        captured: &OwnedForeground,
        budget: &mut proc::Budget<'_>,
    ) -> Result<()> {
        for process in captured.found.values() {
            process.check(budget)?;
        }
        captured.root.check(budget)?;
        if self.foreground()? != captured.foreground {
            return Err(E::Changed);
        }
        budget.check()
    }

    /// The current directory of our foreground group leader. Like observation
    /// sampling, call this in a bounded worker belonging to the owned PTY.
    pub fn working_directory(&self, deadline: Instant) -> Result<std::path::PathBuf> {
        let mut budget = proc::Budget::new(deadline, &self.closed);
        let captured = self.capture_foreground(&mut budget)?;
        let directory = captured.leader.working_directory(&mut budget)?;
        self.verify_foreground(&captured, &mut budget)?;
        Ok(directory)
    }

    /// Blocking: run in the caller's owned worker and retain its lease until actual settlement.
    /// The supplied deadline cannot extend the one-second cooperative budget.
    pub fn sample(&self, deadline: Instant) -> Result<ObservationSample> {
        let mut budget = proc::Budget::new(deadline, &self.closed);
        let mut captured = self.capture_foreground(&mut budget)?;
        let mut queue = VecDeque::from([(captured.leader.clone(), 0)]);
        let mut members = Vec::new();
        let mut visited = BTreeSet::new();
        while let Some((process, depth)) = queue.pop_front() {
            budget.check()?;
            if !visited.insert(process.stat.pid) {
                return Err(E::Changed);
            }
            if !process.stat.same_terminal(captured.root.stat())
                || process.stat.pgrp != captured.foreground.0
            {
                continue;
            }
            process.check(&mut budget)?;
            let children = process.children(&mut budget)?;
            if !children.is_empty() && depth >= proc::DEPTH_LIMIT {
                return Err(E::Limit);
            }
            for pid in children {
                let child = if let Some(p) = captured.found.get(&pid) {
                    p.clone()
                } else {
                    if captured.found.len() >= proc::PROCESS_LIMIT {
                        return Err(E::Limit);
                    }
                    let p = Arc::new(proc::Process::open(pid, &mut budget)?);
                    captured.found.insert(pid, p.clone());
                    p
                };
                if child.stat.ppid != process.stat.pid {
                    return Err(E::Changed);
                }
                queue.push_back((child, depth + 1));
            }
            let names = process.names(&mut budget)?;
            members.push(ProcessObservation {
                process,
                names,
                image: None,
            });
        }
        // Revalidate every admitted identity; process names are never proof of current ownership.
        self.verify_foreground(&captured, &mut budget)?;
        Ok(ObservationSample {
            foreground: captured.foreground,
            root: captured.root,
            processes: members,
            captured_at: Instant::now(),
        })
    }
}

pub fn posix_shell_name(name: &str) -> bool {
    matches!(name, "sh" | "bash" | "dash" | "zsh" | "ksh" | "mksh")
}
struct OwnedForeground {
    root: Arc<proc::Root>,
    foreground: ForegroundStamp,
    leader: Arc<proc::Process>,
    found: BTreeMap<u32, Arc<proc::Process>>,
}

/// Observe only the terminal job ancestry of a PID obtained from a local
/// socket's authenticated peer credentials. The caller owns the time budget.
pub fn reporter_ancestry(peer: u32, deadline: Instant) -> Result<Vec<ProcessObservation>> {
    let closed = AtomicBool::new(false);
    let mut budget = proc::Budget::new(deadline, &closed);
    let mut process = Arc::new(proc::Process::open(peer, &mut budget)?);
    let peer = process.stat;
    let mut ancestors = Vec::new();
    loop {
        if !peer.same_terminal(&process.stat) || process.stat.pgrp != peer.pgrp {
            return Err(E::Changed);
        }
        let names = process.names(&mut budget)?;
        ancestors.push(ProcessObservation {
            process: process.clone(),
            names,
            image: None,
        });
        if process.stat.pid == peer.pgrp {
            break;
        }
        if ancestors.len() >= proc::DEPTH_LIMIT || process.stat.ppid == 0 {
            return Err(E::Limit);
        }
        process = Arc::new(proc::Process::open(process.stat.ppid, &mut budget)?);
    }
    for member in &ancestors {
        member.process.check(&mut budget)?;
    }
    Ok(ancestors)
}

/// Muse and Copilot SessionStart hooks can use another process group. Walk only
/// the actual parent chain in the peer's session and controlling terminal, stopping
/// as soon as the classifier reports any agent or ambiguous identity. This
/// function reads no environment.
pub fn muse_reporter_ancestry(
    peer: u32,
    deadline: Instant,
    mut is_agent_boundary: impl FnMut(&ProcessObservation) -> bool,
) -> Result<Vec<ProcessObservation>> {
    let closed = AtomicBool::new(false);
    let mut budget = proc::Budget::new(deadline, &closed);
    let mut process = Arc::new(proc::Process::open(peer, &mut budget)?);
    let peer = process.stat;
    let mut ancestors = Vec::new();
    loop {
        if !peer.same_terminal(&process.stat) {
            return Err(E::Changed);
        }
        process.check_same_uid(&mut budget)?;
        let names = process.names(&mut budget)?;
        let observed = ProcessObservation {
            process: process.clone(),
            names,
            image: None,
        };
        let boundary = is_agent_boundary(&observed);
        ancestors.push(observed);
        if boundary {
            break;
        }
        if ancestors.len() >= proc::DEPTH_LIMIT
            || process.stat.pid == peer.session
            || process.stat.ppid == 0
        {
            return Err(E::Limit);
        }
        process = Arc::new(proc::Process::open(process.stat.ppid, &mut budget)?);
    }
    for member in &ancestors {
        member.process.check_same_uid(&mut budget)?;
    }
    Ok(ancestors)
}

fn completion_report_arguments(args: &[Vec<u8>]) -> bool {
    args.len() == 5
        && args[1..]
            == [
                b"agent".to_vec(),
                b"report-hook".to_vec(),
                b"--engine".to_vec(),
                b"codex".to_vec(),
            ]
}

#[cfg(test)]
#[test]
fn detached_report_arguments_are_exact() {
    let args =
        ["sodactl", "agent", "report-hook", "--engine", "codex"].map(|s| s.as_bytes().to_vec());
    assert!(completion_report_arguments(&args));
    let mut wrong = args.clone();
    wrong[4] = b"claude".to_vec();
    assert!(!completion_report_arguments(&wrong));
    assert!(!completion_report_arguments(&args[..4]));
    let mut extra = args.to_vec();
    extra.push(b"extra".to_vec());
    assert!(!completion_report_arguments(&extra));
}

#[test]
fn completion_reporter_rejects_non_sodactl_peer_without_probe() {
    let deadline = Instant::now() + std::time::Duration::from_secs(2);
    let err = completion_reporter(std::process::id(), None, deadline).err();
    assert_eq!(err, Some(E::Changed));
}

/// Narrow detached-hook provenance for completion notifications only.
/// Supports both direct Codex (with or without `--no-daemon`, `tty != 0`) and
/// default shared-daemon Codex (`tty == 0` daemon correlated against the pane's
/// unique live foreground `codex` process via `probe`).
pub fn completion_reporter(
    peer: u32,
    probe: Option<&ObservationProbe>,
    deadline: Instant,
) -> Result<(ProcessObservation, std::os::fd::OwnedFd)> {
    let closed = AtomicBool::new(false);
    let mut budget = proc::Budget::new(deadline, &closed);
    let first = Arc::new(proc::Process::open(peer, &mut budget)?);
    let sibling = std::env::current_exe()
        .map_err(|_| E::Unavailable)?
        .with_file_name("sodactl");
    let args = first.arguments(&mut budget)?;
    if !first.executable_matches(&sibling)
        || !completion_report_arguments(&args)
        || first.stat.tty != 0
    {
        return Err(E::Changed);
    }
    let mut executable_pins = vec![first.pin_executable()?];
    let mut chain = vec![first.clone()];
    let mut current = first;
    for _ in 0..=2 {
        if current.stat.ppid == 0 {
            return Err(E::Changed);
        }
        let parent = Arc::new(proc::Process::open(current.stat.ppid, &mut budget)?);
        executable_pins.push(parent.pin_executable()?);
        if parent.stat.tty != 0 {
            let names = parent.names(&mut budget)?;
            if names.executable.as_deref() != Some("codex") {
                return Err(E::Changed);
            }
            chain.push(parent.clone());
            let observed = ProcessObservation {
                process: parent,
                names,
                image: None,
            };
            let pinned = observed.pin_process(deadline)?;
            for item in &chain {
                item.check(&mut budget)?;
            }
            if !chain[0].executable_matches(&sibling) {
                return Err(E::Changed);
            }
            for helper in &chain[1..chain.len() - 1] {
                if !["/bin/sh", "/bin/bash", "/bin/dash"]
                    .iter()
                    .any(|p| helper.executable_matches(std::path::Path::new(p)))
                {
                    return Err(E::Changed);
                }
            }
            drop(executable_pins);
            return Ok((observed, pinned));
        }
        let is_shell = parent.stat.session == current.stat.session
            && parent.stat.pgrp == current.stat.pgrp
            && ["/bin/sh", "/bin/bash", "/bin/dash"]
                .iter()
                .any(|p| parent.executable_matches(std::path::Path::new(p)));
        if !is_shell {
            let names = parent.names(&mut budget)?;
            if names.executable.as_deref() != Some("codex") {
                return Err(E::Changed);
            }
            chain.push(parent.clone());
            for item in &chain {
                item.check(&mut budget)?;
            }
            if !chain[0].executable_matches(&sibling) {
                return Err(E::Changed);
            }
            for helper in &chain[1..chain.len() - 1] {
                if !["/bin/sh", "/bin/bash", "/bin/dash"]
                    .iter()
                    .any(|p| helper.executable_matches(std::path::Path::new(p)))
                {
                    return Err(E::Changed);
                }
            }
            let Some(probe) = probe else {
                return Err(E::Changed);
            };
            let sample = probe.sample(deadline)?;
            let mut foreground_codex = sample.into_processes().into_iter().filter(|p| {
                p.process.stat.tty != 0 && p.names.executable.as_deref() == Some("codex")
            });
            let observed = match (foreground_codex.next(), foreground_codex.next()) {
                (Some(one), None) => one,
                _ => return Err(E::Changed),
            };
            let pinned = observed.pin_process(deadline)?;
            for item in &chain {
                item.check(&mut budget)?;
            }
            drop(executable_pins);
            return Ok((observed, pinned));
        }
        chain.push(parent.clone());
        current = parent;
    }
    Err(E::Limit)
}

pub struct ObservationSample {
    foreground: ForegroundStamp,
    root: Arc<proc::Root>,
    processes: Vec<ProcessObservation>,
    captured_at: Instant,
}
impl ObservationSample {
    /// Pure current-run correlation; never opens a PID or authorizes process control.
    pub fn belongs_to(&self, probe: &ObservationProbe) -> bool {
        !probe.closed.load(Ordering::Acquire)
            && probe
                .root
                .get()
                .is_some_and(|root| Arc::ptr_eq(root, &self.root))
    }
    pub fn foreground(&self) -> ForegroundStamp {
        self.foreground
    }
    pub fn captured_at(&self) -> Instant {
        self.captured_at
    }
    pub fn processes(&self) -> &[ProcessObservation] {
        &self.processes
    }
    /// Pin executable inodes only for input observations in the bounded worker.
    pub fn pin_images(&mut self, deadline: Instant) -> Result<()> {
        for actor in &mut self.processes {
            if Instant::now() >= deadline {
                return Err(E::Deadline);
            }
            actor.image = Some(Arc::new(actor.process.pin_executable()?));
        }
        if Instant::now() >= deadline {
            return Err(E::Deadline);
        }
        Ok(())
    }

    pub fn into_processes(self) -> Vec<ProcessObservation> {
        self.processes
    }
    /// Root/foreground pins cannot become a grant or reconnect a new external PID.
    pub fn same_run_root(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.root, &other.root)
    }
}
/// A pinned observed process birth and executable for a scoped input operation.
#[derive(Clone)]
pub struct ProcessImage {
    process: Arc<proc::Process>,
    // Keeping the original inode open prevents a different image reusing its number.
    _held_executable: Arc<std::os::fd::OwnedFd>,
}

impl ProcessImage {
    pub(super) fn capture_native(
        pid: u32,
        executable: &std::os::fd::OwnedFd,
    ) -> Result<(Arc<proc::Root>, Self)> {
        let closed = AtomicBool::new(false);
        let mut budget =
            proc::Budget::new(Instant::now() + std::time::Duration::from_secs(1), &closed);
        let root = Arc::new(proc::Root::capture(pid, &mut budget)?);
        let process = root.process();
        let pinned = process.pin_executable()?;
        let selected = rustix::fs::fstat(executable).map_err(|_| E::Unavailable)?;
        let actual = rustix::fs::fstat(&pinned).map_err(|_| E::Unavailable)?;
        if (selected.st_dev, selected.st_ino) != (actual.st_dev, actual.st_ino) {
            return Err(E::Changed);
        }
        process.check(&mut budget)?;
        Ok((
            root,
            Self {
                process,
                _held_executable: Arc::new(pinned),
            },
        ))
    }

    /// Compare already captured birth and executable identities without I/O.
    pub fn same_image(&self, other: &Self) -> bool {
        self.process.identity == other.process.identity && self.process.stat == other.process.stat
    }
    pub fn in_group(&self, foreground: ForegroundStamp) -> bool {
        self.process.in_group(foreground.0)
    }

    /// Requires a bounded worker. The lookup can access the image's backing filesystem.
    pub fn executable_matches(&self) -> bool {
        self.process.check_executable().is_ok()
    }

    pub fn executable_status(&self) -> Result<bool> {
        match self.process.check_executable() {
            Ok(()) => Ok(true),
            Err(E::Changed) => Ok(false),
            Err(error) => Err(error),
        }
    }
}

fn muse_resume_arg(args: &[Vec<u8>]) -> Option<String> {
    let mut index = 1;
    let mut id = None;
    let mut model = false;
    let mut effort = false;
    while index < args.len() {
        let arg = std::str::from_utf8(&args[index]).ok()?;
        if arg == "resume" {
            if id.is_some() {
                return None;
            }
            index += 1;
            let value = std::str::from_utf8(args.get(index)?).ok()?;
            if value.len() != 36
                || !value.bytes().enumerate().all(|(i, b)| {
                    if [8, 13, 18, 23].contains(&i) {
                        b == b'-'
                    } else {
                        b.is_ascii_hexdigit()
                    }
                })
            {
                return None;
            }
            id = Some(value.to_owned());
        } else {
            let (name, inline) = match arg.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (arg, None),
            };
            let seen = match name {
                "--model" => &mut model,
                "--effort" | "--reasoning-effort" => &mut effort,
                _ => return None,
            };
            if *seen {
                return None;
            }
            *seen = true;
            let value = if let Some(value) = inline {
                value
            } else {
                index += 1;
                std::str::from_utf8(args.get(index)?).ok()?
            };
            if value.is_empty() || value.starts_with('-') || value == "resume" {
                return None;
            }
        }
        index += 1;
    }
    id
}

fn copilot_resume_arg(args: &[Vec<u8>]) -> Option<String> {
    let fields = if args.len() == 3 {
        &args[1..]
    } else if args.len() == 4 && args[1] == b"--no-auto-update" {
        &args[2..]
    } else {
        return None;
    };
    if fields[0] != b"--resume" {
        return None;
    }
    let id = std::str::from_utf8(&fields[1]).ok()?;
    if id.len() != 36
        || !id.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
    {
        return None;
    }
    Some(id.to_owned())
}

fn agy_resume_arg(args: &[Vec<u8>]) -> Option<String> {
    if args.len() != 3 || args[1] != b"--conversation" {
        return None;
    }
    let id = std::str::from_utf8(&args[2]).ok()?;
    if id.len() != 36
        || !id.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
    {
        return None;
    }
    Some(id.to_owned())
}

fn extra_resume_arg(args: &[Vec<u8>], start: usize, allow_effort: bool) -> Option<String> {
    let mut index = start;
    let mut id = None;
    let mut model = false;
    let mut effort = false;
    while index < args.len() {
        let field = std::str::from_utf8(&args[index]).ok()?;
        let (name, inline) = field
            .split_once('=')
            .map_or((field, None), |(name, value)| (name, Some(value)));
        let value = if let Some(value) = inline {
            value
        } else {
            index += 1;
            std::str::from_utf8(args.get(index)?).ok()?
        };
        match name {
            "--resume" if id.is_none() => {
                if value.len() != 36
                    || !value.bytes().enumerate().all(|(i, b)| {
                        if [8, 13, 18, 23].contains(&i) {
                            b == b'-'
                        } else {
                            b.is_ascii_hexdigit()
                        }
                    })
                {
                    return None;
                }
                id = Some(value.to_ascii_lowercase());
            }
            "--model" if !model => {
                if value.is_empty() || value.starts_with('-') {
                    return None;
                }
                model = true;
            }
            "--effort" | "--reasoning-effort" if allow_effort && !effort => {
                if value.is_empty() || value.starts_with('-') {
                    return None;
                }
                effort = true;
            }
            _ => return None,
        }
        index += 1;
    }
    id
}

pub struct PaneEnvironment {
    pub socket: std::ffi::OsString,
    pub pane: std::ffi::OsString,
    pub run: std::ffi::OsString,
    pub capability: std::ffi::OsString,
}

#[derive(Clone)]
pub struct ProcessObservation {
    process: Arc<proc::Process>,
    names: proc::Names,
    image: Option<Arc<std::os::fd::OwnedFd>>,
}
impl ProcessObservation {
    pub fn take_input_image(&mut self) -> Option<ProcessImage> {
        Some(ProcessImage {
            process: self.process.clone(),
            _held_executable: self.image.take()?,
        })
    }

    pub fn executable_name(&self) -> Option<&str> {
        self.names.executable.as_deref()
    }
    pub fn argv0_name(&self) -> Option<&str> {
        self.names.argv0.as_deref()
    }
    pub fn command_name(&self) -> Option<&str> {
        self.names.comm.as_deref()
    }
    pub fn runtime_wrapper(&self) -> Option<crate::RuntimeWrapper> {
        self.names.runtime_wrapper
    }
    /// Numeric identifiers are internal diagnostic relationships, never public product IDs.
    pub fn pid(&self) -> u32 {
        self.process.stat.pid
    }
    /// Bounded native argv read. Only a strict positional resume candidate is
    /// returned; no other argument is exposed to the caller.
    pub fn muse_resume_id(&self, deadline: Instant) -> Result<Option<String>> {
        let closed = AtomicBool::new(false);
        let mut budget = proc::Budget::new(deadline, &closed);
        self.process.check_same_uid(&mut budget)?;
        let args = self.process.arguments(&mut budget)?;
        self.process.check_same_uid(&mut budget)?;
        Ok(muse_resume_arg(&args))
    }

    pub fn agy_resume_id(&self, deadline: Instant) -> Result<Option<String>> {
        let closed = AtomicBool::new(false);
        let mut budget = proc::Budget::new(deadline, &closed);
        self.process.check_same_uid(&mut budget)?;
        let args = self.process.arguments(&mut budget)?;
        self.process.check_same_uid(&mut budget)?;
        Ok(agy_resume_arg(&args))
    }

    pub fn copilot_resume_id(&self, deadline: Instant) -> Result<Option<String>> {
        let closed = AtomicBool::new(false);
        let mut budget = proc::Budget::new(deadline, &closed);
        self.process.check_same_uid(&mut budget)?;
        let args = self.process.arguments(&mut budget)?;
        self.process.check_same_uid(&mut budget)?;
        Ok(copilot_resume_arg(&args))
    }

    pub fn grok_resume_id(&self, deadline: Instant) -> Result<Option<String>> {
        self.extra_resume_id(false, deadline)
    }
    pub fn cursor_resume_id(&self, deadline: Instant) -> Result<Option<String>> {
        self.extra_resume_id(true, deadline)
    }
    fn extra_resume_id(&self, cursor: bool, deadline: Instant) -> Result<Option<String>> {
        let closed = AtomicBool::new(false);
        let mut budget = proc::Budget::new(deadline, &closed);
        self.process.check_same_uid(&mut budget)?;
        let before = self.process.names(&mut budget)?;
        if before != self.names {
            return Err(E::Changed);
        }
        let args = self.process.arguments(&mut budget)?;
        let start = if cursor && before.runtime_wrapper == Some(crate::RuntimeWrapper::Cursor) {
            if args
                .get(1)
                .is_some_and(|arg| arg.as_slice() == b"--use-system-ca")
            {
                3
            } else {
                2
            }
        } else {
            1
        };
        let result = extra_resume_arg(&args, start, !cursor);
        let after = self.process.names(&mut budget)?;
        self.process.check_same_uid(&mut budget)?;
        if before != after {
            return Err(E::Changed);
        }
        Ok(result)
    }

    pub fn parent_pid(&self) -> u32 {
        self.process.stat.ppid
    }
    pub fn process_group(&self) -> u32 {
        self.process.stat.pgrp
    }
    /// Pin a selected executable in the caller's bounded worker.
    pub fn pin_image(&self, deadline: Instant) -> Result<ProcessImage> {
        let closed = AtomicBool::new(false);
        let mut budget = proc::Budget::new(deadline, &closed);
        self.process.check_same_uid(&mut budget)?;
        let image = Arc::new(self.process.pin_executable()?);
        self.process.check(&mut budget)?;
        Ok(ProcessImage {
            process: self.process.clone(),
            _held_executable: image,
        })
    }
    /// Returns only the four fixed pane credentials, never the raw environment.
    pub fn pane_environment(&self, deadline: Instant) -> Result<PaneEnvironment> {
        let closed = AtomicBool::new(false);
        let [socket, pane, run, capability] = self
            .process
            .pane_environment(&mut proc::Budget::new(deadline, &closed))?;
        Ok(PaneEnvironment {
            socket,
            pane,
            run,
            capability,
        })
    }
    pub fn pin_process(&self, deadline: Instant) -> Result<std::os::fd::OwnedFd> {
        use rustix::process::{Pid, PidfdFlags, pidfd_open};
        let pid = i32::try_from(self.pid())
            .ok()
            .and_then(Pid::from_raw)
            .ok_or(E::Changed)?;
        let descriptor = pidfd_open(pid, PidfdFlags::empty()).map_err(|_| E::Unavailable)?;
        let closed = AtomicBool::new(false);
        self.process
            .check(&mut proc::Budget::new(deadline, &closed))?;
        Ok(descriptor)
    }
    /// Hold the actual process directory and verify the public path still
    /// reaches that inode before using the path to launch another terminal.
    pub fn pin_directory(&self, deadline: Instant) -> Result<ProcessDirectory> {
        let closed = AtomicBool::new(false);
        let mut budget = proc::Budget::new(deadline, &closed);
        let path = self.process.working_directory(&mut budget)?;
        let descriptor = self.process.open_working_directory(&mut budget)?;
        let actual = rustix::fs::fstat(&descriptor).map_err(|_| E::Unavailable)?;
        let evidence = ProcessDirectory {
            path,
            identity: (actual.st_dev, actual.st_ino),
            _descriptor: descriptor,
        };
        if !evidence.matches_path() {
            return Err(E::Changed);
        }
        self.process.check(&mut budget)?;
        let refreshed = self.process.open_working_directory(&mut budget)?;
        let actual = rustix::fs::fstat(&refreshed).map_err(|_| E::Unavailable)?;
        if (actual.st_dev, actual.st_ino) != evidence.identity {
            return Err(E::Changed);
        }
        budget.check()?;
        Ok(evidence)
    }
    pub fn same_birth(&self, other: &Self) -> bool {
        self.process.same_birth(&other.process)
    }
    pub fn same_process(&self, other: &Self) -> bool {
        self.process.identity == other.process.identity && self.process.stat == other.process.stat
    }

    pub fn matches_image(&self, image: &ProcessImage) -> bool {
        self.process.identity == image.process.identity && self.process.stat == image.process.stat
    }
}

pub struct ProcessDirectory {
    path: std::path::PathBuf,
    identity: (u64, u64),
    _descriptor: std::os::fd::OwnedFd,
}

impl ProcessDirectory {
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn identity(&self) -> (u64, u64) {
        self.identity
    }

    pub fn matches_path(&self) -> bool {
        rustix::fs::stat(&self.path)
            .is_ok_and(|named| (named.st_dev, named.st_ino) == self.identity)
    }

    pub fn same_directory(&self, other: &Self) -> bool {
        self.identity == other.identity
    }

    pub fn matches_identity(&self, device: u64, inode: u64) -> bool {
        self.identity == (device, inode)
    }

    pub fn spawn_guard(
        &self,
    ) -> std::result::Result<crate::ProjectDirectoryGuard, crate::StartError> {
        crate::ProjectDirectoryGuard::new(&self.path, self.identity.0, self.identity.1)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod muse_resume_argv_tests {
    use super::muse_resume_arg;
    fn args(values: &[&str]) -> Vec<Vec<u8>> {
        values.iter().map(|v| v.as_bytes().to_vec()).collect()
    }
    #[test]
    fn only_exact_resume_argv_is_a_candidate() {
        let id = "01991c52-9c00-7000-8000-000000000001";
        assert_eq!(
            muse_resume_arg(&args(&["muse", "resume", id])).as_deref(),
            Some(id)
        );
        assert_eq!(
            muse_resume_arg(&args(&[
                "muse",
                "--model=x",
                "resume",
                id,
                "--effort",
                "high"
            ]))
            .as_deref(),
            Some(id)
        );
        for fields in [
            vec!["muse", "--", "resume", id],
            vec!["muse", "--model", "resume", id],
            vec!["muse", "resume", id, "--effort="],
            vec!["muse", "resume"],
            vec!["muse", "resume", id, "prompt"],
            vec!["muse", "resume", "latest"],
            vec!["muse", "resume", "../../bad"],
        ] {
            assert!(muse_resume_arg(&args(&fields)).is_none());
        }
    }
}

#[cfg(test)]
mod copilot_resume_argv_tests {
    use super::copilot_resume_arg;
    fn args(a: &[&str]) -> Vec<Vec<u8>> {
        a.iter().map(|s| s.as_bytes().to_vec()).collect()
    }
    #[test]
    fn only_exact_resume_forms() {
        let id = "11111111-1111-4111-8111-111111111111";
        for a in [
            vec!["copilot", "--resume", id],
            vec!["copilot", "--no-auto-update", "--resume", id],
        ] {
            assert_eq!(copilot_resume_arg(&args(&a)).as_deref(), Some(id));
        }
        for a in [
            vec!["copilot", "--resume"],
            vec!["copilot", "--resume", id, "extra"],
            vec!["copilot", "--resume", id, "--no-auto-update"],
            vec!["copilot", "--resume=abc"],
            vec!["copilot", "--resume", "not-a-uuid"],
        ] {
            assert!(copilot_resume_arg(&args(&a)).is_none());
        }
    }
}

#[cfg(test)]
mod agy_resume_args_tests {
    use super::agy_resume_arg;
    #[test]
    fn exact_only() {
        let id = "11111111-1111-4111-8111-111111111111";
        let args = |a: &[&str]| a.iter().map(|v| v.as_bytes().to_vec()).collect::<Vec<_>>();
        assert_eq!(
            agy_resume_arg(&args(&["agy", "--conversation", id])).as_deref(),
            Some(id)
        );
        for a in [
            vec!["agy", "--", "--conversation", id],
            vec!["agy", "--conversation", id, "x"],
            vec!["agy", "--conversation", "bad"],
            vec!["agy", "--conversation"],
        ] {
            assert!(agy_resume_arg(&args(&a)).is_none());
        }
    }
}

#[cfg(test)]
mod extra_resume_tests {
    use super::extra_resume_arg;
    fn args(values: &[&str]) -> Vec<Vec<u8>> {
        values.iter().map(|v| v.as_bytes().to_vec()).collect()
    }
    #[test]
    fn explicit_uuid_only_with_allowed_unique_flags() {
        let id = "12345678-1234-4234-8234-123456789abc";
        assert_eq!(
            extra_resume_arg(
                &args(&["grok", "--model", "fixture", "--resume", id]),
                1,
                true
            )
            .as_deref(),
            Some(id)
        );
        assert_eq!(
            extra_resume_arg(
                &args(&["node", "--use-system-ca", "/path/index.js", "--resume", id]),
                3,
                false
            )
            .as_deref(),
            Some(id)
        );
        let upper = "12345678-1234-4234-8234-123456789ABC";
        assert_eq!(
            extra_resume_arg(
                &args(&[
                    "grok",
                    "--model=fixture",
                    "--effort=high",
                    "--resume=12345678-1234-4234-8234-123456789ABC"
                ]),
                1,
                true
            )
            .as_deref(),
            Some(id)
        );
        assert_eq!(
            extra_resume_arg(
                &args(&["cursor-agent", "--model=fixture", "--resume", upper]),
                1,
                false
            )
            .as_deref(),
            Some(id)
        );
        assert_eq!(
            extra_resume_arg(
                &args(&[
                    "cursor-agent",
                    "--resume=12345678-1234-4234-8234-123456789ABC"
                ]),
                1,
                false
            )
            .as_deref(),
            Some(id)
        );
        for a in [
            vec![
                "grok",
                "--resume",
                id,
                "--resume=12345678-1234-4234-8234-123456789abc",
            ],
            vec!["grok", "--resume", id, "--model=a", "--model", "b"],
            vec![
                "grok",
                "--resume",
                id,
                "--effort=high",
                "--reasoning-effort",
                "low",
            ],
            vec!["grok", "--resume", id, "--model="],
            vec!["grok", "--resume", "latest"],
            vec!["grok", "--resume", id, "--", "prompt"],
            vec!["grok", "--resume", id, "--resume", id],
            vec!["grok", "--resume", id, "--model", "a", "--model", "b"],
            vec!["grok", "--resume", id, "prompt"],
        ] {
            assert!(extra_resume_arg(&args(&a), 1, true).is_none());
        }
        assert!(
            extra_resume_arg(
                &args(&["cursor-agent", "--resume", id, "--effort=high"]),
                1,
                false
            )
            .is_none()
        );
        assert!(
            extra_resume_arg(
                &args(&["cursor-agent", "--resume", id, "--effort", "high"]),
                1,
                false
            )
            .is_none()
        );
    }
}
