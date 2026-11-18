//! Restrict file access in the Git child before its executable starts.
use super::{Failure, Result};
use nix::{
    errno::Errno,
    fcntl::{OFlag, open},
    libc,
    sys::stat::Mode,
};
use sodashitsu_persist::file::ParentDir;
use std::{
    io,
    os::{
        fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd},
        unix::process::CommandExt,
    },
    path::Path,
    process::Command,
};

const EXECUTE: u64 = 1 << 0;
const WRITE_FILE: u64 = 1 << 1;
const READ_FILE: u64 = 1 << 2;
const READ_DIR: u64 = 1 << 3;
// ABI 3 includes the filesystem rights up to and including TRUNCATE (bit 14).
const HANDLED_FS: u64 = (1 << 15) - 1;
const ABI_VERSION: u32 = 1;
const PATH_BENEATH: u32 = 1;

const SYSTEM_LIBRARIES: &[&str] = &["/lib", "/lib64", "/usr/lib", "/usr/lib64"];
const SYSTEM_LOADERS: &[&str] = &[
    "/lib64/ld-linux-x86-64.so.2",
    "/lib/ld-linux-aarch64.so.1",
    "/lib/ld-linux-armhf.so.3",
    "/lib/ld-linux.so.2",
    "/lib/ld-linux-riscv64-lp64d.so.1",
    "/lib/ld-musl-x86_64.so.1",
    "/lib/ld-musl-aarch64.so.1",
];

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
    command: &mut Command,
    directory: &ParentDir<'_>,
    git: &Path,
) -> Result<()> {
    let rules = Ruleset::new()?;
    rules.allow(directory.as_fd(), READ_FILE | READ_DIR)?;
    let executable =
        open(git, OFlag::O_PATH | OFlag::O_CLOEXEC, Mode::empty()).map_err(|error| {
            if error == Errno::ENOENT {
                Failure::MissingGit
            } else {
                Failure::Unsupported
            }
        })?;
    rules.allow(executable.as_fd(), EXECUTE | READ_FILE)?;
    for path in SYSTEM_LIBRARIES {
        rules.allow_system(path, READ_FILE)?;
    }
    for path in SYSTEM_LOADERS {
        rules.allow_system(path, EXECUTE | READ_FILE)?;
    }
    rules.allow_system("/etc/ld.so.cache", READ_FILE)?;
    // Git reopens this exact device read/write when initializing standard IO.
    rules.allow_system("/dev/null", READ_FILE | WRITE_FILE)?;
    // SAFETY: The ruleset exists before fork. The pre-exec closure only sets the
    // child process's flags and applies that prepared kernel ruleset.
    unsafe {
        command.pre_exec(move || rules.enter());
    }
    Ok(())
}
