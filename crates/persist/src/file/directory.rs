//! Explicit directory access policy and bounded names from a pinned descriptor.
use super::*;
use std::{ffi::OsString, time::Instant};

#[derive(Clone, Copy, Debug)]
pub struct DirectoryPolicy {
    pub expected_uid: Option<u32>,
    pub forbidden_mode: u32,
}
impl DirectoryPolicy {
    /// Existing application-owned state remains private by default.
    pub fn private() -> Result<Self> {
        Ok(Self {
            expected_uid: Some(current_uid()?),
            forbidden_mode: 0o022,
        })
    }
    /// Project directories use OS access permissions, without changing their mode.
    /// This is a filesystem policy, never authorization to use a project.
    pub const fn project() -> Self {
        Self {
            expected_uid: None,
            forbidden_mode: 0,
        }
    }
    pub(super) fn check(self, metadata: Metadata) -> Result<()> {
        if self.forbidden_mode & !0o7777 != 0 {
            return Err(error(Kind::InvalidLimit, Stage::Stat));
        }
        check_access(metadata, self.expected_uid, self.forbidden_mode)
    }
}
/// Literal names only. Callers validate encoding/path policy and inspect types.
pub struct DirectoryNames {
    pub names: Vec<OsString>,
    pub limited: bool,
}

/// A configured command holding the directory and operation borrows until spawn.
pub struct DirectorySpawn<'a> {
    context: &'a Context,
    command: &'a mut std::process::Command,
}

impl DirectorySpawn<'_> {
    pub fn launch(self) -> Result<std::process::Child> {
        self.context.ensure_live()?;
        self.command.spawn().map_err(|error| io(error, Stage::Open))
    }
}

#[cfg(unix)]
impl std::os::fd::AsFd for ParentDir<'_> {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        self.file.as_fd()
    }
}

impl<'op> ParentDir<'op> {
    /// Start a caller-configured process in this exact directory. The caller
    /// owns the returned child, including if its deadline elapsed in spawn.
    pub fn spawn_in(
        &self,
        context: &Context,
        command: &mut std::process::Command,
    ) -> Result<std::process::Child> {
        self.spawn_in_checked(context, command, || Ok(()))
    }

    /// Check the caller's live authority after revalidating the pinned cwd.
    /// A rejected check leaves the command unstarted.
    pub fn spawn_in_checked(
        &self,
        context: &Context,
        command: &mut std::process::Command,
        before_launch: impl FnOnce() -> Result<()>,
    ) -> Result<std::process::Child> {
        let spawn = self.prepare_spawn(context, command)?;
        before_launch()?;
        spawn.launch()
    }

    /// Revalidate and configure the exact cwd before taking a caller's guard.
    pub fn prepare_spawn<'a>(
        &'a self,
        context: &'a Context,
        command: &'a mut std::process::Command,
    ) -> Result<DirectorySpawn<'a>> {
        self.verify_current(context)?;
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            command.current_dir(format!("/proc/self/fd/{}", self.file.as_raw_fd()));
        }
        #[cfg(not(target_os = "linux"))]
        {
            command.current_dir(&self.canonical);
        }
        Ok(DirectorySpawn { context, command })
    }

    pub fn open_with_policy(
        context: &'op Context,
        path: &Path,
        policy: DirectoryPolicy,
    ) -> Result<Self> {
        let canonical = canonicalize(context, path)?;
        let file = open_path(context, &canonical, true)?;
        Self::from_directory(
            context,
            path,
            canonical,
            file,
            policy,
            PathResolution::Canonical,
        )
    }

    /// Open the configured name directly and verify the resulting descriptor.
    /// The caller must already have attested the pinned directory's handle.
    #[cfg(target_os = "linux")]
    pub fn verify_logical_name(&self, context: &Context, expected: &DirectoryHandle) -> Result<()> {
        self.verify_logical_name_before_open(context, expected, || {})
    }

    #[cfg(target_os = "linux")]
    fn verify_logical_name_before_open(
        &self,
        context: &Context,
        expected: &DirectoryHandle,
        before_open: impl FnOnce(),
    ) -> Result<()> {
        use nix::{
            errno::Errno,
            fcntl::{OFlag, open},
            sys::stat::Mode,
        };
        check_context(self.context, context)?;
        if self.resolution != PathResolution::Canonical {
            return Err(error(Kind::InvalidPath, Stage::Open));
        }
        let changed = || error(Kind::ParentChanged, Stage::Stat);
        before_open();
        let current = open(
            &self.logical,
            OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC,
            Mode::empty(),
        )
        .map(File::from)
        .map_err(|error| match error {
            Errno::ENOENT | Errno::ENOTDIR | Errno::ELOOP | Errno::EACCES | Errno::EPERM => {
                changed()
            }
            _ => io(error.into(), Stage::Open),
        })?;
        let metadata = descriptor_metadata(&current)?;
        if metadata.identity != self.identity {
            return Err(changed());
        }
        self.policy.check(metadata)?;
        if &handle::identify(&current)? != expected {
            return Err(changed());
        }
        // The pinned canonical path has already passed the caller's path
        // policy. Inspect the descriptor's path to preserve that policy.
        let canonical = directory_path(&current)?;
        if canonical != self.canonical {
            return Err(changed());
        }
        Ok(())
    }

    /// Open a private absolute directory without following any symlink.
    pub fn open_exact(context: &'op Context, path: &Path) -> Result<Self> {
        let file = open_exact_directory(context, path, false)?;
        Self::from_directory(
            context,
            path,
            path.to_owned(),
            file,
            DirectoryPolicy::private()?,
            PathResolution::Exact,
        )
    }

    /// Open a configured absolute directory without following symlinks.
    /// Parent components follow the verified descriptor's parent.
    pub fn open_exact_with_policy(
        context: &'op Context,
        path: &Path,
        policy: DirectoryPolicy,
    ) -> Result<Self> {
        let file = open_exact_directory(context, path, true)?;
        let canonical = directory_path(&file)?;
        Self::from_directory(
            context,
            path,
            canonical,
            file,
            policy,
            PathResolution::ExactWithParents,
        )
    }

    fn from_directory(
        context: &'op Context,
        path: &Path,
        canonical: PathBuf,
        file: File,
        policy: DirectoryPolicy,
        resolution: PathResolution,
    ) -> Result<Self> {
        context.ensure_live()?;
        let meta = descriptor_metadata(&file)?;
        if meta.file_type != FileType::Directory {
            return Err(error(Kind::NotDirectory, Stage::Stat));
        }
        policy.check(meta)?;
        let parent = Self {
            file,
            context,
            logical: path.to_owned(),
            canonical,
            identity: meta.identity,
            policy,
            resolution,
            invalidation: None,
        };
        parent.verify_current(context)?;
        Ok(parent)
    }
    /// Inspect a literal entry without following a link or opening its contents.
    pub fn entry_metadata(&self, context: &Context, name: &Path) -> Result<Metadata> {
        check_context(self.context, context)?;
        basename(name)?;
        self.verify_current(context)?;
        #[cfg(target_os = "linux")]
        let metadata = {
            let flags = (nix::fcntl::OFlag::O_PATH
                | nix::fcntl::OFlag::O_NOFOLLOW
                | nix::fcntl::OFlag::O_CLOEXEC)
                .bits();
            let entry = open_relative(context, &self.file, name, flags)?;
            descriptor_metadata(&entry)?
        };
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        let metadata = {
            let target = self.canonical.join(name);
            from_metadata(std::fs::symlink_metadata(&target).map_err(|e| io(e, Stage::Stat))?)?
        };
        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        let metadata = {
            let entry = open_relative(context, &self.file, name, 0)?;
            descriptor_metadata(&entry)?
        };
        self.verify_current(context)?;
        Ok(metadata)
    }
    /// Sync entries of the held directory after a successful placement.
    pub fn sync_entries(&self, context: &Context) -> Result<()> {
        check_context(self.context, context)?;
        #[cfg(target_os = "linux")]
        {
            self.file.sync_all().map_err(|e| io(e, Stage::Commit))
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(())
        }
    }
    /// Read bounded names from a separate, close-on-exec directory description.
    /// A soft cutoff returns a verified partial list. The Context hard deadline
    /// still applies to all IO and the final name/identity verification.
    pub fn names(
        &self,
        context: &Context,
        max_entries: usize,
        max_bytes: usize,
        cutoff: Instant,
    ) -> Result<DirectoryNames> {
        self.names_excluding_directories(context, max_entries, max_bytes, cutoff, |_| false)
    }

    /// Exclude named directories from the returned count but not the scan
    /// budget. Matching non-directories remain visible to the caller.
    pub fn names_excluding_directories(
        &self,
        context: &Context,
        max_entries: usize,
        max_bytes: usize,
        cutoff: Instant,
        exclude: impl Fn(&std::ffi::OsStr) -> bool,
    ) -> Result<DirectoryNames> {
        check_context(self.context, context)?;
        const SCAN_ENTRIES: usize = 65_536;
        if max_entries == 0
            || max_entries > SCAN_ENTRIES
            || max_bytes == 0
            || max_bytes > 1024 * 1024
        {
            return Err(error(Kind::InvalidLimit, Stage::Read));
        }
        self.verify_current(context)?;
        #[cfg(target_os = "linux")]
        {
            use nix::{
                dir::Dir,
                fcntl::{AtFlags, OFlag, openat},
                sys::stat::{Mode, SFlag, fstatat},
            };
            use std::os::unix::ffi::{OsStrExt, OsStringExt};
            // Opening trusted '.' gives an independent position and atomic
            // CLOEXEC, without converting a raw fd using unsafe code.
            let descriptor = openat(
                &self.file,
                Path::new("."),
                OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
                Mode::empty(),
            )
            .map_err(|e| io(e.into(), Stage::Open))?;
            let mut directory = Dir::from_fd(descriptor).map_err(|e| io(e.into(), Stage::Open))?;
            let mut result = DirectoryNames {
                names: Vec::new(),
                limited: false,
            };
            let mut bytes = 0usize;
            let mut scanned = 0;
            let mut entries = directory.iter();
            loop {
                context.ensure_live()?;
                if Instant::now() >= cutoff {
                    result.limited = true;
                    break;
                }
                let Some(entry) = entries.next() else {
                    break;
                };
                context.ensure_live()?;
                let entry = entry.map_err(|e| io(e.into(), Stage::Read))?;
                let name = entry.file_name().to_bytes();
                if name == b"." || name == b".." {
                    continue;
                }
                if scanned == SCAN_ENTRIES {
                    result.limited = true;
                    break;
                }
                scanned += 1;
                let literal = std::ffi::OsStr::from_bytes(name);
                if exclude(literal) {
                    match fstatat(&self.file, Path::new(literal), AtFlags::AT_SYMLINK_NOFOLLOW) {
                        Ok(stat)
                            if SFlag::from_bits_truncate(stat.st_mode) & SFlag::S_IFMT
                                == SFlag::S_IFDIR =>
                        {
                            continue;
                        }
                        Ok(_) => {}
                        Err(nix::errno::Errno::ENOENT) => continue,
                        Err(error) => return Err(io(error.into(), Stage::Stat)),
                    }
                }
                if result.names.len() == max_entries || name.len() > max_bytes - bytes {
                    result.limited = true;
                    break;
                }
                bytes += name.len();
                result
                    .names
                    .try_reserve(1)
                    .map_err(|_| error(Kind::Allocation, Stage::Read))?;
                result.names.push(OsString::from_vec(name.to_vec()));
            }
            self.verify_current(context)?;
            Ok(result)
        }
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            let mut result = DirectoryNames {
                names: Vec::new(),
                limited: false,
            };
            let mut bytes = 0usize;
            let mut scanned = 0usize;
            let entries = std::fs::read_dir(&self.canonical).map_err(|e| io(e, Stage::Open))?;
            for entry in entries {
                context.ensure_live()?;
                if Instant::now() >= cutoff {
                    result.limited = true;
                    break;
                }
                let entry = entry.map_err(|e| io(e, Stage::Read))?;
                let name = entry.file_name();
                if scanned == SCAN_ENTRIES {
                    result.limited = true;
                    break;
                }
                scanned += 1;
                if exclude(&name) && entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                    continue;
                }
                let name_len = name.len();
                if result.names.len() == max_entries || name_len > max_bytes - bytes {
                    result.limited = true;
                    break;
                }
                bytes += name_len;
                result
                    .names
                    .try_reserve(1)
                    .map_err(|_| error(Kind::Allocation, Stage::Read))?;
                result.names.push(name);
            }
            self.verify_current(context)?;
            Ok(result)
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        {
            let _ = (cutoff, exclude);
            Err(error(Kind::Unsupported, Stage::Read))
        }
    }
}
#[cfg(all(test, target_os = "linux"))]
mod tests;
