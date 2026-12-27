//! Preparation of private artifacts, not publication of a domain registration.
//! Completed files intentionally remain after later operation cancellation. The
//! caller reports these separately from Context's single public commit effect.
use crate::{
    Error, Kind, Result, Stage,
    file::{self, Metadata, ParentDir},
    operation::Context,
};
use std::{ffi::OsString, path::Path};
pub const ARTIFACT_BYTES: usize = 8 * 1024 * 1024;
pub const DIRECTORY_ENTRIES: usize = 1024;
impl ParentDir<'_> {
    /// Make an empty, anonymous spool in the pinned private state directory.
    /// Callers own the descriptor and choose how many bytes to write.
    #[cfg(target_os = "linux")]
    pub fn anonymous_file(&self, context: &Context) -> Result<std::fs::File> {
        use nix::{
            errno::Errno,
            fcntl::{OFlag, openat},
            sys::stat::Mode,
        };

        file::check_context(self.context, context)?;
        if self.metadata(context)?.mode & 0o077 != 0 {
            return Err(Error::new(Kind::Permissions, Stage::Prepare));
        }
        self.verify_current(context)?;
        let fd = openat(
            &self.file,
            ".",
            OFlag::O_TMPFILE | OFlag::O_EXCL | OFlag::O_RDWR | OFlag::O_CLOEXEC,
            Mode::S_IRUSR | Mode::S_IWUSR,
        )
        .map_err(|errno| match errno {
            Errno::EOPNOTSUPP | Errno::EISDIR | Errno::EINVAL | Errno::ENOENT => {
                Error::new(Kind::Unsupported, Stage::Prepare)
            }
            _ => Error::from_io(errno.into(), Stage::Prepare),
        })?;
        let spool = std::fs::File::from(fd);
        let metadata = file::descriptor_metadata(&spool)?;
        if metadata.file_type != file::FileType::Regular
            || metadata.uid != file::current_uid()?
            || metadata.mode & 0o077 != 0
            || metadata.links != 0
            || metadata.len != 0
        {
            return Err(Error::new(Kind::Permissions, Stage::Prepare));
        }
        self.verify_current(context)?;
        Ok(spool)
    }

    #[cfg(windows)]
    pub fn anonymous_file(&self, context: &Context) -> Result<std::fs::File> {
        use std::os::windows::fs::OpenOptionsExt;
        file::check_context(self.context, context)?;
        self.verify_current(context)?;
        let mut h = std::collections::hash_map::RandomState::new();
        use std::hash::{BuildHasher, Hasher};
        let mut hasher = h.build_hasher();
        hasher.write_u32(std::process::id());
        let name = format!(".soda-spool-{:016x}", hasher.finish());
        let path = self.path().join(name);
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .custom_flags(0x0400_0000) // FILE_FLAG_DELETE_ON_CLOSE
            .open(&path)
            .map_err(|e| Error::from_io(e, Stage::Prepare))
    }

    /// Create one literal, new file in a private directory during preparation.
    /// Never overwrites. 600/700 modes are explicit. This is not a domain commit:
    /// a completed file may remain on any subsequent failure or cancellation.
    pub fn create_artifact_file(
        &self,
        context: &Context,
        name: &Path,
        bytes: &[u8],
        executable: bool,
    ) -> Result<Metadata> {
        create(context, self, name, bytes, executable, || {})
    }
    /// Delete a verified file entry in a private, caller-owned directory.
    /// This housekeeping step does not record the caller's public file commit.
    pub fn remove_private_file(
        &self,
        context: &Context,
        name: &Path,
        expected: Metadata,
    ) -> Result<()> {
        file::check_context(self.context, context)?;
        file::basename(name)?;
        self.verify_current(context)?;
        if self.metadata(context)?.mode & 0o077 != 0 {
            return Err(Error::new(Kind::Permissions, Stage::Cleanup));
        }
        #[cfg(target_os = "linux")]
        {
            use file::{BoundedFile, ReadPolicy};
            use nix::unistd::{UnlinkatFlags, unlinkat};
            let policy = ReadPolicy {
                max_bytes: usize::try_from(expected.len)
                    .map_err(|_| Error::new(Kind::TooLarge, Stage::Cleanup))?,
                expected_uid: Some(file::current_uid()?),
                forbidden_mode: 0o077,
            };
            let file = BoundedFile::open_at(context, self, name, policy)?;
            if file.metadata() != expected {
                return Err(Error::new(Kind::IdentityChanged, Stage::Cleanup));
            }
            self.verify_current(context)?;
            context.ensure_live()?;
            unlinkat(&self.file, name, UnlinkatFlags::NoRemoveDir)
                .map_err(|error| crate::atomic::os(error, Stage::Cleanup))
        }
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            let target = self.path().join(name);
            let meta = std::fs::symlink_metadata(&target)
                .map_err(|e| file::io(e, Stage::Cleanup))?;
            if !meta.file_type().is_file() || meta.len() != expected.len {
                return Err(Error::new(Kind::IdentityChanged, Stage::Cleanup));
            }
            context.ensure_live()?;
            std::fs::remove_file(&target).map_err(|e| file::io(e, Stage::Cleanup))
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        {
            let _ = expected;
            Err(Error::new(Kind::Unsupported, Stage::Cleanup))
        }
    }

    /// Bounded literal names from a separately opened directory description.
    /// Does not follow entries or consume a shared directory stream offset.
    pub fn entry_names(&self, context: &Context, limit: usize) -> Result<Vec<OsString>> {
        file::check_context(self.context, context)?;
        if !(1..=DIRECTORY_ENTRIES).contains(&limit) {
            return Err(Error::new(Kind::InvalidLimit, Stage::Read));
        }
        self.verify_current(context)?;
        #[cfg(target_os = "linux")]
        {
            use nix::{dir::Dir, fcntl::OFlag, sys::stat::Mode};
            use std::os::unix::ffi::OsStrExt;
            let before = self.metadata(context)?;
            let mut stream = Dir::openat(
                &self.file,
                ".",
                OFlag::O_RDONLY
                    | OFlag::O_DIRECTORY
                    | OFlag::O_NOFOLLOW
                    | OFlag::O_NONBLOCK
                    | OFlag::O_CLOEXEC,
                Mode::empty(),
            )
            .map_err(|e| crate::atomic::os(e, Stage::Read))?;
            let mut result = Vec::new();
            for entry in stream.iter() {
                context.ensure_live()?;
                let entry = entry.map_err(|e| crate::atomic::os(e, Stage::Read))?;
                let name = entry.file_name().to_bytes();
                if name == b"." || name == b".." {
                    continue;
                }
                if result.len() == limit {
                    return Err(Error::new(Kind::TooLarge, Stage::Read));
                }
                result
                    .try_reserve(1)
                    .map_err(|_| Error::new(Kind::Allocation, Stage::Read))?;
                result.push(std::ffi::OsStr::from_bytes(name).to_owned());
            }
            self.verify_current(context)?;
            if self.metadata(context)? != before {
                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
            }
            result.sort();
            if result.windows(2).any(|pair| pair[0] == pair[1]) {
                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
            }
            Ok(result)
        }
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            let mut result = Vec::new();
            for entry in std::fs::read_dir(self.path()).map_err(|e| file::io(e, Stage::Read))? {
                context.ensure_live()?;
                let entry = entry.map_err(|e| file::io(e, Stage::Read))?;
                let name = entry.file_name();
                if name == "." || name == ".." {
                    continue;
                }
                if result.len() == limit {
                    return Err(Error::new(Kind::TooLarge, Stage::Read));
                }
                result
                    .try_reserve(1)
                    .map_err(|_| Error::new(Kind::Allocation, Stage::Read))?;
                result.push(name);
            }
            result.sort();
            Ok(result)
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        Err(Error::new(Kind::Unsupported, Stage::Read))
    }
}
fn create(
    context: &Context,
    parent: &ParentDir<'_>,
    name: &Path,
    bytes: &[u8],
    executable: bool,
    after_open: impl FnOnce(),
) -> Result<Metadata> {
    file::check_context(parent.context, context)?;
    file::basename(name)?;
    if bytes.len() > ARTIFACT_BYTES {
        return Err(Error::new(Kind::TooLarge, Stage::Prepare));
    }
    parent.verify_current(context)?;
    if parent.metadata(context)?.mode & 0o077 != 0 {
        return Err(Error::new(Kind::Permissions, Stage::Prepare));
    }
    #[cfg(target_os = "linux")]
    {
        use nix::{
            fcntl::{OFlag, openat},
            sys::stat::{Mode, fchmod},
        };
        use std::{fs::File, io::Write};
        let fd = openat(
            &parent.file,
            name,
            OFlag::O_WRONLY
                | OFlag::O_CREAT
                | OFlag::O_EXCL
                | OFlag::O_NOFOLLOW
                | OFlag::O_NONBLOCK
                | OFlag::O_CLOEXEC,
            Mode::S_IRUSR | Mode::S_IWUSR,
        )
        .map_err(|e| crate::atomic::os(e, Stage::Prepare))?;
        let mut file = File::from(fd);
        let identity = match file::descriptor_metadata(&file) {
            Ok(meta) => meta.identity,
            Err(error) => {
                context.cleanup_failed(error.os_code);
                return Err(error);
            }
        };
        struct Owned<'a, 'op> {
            context: &'a Context,
            parent: &'a ParentDir<'op>,
            name: &'a Path,
            identity: file::Identity,
            keep: bool,
        }
        impl Drop for Owned<'_, '_> {
            fn drop(&mut self) {
                if self.keep {
                    return;
                }
                let result = (|| {
                    match crate::atomic::identity_at(&self.parent.file, self.name) {
                        Ok(id) if id == self.identity => {}
                        Err(error) if error.os_code == Some(2) => return Ok(()),
                        Err(error) => return Err(error),
                        _ => return Err(Error::new(Kind::IdentityChanged, Stage::Cleanup)),
                    }
                    nix::unistd::unlinkat(
                        &self.parent.file,
                        self.name,
                        nix::unistd::UnlinkatFlags::NoRemoveDir,
                    )
                    .map_err(|e| crate::atomic::os(e, Stage::Cleanup))
                })();
                if let Err(error) = result {
                    self.context.cleanup_failed(error.os_code);
                }
            }
        }
        let mut owned = Owned {
            context,
            parent,
            name,
            identity,
            keep: false,
        };
        after_open();
        let mode = if executable { 0o700 } else { 0o600 };
        context.ensure_live()?;
        fchmod(&file, Mode::from_bits_truncate(mode))
            .map_err(|e| crate::atomic::os(e, Stage::Prepare))?;
        let mut remaining = bytes;
        while !remaining.is_empty() {
            context.ensure_live()?;
            match file.write(&remaining[..remaining.len().min(65536)]) {
                Ok(0) => {
                    return Err(Error::from_io(
                        std::io::ErrorKind::WriteZero.into(),
                        Stage::Prepare,
                    ));
                }
                Ok(n) => remaining = &remaining[n..],
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(file::io(e, Stage::Prepare)),
            }
        }
        context.ensure_live()?;
        let meta = file::descriptor_metadata(&file)?;
        if meta.identity != identity || meta.len != bytes.len() as u64 {
            return Err(Error::new(Kind::IdentityChanged, Stage::Prepare));
        }
        if meta.file_type != file::FileType::Regular
            || meta.uid != file::current_uid()?
            || meta.mode != mode
        {
            return Err(Error::new(Kind::Permissions, Stage::Prepare));
        }
        parent.verify_current(context)?;
        if crate::atomic::identity_at(&parent.file, name)? != identity {
            return Err(Error::new(Kind::IdentityChanged, Stage::Prepare));
        }
        owned.keep = true;
        Ok(meta)
    }
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        use std::io::Write;
        let _ = executable;
        let target = parent.path().join(name);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|e| file::io(e, Stage::Prepare))?;
        after_open();
        if let Err(e) = context.ensure_live() {
            drop(file);
            let _ = std::fs::remove_file(&target);
            return Err(e);
        }
        if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = std::fs::remove_file(&target);
            return Err(file::io(e, Stage::Prepare));
        }
        file::descriptor_metadata(&file)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        let _ = (executable, after_open);
        Err(Error::new(Kind::Unsupported, Stage::Prepare))
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::{
        TargetEffect,
        operation::{OperationPool, Outcome},
    };
    use std::{fs, os::unix::fs::DirBuilderExt, path::PathBuf, time::Duration};
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "soda-artifact-gate-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[tokio::test]
    async fn anonymous_spool_has_no_name_and_remains_usable_through_its_fd() {
        use std::io::{Read, Seek, Write};
        use std::os::unix::fs::MetadataExt;

        let temp = Temp::new();
        let root = temp.0.clone();
        let outcome = OperationPool::new()
            .start(Duration::from_secs(3), move |ctx| {
                let parent = ParentDir::open(ctx, &root)?;
                let mut file = parent.anonymous_file(ctx)?;
                let metadata = file.metadata().unwrap();
                assert_eq!(metadata.nlink(), 0);
                assert_eq!(metadata.mode() & 0o777, 0o600);
                file.write_all(b"owned bytes").unwrap();
                file.rewind().unwrap();
                let mut data = Vec::new();
                file.read_to_end(&mut data).unwrap();
                assert_eq!(data, b"owned bytes");
                assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
                Ok(())
            })
            .unwrap()
            .wait()
            .await;
        match outcome {
            Outcome::Finished(result) => result.unwrap(),
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn foreign_target_after_open_is_preserved_and_cleanup_is_incomplete() {
        let temp = Temp::new();
        let root = temp.0.clone();
        let outcome = OperationPool::new()
            .start(Duration::from_secs(5), move |ctx| {
                let parent = ParentDir::open(ctx, &root)?;
                create(ctx, &parent, Path::new("file"), b"owned", false, || {
                    fs::rename(root.join("file"), root.join("moved-owned")).unwrap();
                    fs::write(root.join("file"), b"foreign").unwrap();
                })
            })
            .unwrap()
            .wait()
            .await;
        match outcome {
            Outcome::Finished(Err(error)) => {
                assert_eq!(error.kind, Kind::IdentityChanged);
                assert!(error.cleanup_incomplete);
                assert_eq!(error.effect, TargetEffect::None);
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(fs::read(temp.0.join("file")).unwrap(), b"foreign");
        assert_eq!(fs::read(temp.0.join("moved-owned")).unwrap(), b"owned");
    }
    #[tokio::test]
    async fn parent_replacement_cleans_only_the_original_pinned_directory() {
        let temp = Temp::new();
        let root = temp.0.join("root");
        let moved = temp.0.join("moved");
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let observed = root.clone();
        let retained = moved.clone();
        let outcome = OperationPool::new()
            .start(Duration::from_secs(5), move |ctx| {
                let parent = ParentDir::open(ctx, &root)?;
                create(ctx, &parent, Path::new("file"), b"owned", false, || {
                    fs::rename(&root, &moved).unwrap();
                    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
                    fs::write(root.join("file"), b"foreign").unwrap();
                })
            })
            .unwrap()
            .wait()
            .await;
        match outcome {
            Outcome::Finished(Err(error)) => {
                assert_eq!(error.kind, Kind::ParentChanged);
                assert!(!error.cleanup_incomplete);
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(fs::read(observed.join("file")).unwrap(), b"foreign");
        assert!(!retained.join("file").exists());
    }
    #[tokio::test]
    async fn caller_drop_retains_worker_and_real_open_file_until_cancel_cleanup() {
        let temp = Temp::new();
        let root = temp.0.clone();
        let path = root.join("file");
        let pool = OperationPool::with_limit(1).unwrap();
        let (ready, entered) = tokio::sync::oneshot::channel();
        let (leave, wait) = std::sync::mpsc::channel();
        let op = pool
            .start(Duration::from_secs(5), move |ctx| {
                let parent = ParentDir::open(ctx, &root)?;
                create(ctx, &parent, Path::new("file"), b"cancelled", false, || {
                    ready.send(()).unwrap();
                    wait.recv_timeout(Duration::from_secs(5)).unwrap();
                })
            })
            .unwrap();
        tokio::time::timeout(Duration::from_secs(3), entered)
            .await
            .unwrap()
            .unwrap();
        drop(op);
        assert_eq!(pool.in_flight(), 1);
        assert!(path.exists());
        assert!(
            fs::read_dir("/proc/self/fd")
                .unwrap()
                .filter_map(|e| e.ok())
                .any(|e| fs::read_link(e.path()).ok().as_ref() == Some(&path))
        );
        leave.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(3), async {
            while pool.in_flight() != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(!path.exists());
    }
    #[tokio::test]
    async fn cancelled_later_operation_keeps_completed_artifact_without_a_public_effect() {
        let temp = Temp::new();
        let root = temp.0.clone();
        let (ready, entered) = tokio::sync::oneshot::channel();
        let (leave, wait) = std::sync::mpsc::channel();
        let op = OperationPool::new()
            .start(Duration::from_secs(5), move |ctx| {
                let parent = ParentDir::open(ctx, &root)?;
                parent.create_artifact_file(ctx, Path::new("file"), b"retained", false)?;
                ready.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(5)).unwrap();
                ctx.ensure_live()
            })
            .unwrap();
        entered.await.unwrap();
        op.cancellation().cancel();
        leave.send(()).unwrap();
        match op.wait().await {
            Outcome::Cancelled(monitor) => {
                let settlement = monitor.settled().await;
                assert_eq!(settlement.effect, TargetEffect::None);
                assert!(!settlement.cleanup_incomplete);
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(fs::read(temp.0.join("file")).unwrap(), b"retained");
    }
}
