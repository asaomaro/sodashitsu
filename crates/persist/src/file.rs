//! Same-descriptor validation and bounded reads. Linux local-filesystem backend.
use crate::{Error, Kind, Result, Stage, operation::Context};
mod cleanup;
mod directory;
mod handle;
mod statusline_delete;
#[cfg(target_os = "linux")]
pub use directory::DirectorySpawn;
pub use directory::{DirectoryNames, DirectoryPolicy};
pub use handle::{DIRECTORY_HANDLE_BYTES, DirectoryHandle};
use std::{
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub device: u64,
    pub inode: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileType {
    Regular,
    Directory,
    Symlink,
    Other,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metadata {
    pub identity: Identity,
    pub file_type: FileType,
    pub uid: u32,
    pub mode: u32,
    pub len: u64,
    pub links: u64,
    pub mtime: (i64, i64),
    pub ctime: (i64, i64),
}
#[derive(Clone, Copy, Debug)]
pub struct ReadPolicy {
    pub max_bytes: usize,
    pub expected_uid: Option<u32>,
    pub forbidden_mode: u32,
}
impl ReadPolicy {
    pub fn private(max_bytes: usize) -> Result<Self> {
        Ok(Self {
            max_bytes,
            expected_uid: Some(current_uid()?),
            forbidden_mode: 0o022,
        })
    }
    fn validate(self) -> Result<()> {
        self.max_bytes
            .checked_add(1)
            .ok_or_else(|| error(Kind::InvalidLimit, Stage::Read))?;
        Ok(())
    }
    fn check(self, meta: Metadata) -> Result<()> {
        if meta.file_type != FileType::Regular {
            return Err(error(Kind::NotRegular, Stage::Stat));
        }
        check_access(meta, self.expected_uid, self.forbidden_mode)?;
        if meta.len > self.max_bytes as u64 {
            return Err(error(Kind::TooLarge, Stage::Read));
        }
        Ok(())
    }
}
fn error(kind: Kind, stage: Stage) -> Error {
    Error::new(kind, stage)
}
pub(crate) fn io(error: std::io::Error, stage: Stage) -> Error {
    #[cfg(target_os = "linux")]
    if error.raw_os_error() == Some(nix::libc::ELOOP) {
        return Error {
            os_code: error.raw_os_error(),
            ..Error::new(Kind::Symlink, stage)
        };
    }
    Error::from_io(error, stage)
}
pub(crate) fn check_context(expected: &Context, actual: &Context) -> Result<()> {
    if !std::ptr::eq(expected, actual) {
        return Err(error(Kind::OperationMismatch, Stage::Operation));
    }
    actual.ensure_live()
}
pub(crate) fn basename(path: &Path) -> Result<()> {
    let mut parts = path.components();
    if !matches!(parts.next(), Some(Component::Normal(_)))
        || parts.next().is_some()
        || path.as_os_str().is_empty()
    {
        return Err(error(Kind::InvalidPath, Stage::Open));
    }
    // Components normalizes a trailing slash and '.'. Require the literal basename.
    if path.file_name() != Some(path.as_os_str()) {
        return Err(error(Kind::InvalidPath, Stage::Open));
    }
    Ok(())
}
pub fn current_uid() -> Result<u32> {
    #[cfg(target_os = "linux")]
    {
        Ok(nix::unistd::getuid().as_raw())
    }
    #[cfg(target_os = "windows")]
    {
        Ok(0)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err(error(Kind::Unsupported, Stage::Operation))
    }
}
fn supported(ctx: &Context) -> Result<()> {
    ctx.ensure_live()?;
    current_uid().map(|_| ())
}
fn absolute(path: &Path) -> Result<()> {
    if path.is_absolute() {
        Ok(())
    } else {
        Err(error(Kind::InvalidPath, Stage::Open))
    }
}
pub fn canonicalize(ctx: &Context, path: &Path) -> Result<PathBuf> {
    supported(ctx)?;
    absolute(path)?;
    std::fs::canonicalize(path).map_err(|e| io(e, Stage::Stat))
}
pub fn metadata(ctx: &Context, path: &Path) -> Result<Metadata> {
    supported(ctx)?;
    absolute(path)?;
    from_metadata(std::fs::symlink_metadata(path).map_err(|e| io(e, Stage::Stat))?)
}
fn from_metadata(meta: std::fs::Metadata) -> Result<Metadata> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let ty = meta.file_type();
        Ok(Metadata {
            identity: Identity {
                device: meta.dev(),
                inode: meta.ino(),
            },
            file_type: if ty.is_file() {
                FileType::Regular
            } else if ty.is_dir() {
                FileType::Directory
            } else if ty.is_symlink() {
                FileType::Symlink
            } else {
                FileType::Other
            },
            uid: meta.uid(),
            mode: meta.mode() & 0o7777,
            len: meta.len(),
            links: meta.nlink(),
            mtime: (meta.mtime(), meta.mtime_nsec()),
            ctime: (meta.ctime(), meta.ctime_nsec()),
        })
    }
    #[cfg(target_os = "windows")]
    {
        let ty = meta.file_type();
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| (d.as_secs() as i64, d.subsec_nanos() as i64))
            .unwrap_or((0, 0));
        let ctime = meta
            .created()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| (d.as_secs() as i64, d.subsec_nanos() as i64))
            .unwrap_or(mtime);
        Ok(Metadata {
            identity: Identity {
                device: 0,
                inode: 0,
            },
            file_type: if ty.is_file() {
                FileType::Regular
            } else if ty.is_dir() {
                FileType::Directory
            } else if ty.is_symlink() {
                FileType::Symlink
            } else {
                FileType::Other
            },
            uid: 0,
            mode: if ty.is_dir() { 0o700 } else { 0o600 },
            len: meta.len(),
            links: 1,
            mtime,
            ctime,
        })
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = meta;
        Err(error(Kind::Unsupported, Stage::Stat))
    }
}
pub(crate) fn descriptor_metadata(file: &File) -> Result<Metadata> {
    from_metadata(file.metadata().map_err(|e| io(e, Stage::Stat))?)
}
fn check_access(meta: Metadata, uid: Option<u32>, forbidden: u32) -> Result<()> {
    if uid.is_some_and(|uid| uid != meta.uid) {
        return Err(error(Kind::WrongOwner, Stage::Stat));
    }
    if meta.mode & forbidden != 0 {
        return Err(error(Kind::Permissions, Stage::Stat));
    }
    Ok(())
}
fn open_path(context: &Context, path: &Path, directory: bool) -> Result<File> {
    context.ensure_live()?;
    #[cfg(target_os = "linux")]
    {
        use nix::fcntl::OFlag;
        use std::os::unix::fs::OpenOptionsExt;
        let flags = OFlag::O_NOFOLLOW
            | OFlag::O_NONBLOCK
            | OFlag::O_CLOEXEC
            | if directory {
                OFlag::O_DIRECTORY
            } else {
                OFlag::empty()
            };
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(flags.bits())
            .open(path)
            .map_err(|e| io(e, Stage::Open))
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true);
        if directory {
            opts.custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
        }
        opts.open(path).map_err(|e| io(e, Stage::Open))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (path, directory);
        Err(error(Kind::Unsupported, Stage::Open))
    }
}
pub(crate) fn open_relative(
    context: &Context,
    parent: &File,
    path: &Path,
    flags: i32,
) -> Result<File> {
    context.ensure_live()?;
    #[cfg(target_os = "linux")]
    {
        nix::fcntl::openat(
            parent,
            path,
            nix::fcntl::OFlag::from_bits_retain(flags),
            nix::sys::stat::Mode::empty(),
        )
        .map(File::from)
        .map_err(|e| io(e.into(), Stage::Open))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (parent, path, flags);
        Err(error(Kind::Unsupported, Stage::Open))
    }
}

fn open_exact_directory(context: &Context, path: &Path, allow_parents: bool) -> Result<File> {
    #[cfg(target_os = "linux")]
    return walk_exact_directory(path, allow_parents, || context.ensure_live());
    #[cfg(target_os = "windows")]
    {
        let _ = allow_parents;
        absolute(path)?;
        supported(context)?;
        open_path(context, path, true)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = allow_parents;
        absolute(path)?;
        supported(context)?;
        Err(error(Kind::Unsupported, Stage::Open))
    }
}

#[cfg(target_os = "linux")]
fn walk_exact_directory(
    path: &Path,
    allow_parents: bool,
    check: impl Fn() -> Result<()>,
) -> Result<File> {
    use nix::{
        fcntl::{OFlag, open, openat},
        sys::stat::Mode,
    };

    absolute(path)?;
    check()?;
    let flags = OFlag::O_NOFOLLOW | OFlag::O_DIRECTORY | OFlag::O_CLOEXEC;
    let mut directory = File::from(
        open(
            Path::new("/"),
            flags | OFlag::O_RDONLY | OFlag::O_NONBLOCK,
            Mode::empty(),
        )
        .map_err(|e| io(e.into(), Stage::Open))?,
    );
    let mut names = path.components().peekable();
    names.next();
    while let Some(component) = names.next() {
        let name = match component {
            Component::Normal(name) => name,
            Component::ParentDir if allow_parents => std::ffi::OsStr::new(".."),
            _ => return Err(error(Kind::InvalidPath, Stage::Open)),
        };
        let access = if names.peek().is_some() {
            OFlag::O_PATH
        } else {
            OFlag::O_RDONLY
        };
        check()?;
        directory = File::from(
            openat(&directory, name, flags | access, Mode::empty())
                .map_err(|e| io(e.into(), Stage::Open))?,
        );
    }
    Ok(directory)
}

fn directory_path(file: &File) -> Result<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
            .map_err(|error| io(error, Stage::Stat))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = file;
        Err(error(Kind::Unsupported, Stage::Open))
    }
}

/// Recheck proof of a named file immediately before using it on an already
/// owned blocking worker. Open each directory and the entry without links.
#[cfg(target_os = "linux")]
pub fn verify_exact_entry(
    path: &Path,
    directory: Identity,
    name: &Path,
    expected: Metadata,
) -> Result<()> {
    use nix::fcntl::{OFlag, openat};

    basename(name)?;
    let open_directory = || {
        let parent = walk_exact_directory(path, false, || Ok(()))?;
        let metadata = descriptor_metadata(&parent)?;
        if metadata.identity != directory {
            return Err(error(Kind::ParentChanged, Stage::Stat));
        }
        directory::DirectoryPolicy::private()?.check(metadata)?;
        Ok(parent)
    };
    let parent = open_directory()?;
    let open_entry = |parent: &File| {
        openat(
            parent,
            name,
            OFlag::O_PATH | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
            nix::sys::stat::Mode::empty(),
        )
        .map(File::from)
        .map_err(|e| io(e.into(), Stage::Open))
    };
    let entry = open_entry(&parent)?;
    let confirmed = open_directory()?;
    if descriptor_metadata(&entry)? != expected
        || descriptor_metadata(&open_entry(&confirmed)?)? != expected
    {
        return Err(error(Kind::IdentityChanged, Stage::Stat));
    }
    Ok(())
}
#[cfg(target_os = "windows")]
pub fn verify_exact_entry(
    path: &Path,
    _directory: Identity,
    name: &Path,
    expected: Metadata,
) -> Result<()> {
    basename(name)?;
    let target = path.join(name);
    let current =
        from_metadata(std::fs::symlink_metadata(&target).map_err(|e| io(e, Stage::Stat))?)?;
    if current.file_type != expected.file_type
        || current.len != expected.len
        || current.mtime != expected.mtime
    {
        return Err(error(Kind::IdentityChanged, Stage::Stat));
    }
    Ok(())
}
/// The handle borrows its operation and cannot be sent to another worker.
///
/// ```compile_fail
/// use sodashitsu_persist::{operation::OperationPool,file::{BoundedFile,ReadPolicy}};
/// let _ = OperationPool::new().start(std::time::Duration::from_secs(1), |ctx| {
///     BoundedFile::open(ctx, std::path::Path::new("/tmp/input"), ReadPolicy::private(10)?)
/// });
/// ```
pub struct BoundedFile<'op> {
    file: File,
    context: &'op Context,
    meta: Metadata,
    policy: ReadPolicy,
}
impl std::fmt::Debug for BoundedFile<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BoundedFile")
            .field("metadata", &self.meta)
            .finish_non_exhaustive()
    }
}
impl<'op> BoundedFile<'op> {
    pub fn open(context: &'op Context, path: &Path, policy: ReadPolicy) -> Result<Self> {
        supported(context)?;
        absolute(path)?;
        policy.validate()?;
        Self::from_file(context, open_path(context, path, false)?, policy)
    }
    pub fn open_at(
        context: &'op Context,
        parent: &ParentDir<'op>,
        name: &Path,
        policy: ReadPolicy,
    ) -> Result<Self> {
        check_context(parent.context, context)?;
        basename(name)?;
        policy.validate()?;
        #[cfg(target_os = "linux")]
        let opened = {
            let flags = (nix::fcntl::OFlag::O_RDONLY
                | nix::fcntl::OFlag::O_NOFOLLOW
                | nix::fcntl::OFlag::O_NONBLOCK
                | nix::fcntl::OFlag::O_CLOEXEC)
                .bits();
            open_relative(context, &parent.file, name, flags)?
        };
        #[cfg(target_os = "windows")]
        let opened = open_path(context, &parent.canonical.join(name), false)?;
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        let opened = open_relative(context, &parent.file, name, 0)?;
        Self::from_file(context, opened, policy)
    }
    fn from_file(context: &'op Context, file: File, policy: ReadPolicy) -> Result<Self> {
        context.ensure_live()?;
        let meta = descriptor_metadata(&file)?;
        policy.check(meta)?;
        Ok(Self {
            file,
            context,
            meta,
            policy,
        })
    }
    pub fn metadata(&self) -> Metadata {
        self.meta
    }
    pub fn read(mut self, context: &Context) -> Result<Vec<u8>> {
        check_context(self.context, context)?;
        read_bounded(context, &mut self.file, self.policy.max_bytes)
    }
    /// A coherent version of this opened file, rejecting changes since open.
    /// This does not freeze its directory entry against a later external rename.
    pub fn read_stable(self, context: &Context) -> Result<Vec<u8>> {
        self.read_stable_inner(context, || {})
    }
    /// Read an exact window from this opened version. The caller may use a
    /// smaller window than the file-size limit in its original policy.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub fn read_window_stable(
        &self,
        context: &Context,
        offset: u64,
        size: usize,
    ) -> Result<Vec<u8>> {
        check_context(self.context, context)?;
        let length = size as u64;
        if offset
            .checked_add(length)
            .is_none_or(|end| end > self.meta.len)
        {
            return Err(error(Kind::InvalidLimit, Stage::Read));
        }
        if descriptor_metadata(&self.file)? != self.meta {
            return Err(error(Kind::IdentityChanged, Stage::Read));
        }
        struct Window<'a> {
            file: &'a File,
            offset: u64,
        }
        impl Read for Window<'_> {
            fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
                #[cfg(target_os = "linux")]
                let read = {
                    use std::os::unix::fs::FileExt;
                    self.file.read_at(output, self.offset)?
                };
                #[cfg(target_os = "windows")]
                let read = {
                    use std::os::windows::fs::FileExt;
                    self.file.seek_read(output, self.offset)?
                };
                self.offset += read as u64;
                Ok(read)
            }
        }
        let mut window = Window {
            file: &self.file,
            offset,
        }
        .take(length);
        let bytes = read_bounded(context, &mut window, size)?;
        context.ensure_live()?;
        if bytes.len() != size || descriptor_metadata(&self.file)? != self.meta {
            return Err(error(Kind::IdentityChanged, Stage::Read));
        }
        Ok(bytes)
    }
    fn read_stable_inner(
        mut self,
        context: &Context,
        after_read: impl FnOnce(),
    ) -> Result<Vec<u8>> {
        check_context(self.context, context)?;
        if descriptor_metadata(&self.file)? != self.meta {
            return Err(error(Kind::IdentityChanged, Stage::Read));
        }
        let bytes = read_bounded(context, &mut self.file, self.policy.max_bytes)?;
        after_read();
        context.ensure_live()?;
        if descriptor_metadata(&self.file)? != self.meta {
            return Err(error(Kind::IdentityChanged, Stage::Read));
        }
        Ok(bytes)
    }
}
pub(crate) fn read_bounded(
    context: &Context,
    reader: &mut impl Read,
    max: usize,
) -> Result<Vec<u8>> {
    let limit = max
        .checked_add(1)
        .ok_or_else(|| error(Kind::InvalidLimit, Stage::Read))?;
    let mut result = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        context.ensure_live()?;
        let want = buffer.len().min(limit - result.len());
        let n = match reader.read(&mut buffer[..want]) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(io(e, Stage::Read)),
        };
        if n == 0 {
            return Ok(result);
        }
        result
            .try_reserve(n)
            .map_err(|_| error(Kind::Allocation, Stage::Read))?;
        result.extend_from_slice(&buffer[..n]);
        if result.len() > max {
            return Err(error(Kind::TooLarge, Stage::Read));
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum PathResolution {
    Canonical,
    Exact,
    ExactWithParents,
}

/// Canonical parent pinned by an open directory descriptor. Paths are redacted in Debug.
pub struct ParentDir<'op> {
    pub(crate) file: File,
    pub(crate) context: &'op Context,
    logical: PathBuf,
    canonical: PathBuf,
    identity: Identity,
    policy: DirectoryPolicy,
    resolution: PathResolution,
    invalidation: Option<&'op AtomicBool>,
}
impl std::fmt::Debug for ParentDir<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParentDir")
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}
impl<'op> ParentDir<'op> {
    pub fn open(context: &'op Context, path: &Path) -> Result<Self> {
        Self::open_with_policy(context, path, DirectoryPolicy::private()?)
    }
    /// Open a literal child of this pinned directory, without following a link.
    pub fn open_child(context: &'op Context, parent: &ParentDir<'op>, name: &Path) -> Result<Self> {
        Self::child(context, parent, name, false).map(|(child, _)| child)
    }
    /// Record a mismatch from the first name check after opening the child.
    /// A child that cannot be opened in the first place does not set the flag.
    pub fn open_child_observed(
        context: &'op Context,
        parent: &ParentDir<'op>,
        name: &Path,
        invalidation: &'op AtomicBool,
    ) -> Result<Self> {
        Self::child_inner(
            context,
            parent,
            name,
            false,
            Some(invalidation),
            || {},
            || {},
        )
        .map(|(child, _)| child)
    }
    /// Initialize a normal private child directory; existing permissions are kept.
    /// Returns whether this operation created it. The directory is persistent
    /// initialization and may remain if a later file operation fails.
    /// Missing-child publication currently requires the Linux GNU backend.
    pub fn create_child_private(
        context: &'op Context,
        parent: &ParentDir<'op>,
        name: &Path,
    ) -> Result<(Self, bool)> {
        Self::child(context, parent, name, true)
    }
    fn child(
        context: &'op Context,
        parent: &ParentDir<'op>,
        name: &Path,
        create: bool,
    ) -> Result<(Self, bool)> {
        Self::child_inner(context, parent, name, create, None, || {}, || {})
    }
    fn child_inner(
        context: &'op Context,
        parent: &ParentDir<'op>,
        name: &Path,
        create: bool,
        invalidation: Option<&'op AtomicBool>,
        after_create: impl FnOnce(),
        before_child_check: impl FnOnce(),
    ) -> Result<(Self, bool)> {
        check_context(parent.context, context)?;
        supported(context)?;
        basename(name)?;
        parent.verify_current(context)?;
        #[cfg(target_os = "linux")]
        let (file, created) = {
            use nix::fcntl::OFlag;
            let flags = (OFlag::O_RDONLY
                | OFlag::O_DIRECTORY
                | OFlag::O_NOFOLLOW
                | OFlag::O_NONBLOCK
                | OFlag::O_CLOEXEC)
                .bits();
            match open_relative(context, &parent.file, name, flags) {
                Ok(file) => (file, false),
                Err(e) if create && e.os_code == Some(2) => {
                    let (file, created) = initialize_child(context, parent, name, flags)?;
                    if created {
                        after_create();
                    }
                    (file, created)
                }
                Err(e) => return Err(e),
            }
        };
        #[cfg(target_os = "windows")]
        let (file, created) = {
            let child_path = parent.canonical.join(name);
            let mut created = false;
            if create && !child_path.exists() {
                match std::fs::create_dir(&child_path) {
                    Ok(()) => {
                        created = true;
                        after_create();
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(io(e, Stage::Prepare)),
                }
            }
            (open_path(context, &child_path, true)?, created)
        };
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        let (file, created) = match open_relative(context, &parent.file, name, 0) {
            Ok(file) => (file, false),
            Err(e) if create && e.os_code == Some(2) => {
                let (file, created) = initialize_child(context, parent, name, 0)?;
                if created {
                    after_create();
                }
                (file, created)
            }
            Err(e) => return Err(e),
        };
        context.ensure_live()?;
        let meta = descriptor_metadata(&file)?;
        if meta.file_type != FileType::Directory {
            return Err(error(Kind::NotDirectory, Stage::Stat));
        }
        parent.policy.check(meta)?;
        parent.verify_current(context)?;
        let child = Self {
            file,
            context,
            logical: parent.logical.join(name),
            canonical: parent.canonical.join(name),
            identity: meta.identity,
            policy: parent.policy,
            resolution: parent.resolution,
            invalidation,
        };
        before_child_check();
        child.verify_current(context)?;
        Ok((child, created))
    }
    pub fn create_private(context: &'op Context, path: &Path) -> Result<Self> {
        supported(context)?;
        absolute(path)?;
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(path)
                .map_err(|e| io(e, Stage::Prepare))?;
        }
        #[cfg(target_os = "windows")]
        {
            std::fs::create_dir_all(path).map_err(|e| io(e, Stage::Prepare))?;
        }
        Self::open(context, path)
    }
    pub fn path(&self) -> &Path {
        &self.canonical
    }
    pub fn identity(&self) -> Identity {
        self.identity
    }
    /// Metadata of the pinned descriptor; callers separately verify its name.
    pub fn metadata(&self, context: &Context) -> Result<Metadata> {
        check_context(self.context, context)?;
        descriptor_metadata(&self.file)
    }
    /// Duplicate the pinned descriptor within the same operation and preserve name observations.
    pub fn duplicate(&self, context: &Context) -> Result<Self> {
        check_context(self.context, context)?;
        context.ensure_live()?;
        let file = self
            .file
            .try_clone()
            .map_err(|error| io(error, Stage::Open))?;
        context.ensure_live()?;
        Ok(Self {
            file,
            context: self.context,
            logical: self.logical.clone(),
            canonical: self.canonical.clone(),
            identity: self.identity,
            policy: self.policy,
            resolution: self.resolution,
            invalidation: self.invalidation,
        })
    }

    /// Keep observations of this pinned name even if it is restored before the caller returns.
    pub fn observe_invalidation<'a>(self, flag: &'a AtomicBool) -> ParentDir<'a>
    where
        'op: 'a,
    {
        let mut directory: ParentDir<'a> = self;
        directory.invalidation = Some(flag);
        directory
    }

    pub fn verify_current(&self, context: &Context) -> Result<()> {
        let result = self.verify_identity(context);
        if let (Some(flag), Err(error)) = (self.invalidation, &result)
            && matches!(
                error.kind,
                Kind::ParentChanged
                    | Kind::IdentityChanged
                    | Kind::ConditionChanged
                    | Kind::NotDirectory
                    | Kind::Symlink
                    | Kind::WrongOwner
                    | Kind::Permissions
                    | Kind::Io(_)
            )
        {
            flag.store(true, Ordering::Relaxed);
        }
        result
    }

    fn verify_identity(&self, context: &Context) -> Result<()> {
        check_context(self.context, context)?;
        let file = match self.resolution {
            PathResolution::Exact => open_exact_directory(context, &self.logical, false)?,
            PathResolution::ExactWithParents => {
                let file = open_exact_directory(context, &self.logical, true)?;
                if directory_path(&file)? != self.canonical {
                    return Err(error(Kind::ParentChanged, Stage::Stat));
                }
                file
            }
            PathResolution::Canonical => {
                if canonicalize(context, &self.logical)? != self.canonical {
                    return Err(error(Kind::ParentChanged, Stage::Stat));
                }
                open_path(context, &self.canonical, true)?
            }
        };
        context.ensure_live()?;
        let meta = descriptor_metadata(&file)?;
        if meta.identity != self.identity {
            return Err(error(Kind::ParentChanged, Stage::Stat));
        }
        self.policy.check(meta)
    }
}

// Only the private staging namespace is temporary. A published child is normal
// persistent initialization, and its original descriptor remains the owner.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn initialize_child(
    context: &Context,
    parent: &ParentDir<'_>,
    target: &Path,
    flags: i32,
) -> Result<(File, bool)> {
    initialize_child_inner(context, parent, target, flags, || {})
}
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn initialize_child_inner(
    context: &Context,
    parent: &ParentDir<'_>,
    target: &Path,
    flags: i32,
    before_publish: impl FnOnce(),
) -> Result<(File, bool)> {
    use crate::atomic::{identity_at, random_name};
    use nix::{
        fcntl::{RenameFlags, renameat2},
        sys::stat::{Mode, mkdirat},
        unistd::{UnlinkatFlags, unlinkat},
    };
    struct Pending<'a> {
        context: &'a Context,
        parent: &'a File,
        name: PathBuf,
        identity: Identity,
        published: bool,
    }
    impl Pending<'_> {
        fn cleanup(&mut self) -> Result<()> {
            if self.published {
                return Ok(());
            }
            if identity_at(self.parent, &self.name)? != self.identity {
                return Err(error(Kind::IdentityChanged, Stage::Cleanup));
            }
            unlinkat(self.parent, &self.name, UnlinkatFlags::RemoveDir)
                .map_err(|e| io(e.into(), Stage::Cleanup))?;
            self.published = true; // Disarm after either publication or exact cleanup.
            Ok(())
        }
    }
    impl Drop for Pending<'_> {
        fn drop(&mut self) {
            if let Err(e) = self.cleanup() {
                self.context.cleanup_failed(e.os_code);
            }
        }
    }
    let name = random_name(".soda-dir-")?;
    context.ensure_live()?;
    mkdirat(&parent.file, &name, Mode::S_IRWXU).map_err(|e| io(e.into(), Stage::Prepare))?;
    let setup: Result<(File, Identity)> = (|| {
        let directory = open_relative(context, &parent.file, &name, flags)?;
        context.ensure_live()?;
        let meta = descriptor_metadata(&directory)?;
        check_access(meta, Some(current_uid()?), 0o077)?;
        Ok((directory, meta.identity))
    })();
    let (directory, identity) = match setup {
        Ok(value) => value,
        Err(e) => {
            context.cleanup_failed(e.os_code);
            return Err(e);
        }
    };
    let mut pending = Pending {
        context,
        parent: &parent.file,
        name,
        identity,
        published: false,
    };
    before_publish();
    parent.verify_current(context)?;
    context.ensure_live()?;
    if identity_at(&parent.file, &pending.name)? != identity {
        return Err(error(Kind::IdentityChanged, Stage::Prepare));
    }
    context.ensure_live()?;
    match renameat2(
        &parent.file,
        &pending.name,
        &parent.file,
        target,
        RenameFlags::RENAME_NOREPLACE,
    ) {
        Ok(()) => {
            pending.published = true;
            Ok((directory, true))
        }
        Err(nix::errno::Errno::EEXIST) => {
            // A competing creator owns the public name; never call it ours.
            pending.cleanup()?;
            open_relative(context, &parent.file, target, flags).map(|file| (file, false))
        }
        Err(e) => Err(io(e.into(), Stage::Prepare)),
    }
}
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn initialize_child(_: &Context, _: &ParentDir<'_>, _: &Path, _: i32) -> Result<(File, bool)> {
    Err(error(Kind::Unsupported, Stage::Prepare))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::operation::{OperationPool, Outcome};

    #[tokio::test]
    async fn child_observation_distinguishes_missing_from_renamed_after_open() {
        use std::os::unix::fs::DirBuilderExt;
        let root =
            std::env::temp_dir().join(crate::atomic::random_name("soda-child-check-").unwrap());
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let cleanup = root.clone();
        let outcome = OperationPool::new()
            .start(std::time::Duration::from_secs(10), move |ctx| {
                let parent = ParentDir::open(ctx, &root)?;
                let observed = AtomicBool::new(false);
                let name = Path::new("child");
                assert_eq!(
                    ParentDir::open_child_observed(ctx, &parent, name, &observed)
                        .unwrap_err()
                        .kind,
                    Kind::Io(std::io::ErrorKind::NotFound)
                );
                assert!(!observed.load(Ordering::Relaxed));

                std::fs::DirBuilder::new()
                    .mode(0o700)
                    .create(root.join(name))
                    .unwrap();
                let result = ParentDir::child_inner(
                    ctx,
                    &parent,
                    name,
                    false,
                    Some(&observed),
                    || {},
                    || std::fs::rename(root.join(name), root.join("previous")).unwrap(),
                );
                assert_eq!(
                    result.unwrap_err().kind,
                    Kind::Io(std::io::ErrorKind::NotFound)
                );
                parent.verify_current(ctx)?;
                assert!(observed.load(Ordering::Relaxed));
                Ok(())
            })
            .unwrap()
            .wait()
            .await;
        std::fs::remove_dir_all(cleanup).unwrap();
        assert!(matches!(outcome, Outcome::Finished(Ok(()))));
    }

    #[tokio::test]
    async fn stable_read_rejects_a_file_changed_after_its_bytes_were_read() {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        struct Directory(PathBuf);
        impl Drop for Directory {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let root =
            std::env::temp_dir().join(crate::atomic::random_name("soda-stable-read-").unwrap());
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let directory = Directory(root.clone());
        let result = OperationPool::new()
            .start(std::time::Duration::from_secs(10), move |ctx| {
                let path = root.join("value");
                std::fs::write(&path, b"before").unwrap();
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
                let opened = BoundedFile::open(ctx, &path, ReadPolicy::private(32)?)?;
                let error = opened
                    .read_stable_inner(ctx, || {
                        std::fs::write(&path, b"changed-after-read").unwrap();
                    })
                    .unwrap_err();
                assert_eq!(error.kind, Kind::IdentityChanged);
                assert_eq!(error.stage, Stage::Read);
                assert_eq!(std::fs::read(&path).unwrap(), b"changed-after-read");
                Ok(())
            })
            .unwrap()
            .wait()
            .await;
        assert!(matches!(result, Outcome::Finished(Ok(()))));
        drop(directory);
    }
    #[cfg(target_env = "gnu")]
    #[tokio::test]
    async fn child_publication_keeps_its_original_descriptor_after_name_replacement() {
        use std::os::unix::fs::DirBuilderExt;
        let root =
            std::env::temp_dir().join(crate::atomic::random_name("soda-child-race-").unwrap());
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let cleanup = root.clone();
        let outcome = OperationPool::new()
            .start(std::time::Duration::from_secs(10), move |ctx| {
                let parent = ParentDir::open(ctx, &root)?;
                let result = ParentDir::child_inner(
                    ctx,
                    &parent,
                    Path::new(".soda"),
                    true,
                    None,
                    || {
                        std::fs::rename(root.join(".soda"), root.join("original")).unwrap();
                        std::fs::DirBuilder::new()
                            .mode(0o700)
                            .create(root.join(".soda"))
                            .unwrap();
                    },
                    || {},
                );
                assert_eq!(result.unwrap_err().kind, Kind::ParentChanged);
                assert_ne!(
                    metadata(ctx, &root.join(".soda"))?.identity,
                    metadata(ctx, &root.join("original"))?.identity
                );
                assert_eq!(std::fs::read_dir(&root).unwrap().count(), 2);
                Ok(())
            })
            .unwrap()
            .wait()
            .await;
        std::fs::remove_dir_all(cleanup).unwrap();
        assert!(matches!(outcome, Outcome::Finished(Ok(()))));
    }
    #[cfg(target_env = "gnu")]
    #[tokio::test]
    async fn child_publication_does_not_replace_a_competing_empty_directory() {
        use nix::fcntl::OFlag;
        use std::os::unix::fs::DirBuilderExt;
        let root =
            std::env::temp_dir().join(crate::atomic::random_name("soda-child-compete-").unwrap());
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let cleanup = root.clone();
        let outcome = OperationPool::new()
            .start(std::time::Duration::from_secs(10), move |ctx| {
                let parent = ParentDir::open(ctx, &root)?;
                let mut expected = None;
                let flags =
                    (OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC)
                        .bits();
                let (file, created) =
                    initialize_child_inner(ctx, &parent, Path::new(".soda"), flags, || {
                        std::fs::DirBuilder::new()
                            .mode(0o700)
                            .create(root.join(".soda"))
                            .unwrap();
                        expected = Some(metadata(ctx, &root.join(".soda")).unwrap().identity);
                    })?;
                assert!(!created);
                assert_eq!(Some(descriptor_metadata(&file)?.identity), expected);
                assert_eq!(Some(metadata(ctx, &root.join(".soda"))?.identity), expected);
                assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
                Ok(())
            })
            .unwrap()
            .wait()
            .await;
        std::fs::remove_dir_all(cleanup).unwrap();
        assert!(matches!(outcome, Outcome::Finished(Ok(()))));
    }
    #[tokio::test]
    async fn canceled_after_open_does_not_begin_stat() {
        let (ready, entered) = tokio::sync::oneshot::channel();
        let (resume, gate) = std::sync::mpsc::channel();
        let (report, observation) = tokio::sync::oneshot::channel();
        let op = OperationPool::new()
            .start(std::time::Duration::from_secs(10), move |ctx| {
                let file = File::open(std::env::current_exe().unwrap()).unwrap();
                ready.send(()).unwrap();
                gate.recv().unwrap();
                let result = BoundedFile::from_file(
                    ctx,
                    file,
                    ReadPolicy {
                        max_bytes: usize::MAX - 1,
                        expected_uid: None,
                        forbidden_mode: 0,
                    },
                );
                report.send(result.err().map(|e| e.kind)).unwrap();
                Ok(())
            })
            .unwrap();
        entered.await.unwrap();
        let monitor = op.cancellation();
        monitor.cancel();
        resume.send(()).unwrap();
        assert_eq!(observation.await.unwrap(), Some(Kind::Cancelled));
        monitor.settled().await;
    }
    #[tokio::test]
    async fn short_reads_interrupts_and_growth_limit() {
        struct Short {
            data: &'static [u8],
            interrupt: bool,
        }
        impl Read for Short {
            fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                if self.interrupt {
                    self.interrupt = false;
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                if self.data.is_empty() {
                    return Ok(0);
                };
                b[0] = self.data[0];
                self.data = &self.data[1..];
                Ok(1)
            }
        }
        let op = OperationPool::new()
            .start(std::time::Duration::from_secs(10), |ctx| {
                assert_eq!(
                    read_bounded(
                        ctx,
                        &mut Short {
                            data: b"1234",
                            interrupt: true
                        },
                        4
                    )?,
                    b"1234"
                );
                assert_eq!(
                    read_bounded(
                        ctx,
                        &mut Short {
                            data: b"12345",
                            interrupt: true
                        },
                        4
                    )
                    .unwrap_err()
                    .kind,
                    Kind::TooLarge
                );
                assert_eq!(
                    read_bounded(ctx, &mut &b""[..], usize::MAX)
                        .unwrap_err()
                        .kind,
                    Kind::InvalidLimit
                );
                Ok(())
            })
            .unwrap();
        assert!(matches!(op.wait().await, Outcome::Finished(Ok(()))));
    }
}

#[allow(dead_code)] // Used by atomic preparation in T3.
pub(crate) fn nonce() -> Result<[u8; 16]> {
    #[cfg(target_os = "linux")]
    {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|_| error(Kind::Entropy, Stage::Prepare))?;
        Ok(bytes)
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err(error(Kind::Unsupported, Stage::Prepare))
    }
}
