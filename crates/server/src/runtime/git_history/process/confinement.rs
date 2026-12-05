//! Restrict file access in the Git child before its executable starts.
mod child;

use super::{Failure, Result, SystemTool, collect_child, io_failure};
use crate::runtime::git_history::repository::Worktree;
use nix::{
    errno::Errno,
    fcntl::{OFlag, open, openat},
    libc,
    sys::stat::{Mode, SFlag, fstat},
};
use sodashitsu_persist::{file::ParentDir, operation::Context};
use std::{
    io,
    os::{
        fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd},
        unix::process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const EXECUTE: u64 = 1 << 0;
const WRITE_FILE: u64 = 1 << 1;
const READ_FILE: u64 = 1 << 2;
const READ_DIR: u64 = 1 << 3;
const REMOVE_DIR: u64 = 1 << 4;
const REMOVE_FILE: u64 = 1 << 5;
const MAKE_DIR: u64 = 1 << 7;
const MAKE_REG: u64 = 1 << 8;
const MAKE_SYM: u64 = 1 << 12;
const REFER: u64 = 1 << 13;
const TRUNCATE: u64 = 1 << 14;
const READ: u64 = READ_FILE | READ_DIR;
const CHECKOUT_WRITE: u64 =
    WRITE_FILE | REMOVE_DIR | REMOVE_FILE | MAKE_DIR | MAKE_REG | REFER | TRUNCATE;
// ABI 3 includes the filesystem rights up to and including TRUNCATE (bit 14).
const HANDLED_FS: u64 = (1 << 15) - 1;
const ABI_VERSION: u32 = 1;
const PATH_BENEATH: u32 = 1;

fn loader_path() -> Option<&'static Path> {
    let names: &[&str] = match std::env::consts::ARCH {
        "x86_64" => &["/lib64/ld-linux-x86-64.so.2"],
        "aarch64" => &["/lib/ld-linux-aarch64.so.1"],
        "x86" => &["/lib/ld-linux.so.2"],
        "arm" => &["/lib/ld-linux-armhf.so.3", "/lib/ld-linux.so.3"],
        "riscv64" => &["/lib/ld-linux-riscv64-lp64d.so.1"],
        _ => &[],
    };
    names.iter().map(Path::new).find(|path| {
        regular(path).is_ok_and(|fd| {
            fstat(&fd).is_ok_and(|info| info.st_uid == 0 && info.st_mode & 0o022 == 0)
        })
    })
}

fn regular(path: &Path) -> std::result::Result<OwnedFd, Errno> {
    let fd = open(path, OFlag::O_PATH | OFlag::O_CLOEXEC, Mode::empty())?;
    if SFlag::from_bits_truncate(fstat(&fd)?.st_mode) & SFlag::S_IFMT != SFlag::S_IFREG {
        return Err(Errno::EINVAL);
    }
    Ok(fd)
}

pub(super) struct RuntimeFiles {
    loader: &'static Path,
    libraries: Vec<PathBuf>,
}

impl RuntimeFiles {
    fn discover(context: &Context, git: &Path) -> Result<Self> {
        let loader = loader_path().ok_or(Failure::Unsupported)?;
        // Only the daemon-selected executable is passed to the trusted loader.
        // The project is not its cwd and no environment comes from the daemon
        // or the request.
        let mut command = Command::new(loader);
        command
            .current_dir("/")
            .env_clear()
            .env("LC_ALL", "C")
            .arg("--list")
            .arg(git)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0);
        context.ensure_live().map_err(io_failure)?;
        let child = command.spawn().map_err(|_| Failure::Unsupported)?;
        let output = collect_child(context, child).map_err(|error| match error {
            Failure::Failed => Failure::Unsupported,
            _ => error,
        })?;
        let libraries = Self::parse(&output)?;
        Ok(Self { loader, libraries })
    }

    fn parse(output: &[u8]) -> Result<Vec<PathBuf>> {
        let text = std::str::from_utf8(output).map_err(|_| Failure::Unsupported)?;
        let mut libraries = Vec::new();
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let (name, _) = line.rsplit_once(" (0x").ok_or(Failure::Unsupported)?;
            let path = name.split_once(" => ").map_or(name, |(_, path)| path);
            if matches!(path, "linux-vdso.so.1" | "linux-gate.so.1") {
                continue;
            }
            let path = Path::new(path);
            if libraries.len() == 128 || !path.is_absolute() {
                return Err(Failure::Unsupported);
            }
            libraries.push(path.to_owned());
        }
        if libraries.is_empty() {
            return Err(Failure::Unsupported);
        }
        Ok(libraries)
    }
}

#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
}

#[repr(C, packed)]
struct PathAttr {
    allowed_access: u64,
    parent_fd: libc::c_int,
}

struct Ruleset(OwnedFd);

impl Ruleset {
    fn new() -> Result<Self> {
        // SAFETY: The version query takes a null attribute and zero length.
        let version = unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                std::ptr::null::<RulesetAttr>(),
                0usize,
                ABI_VERSION,
            )
        };
        if version < 3 {
            return Err(Failure::Unsupported);
        }
        let attr = RulesetAttr {
            handled_access_fs: HANDLED_FS,
        };
        // SAFETY: The C-layout attribute is alive for the full syscall.
        let fd = unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                &attr as *const RulesetAttr,
                size_of::<RulesetAttr>(),
                0u32,
            )
        };
        if fd < 0 {
            return Err(Failure::Unsupported);
        }
        // SAFETY: The successful syscall returned one new close-on-exec file descriptor.
        Ok(Self(unsafe { OwnedFd::from_raw_fd(fd as libc::c_int) }))
    }

    fn allow(&self, path: BorrowedFd<'_>, rights: u64) -> Result<()> {
        let attr = PathAttr {
            allowed_access: rights,
            parent_fd: path.as_raw_fd(),
        };
        // SAFETY: Both descriptors and the packed Linux UAPI attribute are valid
        // for the syscall. The kernel retains its own rule reference on success.
        let result = unsafe {
            libc::syscall(
                libc::SYS_landlock_add_rule,
                self.0.as_raw_fd(),
                PATH_BENEATH,
                &attr as *const PathAttr,
                0u32,
            )
        };
        if result != 0 {
            return Err(Failure::Unsupported);
        }
        Ok(())
    }

    fn allow_system(&self, path: &str, rights: u64) -> Result<()> {
        match open(path, OFlag::O_PATH | OFlag::O_CLOEXEC, Mode::empty()) {
            Ok(fd) => self.allow(fd.as_fd(), rights),
            Err(Errno::ENOENT) => Ok(()),
            Err(_) => Err(Failure::Unsupported),
        }
    }

    fn enter(&self) -> io::Result<()> {
        // SAFETY: Only syscalls with primitive arguments run in the forked child.
        unsafe {
            if libc::prctl(
                libc::PR_SET_NO_NEW_PRIVS,
                1 as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
            ) != 0
                || libc::syscall(libc::SYS_landlock_restrict_self, self.0.as_raw_fd(), 0u32) != 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
}

pub(super) fn configure(
    context: &Context,
    command: &mut Command,
    directory: &ParentDir<'_>,
    tool: &SystemTool,
    worktree: Option<&Worktree<'_, '_>>,
) -> Result<()> {
    let rules = tool_rules(context, tool)?;
    rules.allow(directory.as_fd(), READ)?;
    let fence = if let Some(worktree) = worktree {
        allow_worktree(context, &rules, worktree)?;
        Some(child::Fence::new()?)
    } else {
        None
    };
    enable(command, rules, fence);
    Ok(())
}

pub(super) fn configure_checkout(
    context: &Context,
    command: &mut Command,
    tool: &SystemTool,
    source: &ParentDir<'_>,
    common: &ParentDir<'_>,
    target: &ParentDir<'_>,
    registration: bool,
) -> Result<()> {
    let rules = tool_rules(context, tool)?;
    rules.allow(source.as_fd(), READ)?;
    rules.allow(common.as_fd(), READ | CHECKOUT_WRITE)?;
    rules.allow(target.as_fd(), READ | CHECKOUT_WRITE | MAKE_SYM)?;
    // Registration starts fixed Git plumbing without reading any worktree
    // filters. The file materialization stage denies all child creation.
    let fence = if registration {
        child::Fence::for_checkout()
    } else {
        child::Fence::new()
    }?;
    enable(command, rules, Some(fence));
    Ok(())
}

pub(super) fn configure_remove(
    context: &Context,
    command: &mut Command,
    tool: &SystemTool,
    common: &ParentDir<'_>,
    target: &ParentDir<'_>,
    target_parent: &ParentDir<'_>,
    admin: &ParentDir<'_>,
    admin_parent: &ParentDir<'_>,
) -> Result<()> {
    let rules = tool_rules(context, tool)?;
    rules.allow(common.as_fd(), READ)?;
    rules.allow(target.as_fd(), READ | REMOVE_FILE | REMOVE_DIR)?;
    rules.allow(admin.as_fd(), READ | REMOVE_FILE | REMOVE_DIR)?;
    rules.allow(target_parent.as_fd(), REMOVE_DIR)?;
    rules.allow(admin_parent.as_fd(), REMOVE_DIR)?;
    enable(command, rules, Some(child::Fence::for_checkout()?));
    Ok(())
}

pub(super) fn check_checkout_support(context: &Context, tool: &SystemTool) -> Result<()> {
    let _rules = tool_rules(context, tool)?;
    let _fence = child::Fence::for_checkout()?;
    Ok(())
}

fn tool_rules(context: &Context, tool: &SystemTool) -> Result<Ruleset> {
    let rules = Ruleset::new()?;
    let executable = regular(&tool.path).map_err(|error| {
        if error == Errno::ENOENT {
            Failure::MissingGit
        } else {
            Failure::Unsupported
        }
    })?;
    rules.allow(executable.as_fd(), EXECUTE | READ_FILE)?;
    if tool.files.get().is_none() {
        // Two first-use queries may resolve the same cache. Both use the
        // usual request deadline and each owns the loader it started.
        let files = RuntimeFiles::discover(context, &tool.path)?;
        let _ = tool.files.set(files);
    }
    let files = tool.files.get().ok_or(Failure::Unsupported)?;
    let loader = regular(files.loader).map_err(|_| Failure::Unsupported)?;
    rules.allow(loader.as_fd(), EXECUTE | READ_FILE)?;
    for path in &files.libraries {
        context.ensure_live().map_err(io_failure)?;
        let library = regular(path).map_err(|_| Failure::Unsupported)?;
        rules.allow(library.as_fd(), READ_FILE)?;
    }
    rules.allow_system("/etc/ld.so.cache", READ_FILE)?;
    // Git reopens this exact device read/write when initializing standard IO.
    rules.allow_system("/dev/null", READ_FILE | WRITE_FILE)?;
    Ok(rules)
}

fn enable(command: &mut Command, rules: Ruleset, fence: Option<child::Fence>) {
    // SAFETY: The ruleset exists before fork. The pre-exec closure only sets the
    // child process's flags and applies that prepared kernel ruleset.
    unsafe {
        command.pre_exec(move || {
            rules.enter()?;
            if let Some(fence) = &fence {
                fence.enter()?;
            }
            Ok(())
        });
    }
}

fn allow_worktree(context: &Context, rules: &Ruleset, worktree: &Worktree<'_, '_>) -> Result<()> {
    rules.allow(worktree.project.as_fd(), READ_FILE | READ_DIR)?;
    if worktree.ancestors.is_empty() {
        return Ok(());
    }
    rules.allow(worktree.root.as_fd(), READ_DIR)?;
    for ancestor in worktree.ancestors {
        ancestor.verify_current(context).map_err(io_failure)?;
        for name in [".gitignore", ".gitattributes"] {
            let file = match openat(
                ancestor.as_fd(),
                name,
                OFlag::O_PATH | OFlag::O_CLOEXEC | OFlag::O_NOFOLLOW,
                Mode::empty(),
            ) {
                Ok(file) => file,
                Err(Errno::ENOENT) => continue,
                Err(_) => return Err(Failure::Unsupported),
            };
            let metadata = fstat(&file).map_err(|_| Failure::Unsupported)?;
            let kind = SFlag::from_bits_truncate(metadata.st_mode) & SFlag::S_IFMT;
            if kind != SFlag::S_IFREG || metadata.st_nlink != 1 {
                return Err(Failure::Unsupported);
            }
            rules.allow(file.as_fd(), READ_FILE)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::git_history::tests::TestDir;
    use sodashitsu_persist::operation::{OperationPool, Outcome};
    use std::{fs, time::Duration};

    #[tokio::test]
    async fn git_history_library_allowance_does_not_open_adjacent_metadata() {
        let dir = TestDir::new();
        let selected = dir.0.join("selected");
        let system = dir.0.join("runtime");
        fs::create_dir(&selected).unwrap();
        fs::create_dir(&system).unwrap();
        let allowed = system.join("allowed");
        let adjacent = system.join("adjacent");
        fs::write(&allowed, b"approved runtime file").unwrap();
        fs::write(&adjacent, b"metadata outside the selected repository").unwrap();
        let task = OperationPool::new()
            .start(Duration::from_secs(4), move |context| {
                let path = PathBuf::from("/usr/bin/cat");
                let mut runtime = RuntimeFiles::discover(context, &path).unwrap();
                runtime.libraries.push(allowed.clone());
                let tool = SystemTool {
                    path,
                    files: std::sync::OnceLock::from(runtime),
                };
                let directory = ParentDir::open(context, &selected)?;
                let read = |file: &Path| {
                    let mut command = Command::new(&tool.path);
                    command
                        .env_clear()
                        .arg(file)
                        .stdin(Stdio::null())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        .process_group(0);
                    configure(context, &mut command, &directory, &tool, None)?;
                    let child = directory
                        .spawn_in(context, &mut command)
                        .map_err(io_failure)?;
                    collect_child(context, child)
                };
                assert_eq!(read(&allowed).unwrap(), b"approved runtime file");
                assert_eq!(read(&adjacent), Err(Failure::Failed));
                Ok(())
            })
            .unwrap();
        assert!(matches!(task.wait().await, Outcome::Finished(Ok(()))));
    }
}
