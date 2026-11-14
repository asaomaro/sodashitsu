//! Same-descriptor validation and bounded reads. Linux local-filesystem backend.
use crate::{Error, Kind, Result, Stage, operation::Context};
use std::{
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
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
    #[cfg(not(target_os = "linux"))]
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
            mtime: (meta.mtime(), meta.mtime_nsec()),
            ctime: (meta.ctime(), meta.ctime_nsec()),
        })
    }
    #[cfg(not(target_os = "linux"))]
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
    #[cfg(not(target_os = "linux"))]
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
        let flags = (nix::fcntl::OFlag::O_RDONLY
            | nix::fcntl::OFlag::O_NOFOLLOW
            | nix::fcntl::OFlag::O_NONBLOCK
            | nix::fcntl::OFlag::O_CLOEXEC)
            .bits();
        #[cfg(not(target_os = "linux"))]
        let flags = 0;
        Self::from_file(
            context,
            open_relative(context, &parent.file, name, flags)?,
            policy,
        )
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
/// Canonical parent pinned by an open directory descriptor. Paths are redacted in Debug.
pub struct ParentDir<'op> {
    pub(crate) file: File,
    pub(crate) context: &'op Context,
    logical: PathBuf,
    canonical: PathBuf,
    identity: Identity,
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
        let canonical = canonicalize(context, path)?;
        let file = open_path(context, &canonical, true)?;
        context.ensure_live()?;
        let meta = descriptor_metadata(&file)?;
        if meta.file_type != FileType::Directory {
            return Err(error(Kind::NotDirectory, Stage::Stat));
        }
        check_access(meta, Some(current_uid()?), 0o022)?;
        let parent = Self {
            file,
            context,
            logical: path.to_owned(),
            canonical,
            identity: meta.identity,
        };
        parent.verify_current(context)?;
        Ok(parent)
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
        Self::open(context, path)
    }
    pub fn path(&self) -> &Path {
        &self.canonical
    }
    pub fn identity(&self) -> Identity {
        self.identity
    }
    pub fn verify_current(&self, context: &Context) -> Result<()> {
        check_context(self.context, context)?;
        if canonicalize(context, &self.logical)? != self.canonical {
            return Err(error(Kind::ParentChanged, Stage::Stat));
        }
        let file = open_path(context, &self.canonical, true)?;
        context.ensure_live()?;
        let meta = descriptor_metadata(&file)?;
        if meta.identity != self.identity {
            return Err(error(Kind::ParentChanged, Stage::Stat));
        }
        check_access(meta, Some(current_uid()?), 0o022)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::operation::{OperationPool, Outcome};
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
