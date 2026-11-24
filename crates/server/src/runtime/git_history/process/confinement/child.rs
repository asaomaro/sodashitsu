use crate::runtime::git_history::Result;
use nix::libc;
use std::io;

pub(super) struct Fence(Vec<libc::sock_filter>);

const ADDRESS_SPACE: libc::rlim_t = 96 * 1024 * 1024;
const CPU_SECONDS: libc::rlim_t = 3;

#[repr(C)]
struct Syscall {
    number: i32,
    architecture: u32,
}

fn instruction(code: u32, value: u32, yes: u8, no: u8) -> libc::sock_filter {
    libc::sock_filter {
        code: code as u16,
        jt: yes,
        jf: no,
        k: value,
    }
}

fn load(offset: usize) -> libc::sock_filter {
    instruction(
        libc::BPF_LD | libc::BPF_W | libc::BPF_ABS,
        offset as u32,
        0,
        0,
    )
}

fn action(value: u32) -> libc::sock_filter {
    instruction(libc::BPF_RET | libc::BPF_K, value, 0, 0)
}

impl Fence {
    pub(super) fn new() -> Result<Self> {
        Self::with_git_children(false)
    }

    pub(super) fn for_checkout() -> Result<Self> {
        Self::with_git_children(true)
    }

    #[cfg(all(
        target_endian = "little",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    fn with_git_children(children: bool) -> Result<Self> {
        let arch = if cfg!(target_arch = "x86_64") {
            0xc000_003e // AUDIT_ARCH_X86_64
        } else {
            0xc000_00b7 // AUDIT_ARCH_AARCH64
        };
        let equal = libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K;
        let kill = libc::SECCOMP_RET_KILL_PROCESS;
        let denied = libc::SECCOMP_RET_ERRNO | libc::EPERM as u32;
        let mut program = vec![
            load(std::mem::offset_of!(Syscall, architecture)),
            instruction(equal, arch, 1, 0),
            action(kill),
            load(std::mem::offset_of!(Syscall, number)),
        ];
        #[cfg(target_arch = "x86_64")]
        {
            // The x32 calling convention shares the x86-64 audit architecture.
            let test = libc::BPF_JMP | libc::BPF_JSET | libc::BPF_K;
            program.extend([instruction(test, 0x4000_0000, 0, 1), action(kill)]);
            if !children {
                for number in [libc::SYS_fork, libc::SYS_vfork] {
                    program.extend([instruction(equal, number as u32, 0, 1), action(denied)]);
                }
            }
        }
        if !children {
            for number in [libc::SYS_clone, libc::SYS_clone3] {
                program.extend([instruction(equal, number as u32, 0, 1), action(denied)]);
            }
        }
        for number in [
            libc::SYS_socket,
            libc::SYS_socketpair,
            libc::SYS_io_uring_setup,
            libc::SYS_setsid,
            libc::SYS_setpgid,
        ] {
            program.extend([instruction(equal, number as u32, 0, 1), action(denied)]);
        }
        program.push(action(libc::SECCOMP_RET_ALLOW));
        Ok(Self(program))
    }

    #[cfg(not(all(
        target_endian = "little",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )))]
    fn with_git_children(_: bool) -> Result<Self> {
        Err(crate::runtime::git_history::Failure::Unsupported)
    }

    pub(super) fn enter(&self) -> io::Result<()> {
        let limit = |resource, maximum| {
            let mut current = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            // SAFETY: Only the forked child's limits are read and lowered.
            unsafe {
                if libc::getrlimit(resource, &mut current) != 0 {
                    return Err(io::Error::last_os_error());
                }
                current.rlim_cur = current.rlim_cur.min(maximum);
                current.rlim_max = current.rlim_max.min(maximum);
                if libc::setrlimit(resource, &current) != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(())
        };
        limit(libc::RLIMIT_AS, ADDRESS_SPACE)?;
        limit(libc::RLIMIT_CPU, CPU_SECONDS)?;
        let filter = libc::sock_fprog {
            len: self.0.len() as u16,
            filter: self.0.as_ptr().cast_mut(),
        };
        // SAFETY: The kernel copies the prepared filter from its live buffer.
        // Landlock already set NO_NEW_PRIVS in this child.
        if unsafe { libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &filter) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(all(
    test,
    target_endian = "little",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod tests {
    use super::*;
    use nix::errno::Errno;
    use std::{os::unix::process::CommandExt, process::Command};

    #[test]
    fn git_worktree_child_rejects_socket_and_process_syscalls() {
        let fence = Fence::new().unwrap();
        let mut command = Command::new("/bin/true");
        // SAFETY: The closure works only with a prepared filter and syscalls.
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                    return Err(io::Error::last_os_error());
                }
                fence.enter()?;
                let within = |resource, maximum| {
                    let mut limit = libc::rlimit {
                        rlim_cur: 0,
                        rlim_max: 0,
                    };
                    libc::getrlimit(resource, &mut limit) == 0
                        && limit.rlim_cur <= maximum
                        && limit.rlim_max <= maximum
                };
                if !within(libc::RLIMIT_AS, ADDRESS_SPACE) || !within(libc::RLIMIT_CPU, CPU_SECONDS)
                {
                    return Err(io::Error::from_raw_os_error(libc::EACCES));
                }
                let socket = libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0);
                if socket >= 0 {
                    libc::close(socket);
                }
                if socket >= 0 || Errno::last() != Errno::EPERM {
                    return Err(io::Error::from_raw_os_error(libc::EACCES));
                }
                // A null clone3 argument cannot create a child. The rejection
                // must be the filter's EPERM before kernel argument validation.
                let clone = libc::syscall(libc::SYS_clone3, std::ptr::null::<u8>(), 0usize);
                if clone >= 0 || Errno::last() != Errno::EPERM {
                    return Err(io::Error::from_raw_os_error(libc::EACCES));
                }
                Ok(())
            });
        }
        assert!(command.status().unwrap().success());
    }
}
