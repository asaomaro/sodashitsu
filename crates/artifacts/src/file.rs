//! Pinned, project-relative files. This is filesystem validation, not authorization.
use crate::{Error, RelativePath, Result, Stamp, limits};
use std::{
    fmt,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct Cancellation {
    cancelled: Arc<AtomicBool>,
    deadline: Instant,
}
impl Cancellation {
    pub fn new(timeout: Duration) -> Result<Self> {
        if timeout.is_zero() {
            return Err(Error::Invalid);
        }
        Ok(Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            deadline: Instant::now().checked_add(timeout).ok_or(Error::Invalid)?,
        })
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub fn check(&self) -> Result<()> {
        if self.cancelled.load(Ordering::Acquire) || Instant::now() >= self.deadline {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
}
impl fmt::Debug for Cancellation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Cancellation(..)")
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use nix::{
        fcntl::{AtFlags, OFlag, open, openat},
        sys::stat::{Mode, fstatat},
    };
    use std::{
        fs::{self, File, Metadata},
        io,
        os::{
            fd::AsRawFd,
            unix::fs::{FileExt, MetadataExt, OpenOptionsExt},
        },
        path::PathBuf,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Identity {
        device: u64,
        inode: u64,
    }
    impl Identity {
        fn of(meta: &Metadata) -> Self {
            Self {
                device: meta.dev(),
                inode: meta.ino(),
            }
        }
    }
    struct Directory {
        name: String,
        identity: Identity,
    }
    pub struct SelectedFile {
        logical_root: PathBuf,
        absolute_logical: Option<PathBuf>,
        canonical_root: PathBuf,
        root: File,
        root_identity: Identity,
        directories: Vec<Directory>,
        basename: String,
        file: File,
        stamp: Stamp,
        ctime: (i64, i64),
        links: u64,
    }
    fn meta(file: &File) -> Result<Metadata> {
        file.metadata().map_err(|_| Error::Io)
    }
    fn stamp(meta: &Metadata) -> Result<Stamp> {
        if !meta.is_file() {
            return Err(Error::Invalid);
        }
        Stamp::new(
            meta.len(),
            meta.dev(),
            meta.ino(),
            meta.mtime(),
            u32::try_from(meta.mtime_nsec()).map_err(|_| Error::Invalid)?,
        )
    }
    fn child(parent: &File, name: &str, directory: bool) -> Result<File> {
        let mut flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;
        if directory {
            flags |= OFlag::O_DIRECTORY;
        }
        openat(parent, Path::new(name), flags, Mode::empty())
            .map(File::from)
            .map_err(|_| Error::Io)
    }
    fn path_child(parent: &File, name: &str, directory: bool) -> Result<File> {
        let mut flags = OFlag::O_PATH | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
        if directory {
            flags |= OFlag::O_DIRECTORY;
        }
        openat(parent, Path::new(name), flags, Mode::empty())
            .map(File::from)
            .map_err(|_| Error::Io)
    }
    fn linked_identity(
        parent: &File,
        name: &str,
        identity: Identity,
        directory: bool,
    ) -> Result<()> {
        let st = fstatat(parent, Path::new(name), AtFlags::AT_SYMLINK_NOFOLLOW)
            .map_err(|_| Error::Changed)?;
        let kind = st.st_mode & nix::libc::S_IFMT;
        if st.st_dev != identity.device
            || st.st_ino != identity.inode
            || kind
                != if directory {
                    nix::libc::S_IFDIR
                } else {
                    nix::libc::S_IFREG
                }
        {
            return Err(Error::Changed);
        }
        Ok(())
    }
    impl SelectedFile {
        pub fn open(
            root: &Path,
            path: &RelativePath,
            expected: Stamp,
            cancel: &Cancellation,
        ) -> Result<Self> {
            Self::open_with(root, path, expected, cancel, || {})
        }
        // The private hook gives unit tests an actual filesystem race at open.
        fn open_with(
            root: &Path,
            path: &RelativePath,
            expected: Stamp,
            cancel: &Cancellation,
            mut before_file: impl FnMut(),
        ) -> Result<Self> {
            cancel.check()?;
            if !root.is_absolute() {
                return Err(Error::Invalid);
            }
            let canonical_root = fs::canonicalize(root).map_err(|_| Error::Io)?;
            let before = fs::symlink_metadata(&canonical_root).map_err(|_| Error::Io)?;
            if !before.is_dir() {
                return Err(Error::Invalid);
            }
            cancel.check()?;
            let root_file = fs::OpenOptions::new()
                .read(true)
                .custom_flags(
                    (OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC)
                        .bits(),
                )
                .open(&canonical_root)
                .map_err(|_| Error::Io)?;
            let opened = meta(&root_file)?;
            let root_identity = Identity::of(&before);
            if !opened.is_dir() || Identity::of(&opened) != root_identity {
                return Err(Error::Changed);
            }
            let mut names = path.components().peekable();
            let mut directories: Vec<Directory> = Vec::new();
            let mut current_directory: Option<File> = None;
            while let Some(name) = names.next() {
                cancel.check()?;
                let parent = current_directory.as_ref().unwrap_or(&root_file);
                if names.peek().is_some() {
                    let file = child(parent, name, true)?;
                    let m = meta(&file)?;
                    if !m.is_dir() {
                        return Err(Error::Invalid);
                    }
                    let identity = Identity::of(&m);
                    linked_identity(parent, name, identity, true)?;
                    directories.push(Directory {
                        name: name.to_owned(),
                        identity,
                    });
                    current_directory = Some(file);
                } else {
                    before_file();
                    cancel.check()?;
                    let file = child(parent, name, false)?;
                    let m = meta(&file)?;
                    if stamp(&m)? != expected {
                        return Err(Error::Changed);
                    }
                    let selected = Self {
                        logical_root: root.to_owned(),
                        absolute_logical: None,
                        canonical_root,
                        root: root_file,
                        root_identity,
                        directories,
                        basename: name.to_owned(),
                        file,
                        stamp: expected,
                        ctime: (m.ctime(), m.ctime_nsec()),
                        links: m.nlink(),
                    };
                    selected.stat(cancel)?;
                    return Ok(selected);
                }
            }
            Err(Error::Invalid)
        }
        /// Open only the already verified absolute target. No path fallback follows the O_PATH FD.
        pub fn open_absolute(
            logical: &Path,
            canonical: &Path,
            expected: Stamp,
            expected_ctime: (i64, i64),
            cancel: &Cancellation,
        ) -> Result<Self> {
            cancel.check()?;
            if !logical.is_absolute()
                || !canonical.is_absolute()
                || fs::canonicalize(logical).map_err(|_| Error::Changed)? != canonical
            {
                return Err(Error::Changed);
            }
            let names: Vec<_> = canonical
                .components()
                .map(|c| match c {
                    std::path::Component::RootDir => Ok(None),
                    std::path::Component::Normal(n) => n.to_str().map(Some).ok_or(Error::Invalid),
                    _ => Err(Error::Invalid),
                })
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
            if names.is_empty() || names.len() > 128 {
                return Err(Error::Invalid);
            }
            let root = File::from(
                open(
                    Path::new("/"),
                    OFlag::O_PATH | OFlag::O_DIRECTORY | OFlag::O_CLOEXEC,
                    Mode::empty(),
                )
                .map_err(|_| Error::Io)?,
            );
            let root_identity = Identity::of(&meta(&root)?);
            let mut directories = Vec::new();
            let mut current: Option<File> = None;
            for name in &names[..names.len() - 1] {
                cancel.check()?;
                let parent = current.as_ref().unwrap_or(&root);
                let next = path_child(parent, name, true)?;
                let metadata = meta(&next)?;
                let identity = Identity::of(&metadata);
                linked_identity(parent, name, identity, true)?;
                directories.push(Directory {
                    name: (*name).to_owned(),
                    identity,
                });
                current = Some(next);
            }
            let basename = names[names.len() - 1];
            let parent = current.as_ref().unwrap_or(&root);
            let pinned = path_child(parent, basename, false)?;
            let metadata = meta(&pinned)?;
            if stamp(&metadata)? != expected
                || (metadata.ctime(), metadata.ctime_nsec()) != expected_ctime
            {
                return Err(Error::Changed);
            }
            linked_identity(parent, basename, Identity::of(&metadata), false)?;
            cancel.check()?;
            let file = fs::OpenOptions::new()
                .read(true)
                .custom_flags((OFlag::O_NONBLOCK | OFlag::O_CLOEXEC).bits())
                .open(format!("/proc/self/fd/{}", pinned.as_raw_fd()))
                .map_err(|_| Error::Io)?;
            let opened = meta(&file)?;
            if stamp(&opened)? != expected
                || (opened.ctime(), opened.ctime_nsec()) != expected_ctime
                || opened.nlink() != metadata.nlink()
            {
                return Err(Error::Changed);
            }
            let selected = Self {
                logical_root: PathBuf::from("/"),
                absolute_logical: Some(logical.to_owned()),
                canonical_root: PathBuf::from("/"),
                root,
                root_identity,
                directories,
                basename: basename.to_owned(),
                file,
                stamp: expected,
                ctime: expected_ctime,
                links: metadata.nlink(),
            };
            selected.stat(cancel)?;
            Ok(selected)
        }
        pub fn stamp(&self) -> Stamp {
            self.stamp
        }
        /// Metadata of the pinned project, never an authorization or raw FD.
        pub fn project_identity(&self) -> (u64, u64) {
            (self.root_identity.device, self.root_identity.inode)
        }
        /// Check both the held file and its current project-relative path chain.
        pub fn stat(&self, cancel: &Cancellation) -> Result<Stamp> {
            cancel.check()?;
            if let Some(logical) = &self.absolute_logical {
                let mut expected = self.canonical_root.clone();
                for directory in &self.directories {
                    expected.push(&directory.name);
                }
                expected.push(&self.basename);
                if fs::canonicalize(logical).map_err(|_| Error::Changed)? != expected {
                    return Err(Error::Changed);
                }
            }
            if fs::canonicalize(&self.logical_root).map_err(|_| Error::Changed)?
                != self.canonical_root
            {
                return Err(Error::Changed);
            }
            let current = fs::symlink_metadata(&self.canonical_root).map_err(|_| Error::Changed)?;
            if !current.is_dir() || Identity::of(&current) != self.root_identity {
                return Err(Error::Changed);
            }
            let mut current_directory: Option<File> = None;
            for directory in &self.directories {
                cancel.check()?;
                let parent = current_directory.as_ref().unwrap_or(&self.root);
                linked_identity(parent, &directory.name, directory.identity, true)?;
                let opened = if self.absolute_logical.is_some() {
                    path_child(parent, &directory.name, true)?
                } else {
                    child(parent, &directory.name, true)?
                };
                let metadata = meta(&opened)?;
                if !metadata.is_dir() || Identity::of(&metadata) != directory.identity {
                    return Err(Error::Changed);
                }
                current_directory = Some(opened);
            }
            let parent = current_directory.as_ref().unwrap_or(&self.root);
            linked_identity(
                parent,
                &self.basename,
                Identity {
                    device: self.stamp.device(),
                    inode: self.stamp.inode(),
                },
                false,
            )?;
            let m = meta(&self.file)?;
            if stamp(&m)? != self.stamp
                || (m.ctime(), m.ctime_nsec()) != self.ctime
                || m.nlink() != self.links
            {
                return Err(Error::Changed);
            }
            cancel.check()?;
            Ok(self.stamp)
        }
        pub fn read(&self, offset: u64, cancel: &Cancellation) -> Result<Vec<u8>> {
            self.stat(cancel)?;
            if offset > self.stamp.size() {
                return Err(Error::Invalid);
            }
            let count = (self.stamp.size() - offset).min(limits::CHUNK_BYTES as u64) as usize;
            let mut bytes = vec![0; count];
            let mut done = 0;
            while done < count {
                cancel.check()?;
                match self.file.read_at(&mut bytes[done..], offset + done as u64) {
                    Ok(0) => return Err(Error::Changed),
                    Ok(n) => done += n,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => return Err(Error::Io),
                }
            }
            self.stat(cancel)?;
            Ok(bytes)
        }
    }
    impl fmt::Debug for SelectedFile {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_struct("SelectedFile")
                .field("bytes", &self.stamp.size())
                .finish_non_exhaustive()
        }
    }

    #[cfg(test)]
    mod tests;
}
#[cfg(target_os = "linux")]
pub use linux::SelectedFile;

#[cfg(not(target_os = "linux"))]
pub struct SelectedFile;
#[cfg(not(target_os = "linux"))]
impl SelectedFile {
    pub fn open(_: &Path, _: &RelativePath, _: Stamp, _: &Cancellation) -> Result<Self> {
        Err(Error::Unsupported)
    }
    pub fn open_absolute(
        _: &Path,
        _: &Path,
        _: Stamp,
        _: (i64, i64),
        _: &Cancellation,
    ) -> Result<Self> {
        Err(Error::Unsupported)
    }
    pub fn stat(&self, _: &Cancellation) -> Result<Stamp> {
        Err(Error::Unsupported)
    }
    pub fn read(&self, _: u64, _: &Cancellation) -> Result<Vec<u8>> {
        Err(Error::Unsupported)
    }
}
