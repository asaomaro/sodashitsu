//! Cooperative native local-filesystem leases with ownership verification.
use crate::{Result, file::ParentDir, operation::Context};
use std::{path::Path, time::Duration};
#[derive(Clone, Copy, Debug)]
pub struct LockOptions {
    pub retry: Duration,
    pub stale_after: Duration,
}
impl Default for LockOptions {
    fn default() -> Self {
        Self {
            retry: Duration::from_millis(50),
            stale_after: Duration::from_secs(30),
        }
    }
}
#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::{
        Error, Kind, Stage,
        atomic::{identity_at, os, random_name},
        file::{self, FileType, Identity, Metadata},
    };
    use nix::{
        fcntl::{Flock, FlockArg, OFlag},
        sys::stat::{Mode, fchmod},
        unistd::{UnlinkatFlags, unlinkat},
    };
    use std::{
        fs::File,
        io::{Read, Seek, SeekFrom, Write},
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };
    fn error(kind: Kind) -> Error {
        Error::new(kind, Stage::Lock)
    }
    fn check_meta(meta: Metadata) -> Result<()> {
        if meta.file_type != FileType::Regular {
            return Err(error(Kind::NotRegular));
        }
        if meta.uid != file::current_uid()? {
            return Err(error(Kind::WrongOwner));
        }
        if meta.mode & 0o022 != 0 {
            return Err(error(Kind::Permissions));
        }
        if meta.len > 128 {
            return Err(error(Kind::TooLarge));
        }
        Ok(())
    }
    fn live(ctx: Option<&Context>) -> Result<()> {
        if let Some(ctx) = ctx {
            ctx.ensure_live()?;
        }
        Ok(())
    }
    fn mark(file: &File, ctx: Option<&Context>) -> Result<Vec<u8>> {
        live(ctx)?;
        let mut file = file;
        file.seek(SeekFrom::Start(0))
            .map_err(|e| file::io(e, Stage::Lock))?;
        let mut bytes = [0; 129];
        let mut used = 0;
        loop {
            live(ctx)?;
            let n = match file.read(&mut bytes[used..]) {
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(file::io(e, Stage::Lock)),
            };
            if n == 0 {
                return Ok(bytes[..used].to_vec());
            }
            used += n;
            if used > 128 {
                return Err(error(Kind::TooLarge));
            }
        }
    }
    fn old_enough(meta: Metadata, stale: Duration) -> bool {
        let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
            return false;
        };
        let now = i128::from(now.as_secs()) * 1_000_000_000 + i128::from(now.subsec_nanos());
        let stamp = i128::from(meta.mtime.0) * 1_000_000_000 + i128::from(meta.mtime.1);
        let age = now - stamp;
        age >= 0 && age as u128 >= stale.as_nanos()
    }
    fn clear_stale(
        context: &Context,
        parent: &ParentDir<'_>,
        name: &Path,
        stale: Duration,
    ) -> Result<bool> {
        let file = match file::open_relative(
            context,
            &parent.file,
            name,
            (OFlag::O_RDWR | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC).bits(),
        ) {
            Ok(file) => file,
            Err(e) if e.os_code == Some(nix::libc::ENOENT) => return Ok(true),
            Err(e) => return Err(e),
        };
        context.ensure_live()?;
        let initial = file::descriptor_metadata(&file)?;
        check_meta(initial)?;
        if !old_enough(initial, stale) {
            return Ok(false);
        }
        context.ensure_live()?;
        let guard = match Flock::lock(file, FlockArg::LockExclusiveNonblock) {
            Ok(guard) => guard,
            Err((_, nix::errno::Errno::EWOULDBLOCK)) => return Ok(false),
            Err((_, e)) => return Err(os(e, Stage::Lock)),
        };
        context.ensure_live()?;
        let first = file::descriptor_metadata(&guard)?;
        check_meta(first)?;
        if !old_enough(first, stale) {
            return Ok(false);
        }
        let before = mark(&guard, Some(context))?;
        context.ensure_live()?;
        let second = file::descriptor_metadata(&guard)?;
        let after = mark(&guard, Some(context))?;
        context.ensure_live()?;
        let third = file::descriptor_metadata(&guard)?;
        if first != second || second != third || before != after || !old_enough(third, stale) {
            return Ok(false);
        }
        context.ensure_live()?;
        match identity_at(&parent.file, name) {
            Ok(id) if id == first.identity => {}
            Ok(_) => return Ok(false),
            Err(e) if e.os_code == Some(nix::libc::ENOENT) => return Ok(true),
            Err(e) => return Err(e),
        }
        context.ensure_live()?;
        unlinkat(&parent.file, name, UnlinkatFlags::NoRemoveDir).map_err(|e| os(e, Stage::Lock))?;
        Ok(true)
    }
    pub struct LockLease<'op> {
        context: &'op Context,
        parent: &'op ParentDir<'op>,
        target: PathBuf,
        name: PathBuf,
        guard: Flock<File>,
        identity: Identity,
        mark: Vec<u8>,
        released: bool,
    }
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Acquisition {
        Created,
        Locked,
    }
    impl std::fmt::Debug for LockLease<'_> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("LockLease")
                .field("identity", &self.identity)
                .finish_non_exhaustive()
        }
    }
    impl<'op> LockLease<'op> {
        pub fn acquire(
            context: &'op Context,
            parent: &'op ParentDir<'op>,
            target: &Path,
            options: LockOptions,
        ) -> Result<Self> {
            Self::acquire_with(context, parent, target, options, |_| {})
        }

        fn acquire_with(
            context: &'op Context,
            parent: &'op ParentDir<'op>,
            target: &Path,
            options: LockOptions,
            observe: impl Fn(Acquisition),
        ) -> Result<Self> {
            file::check_context(parent.context, context)?;
            crate::file::basename(target)?;
            if options.retry.is_zero() {
                return Err(error(Kind::InvalidLimit));
            }
            let mut name = target.as_os_str().to_owned();
            name.push(".lock");
            let name = PathBuf::from(name);
            let mark = random_name(&format!("{}:", std::process::id()))?
                .as_os_str()
                .as_encoded_bytes()
                .to_vec();
            loop {
                parent.verify_current(context)?;
                context.ensure_live()?;
                match nix::fcntl::openat(
                    &parent.file,
                    &name,
                    OFlag::O_RDWR
                        | OFlag::O_CREAT
                        | OFlag::O_EXCL
                        | OFlag::O_NOFOLLOW
                        | OFlag::O_NONBLOCK
                        | OFlag::O_CLOEXEC,
                    Mode::S_IRUSR | Mode::S_IWUSR,
                ) {
                    Ok(fd) => {
                        let file = File::from(fd);
                        let meta = file::descriptor_metadata(&file)
                            .inspect_err(|error| context.cleanup_failed(error.os_code))?;
                        observe(Acquisition::Created);
                        let preserve_error = |file, error| {
                            if let Err(cleanup) =
                                remove_unclaimed(file, parent, &name, meta.identity)
                            {
                                context.cleanup_failed(cleanup.os_code);
                            }
                            error
                        };
                        let setup: Result<()> = (|| {
                            context.ensure_live()?;
                            check_meta(meta)?;
                            context.ensure_live()?;
                            fchmod(&file, Mode::S_IRUSR | Mode::S_IWUSR)
                                .map_err(|e| os(e, Stage::Lock))?;
                            context.ensure_live()
                        })();
                        if let Err(error) = setup {
                            return Err(preserve_error(file, error));
                        }
                        let guard = Flock::lock(file, FlockArg::LockExclusiveNonblock).map_err(
                            |(file, error)| preserve_error(file, os(error, Stage::Lock)),
                        )?;
                        let mut lease = Self {
                            context,
                            parent,
                            target: target.to_owned(),
                            name: name.clone(),
                            guard,
                            identity: meta.identity,
                            mark: Vec::with_capacity(mark.len()),
                            released: false,
                        };
                        observe(Acquisition::Locked);
                        let mut remaining = mark.as_slice();
                        while !remaining.is_empty() {
                            context.ensure_live()?;
                            match lease.guard.write(remaining) {
                                Ok(0) => {
                                    return Err(Error::from_io(
                                        std::io::ErrorKind::WriteZero.into(),
                                        Stage::Lock,
                                    ));
                                }
                                Ok(n) => {
                                    lease.mark.extend_from_slice(&remaining[..n]);
                                    remaining = &remaining[n..];
                                }
                                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                                Err(e) => return Err(file::io(e, Stage::Lock)),
                            }
                        }
                        lease.verify(context)?;
                        return Ok(lease);
                    }
                    Err(nix::errno::Errno::EEXIST) => {
                        if clear_stale(context, parent, &name, options.stale_after)? {
                            continue;
                        }
                        context.wait(options.retry)?;
                    }
                    Err(e) => return Err(os(e, Stage::Lock)),
                }
            }
        }
        pub fn verify(&self, context: &Context) -> Result<()> {
            crate::file::check_context(self.context, context)?;
            self.parent.verify_current(context)?;
            self.verify_owned(Some(context))
        }
        pub(crate) fn verify_for(
            &self,
            context: &Context,
            parent: &ParentDir<'_>,
            target: &Path,
        ) -> Result<()> {
            if parent.identity() != self.parent.identity() || target != self.target {
                return Err(error(Kind::LockLost));
            }
            self.verify(context)
        }
        fn verify_owned(&self, context: Option<&Context>) -> Result<()> {
            live(context)?;
            let first = file::descriptor_metadata(&self.guard)?;
            check_meta(first)?;
            if first.identity != self.identity || mark(&self.guard, context)? != self.mark {
                return Err(error(Kind::LockLost));
            }
            live(context)?;
            let second = file::descriptor_metadata(&self.guard)?;
            if first != second {
                return Err(error(Kind::LockLost));
            }
            live(context)?;
            if identity_at(&self.parent.file, &self.name)? != self.identity {
                return Err(error(Kind::LockLost));
            }
            Ok(())
        }
        fn remove_owned(&self) -> Result<()> {
            self.verify_owned(None)?;
            unlinkat(&self.parent.file, &self.name, UnlinkatFlags::NoRemoveDir)
                .map_err(|e| os(e, Stage::Cleanup))
        }
        pub fn release(mut self) -> Result<()> {
            let result = self.remove_owned();
            self.released = true;
            if let Err(e) = result {
                self.context.cleanup_failed(e.os_code);
            }
            result
        }
    }
    fn remove_unclaimed(
        file: File,
        parent: &ParentDir<'_>,
        name: &Path,
        owned: Identity,
    ) -> Result<()> {
        // A stale-lock collector can replace this name once it acquires the flock.
        let _guard = Flock::lock(file, FlockArg::LockExclusiveNonblock)
            .map_err(|(_, error)| os(error, Stage::Cleanup))?;
        match identity_at(&parent.file, name) {
            Ok(current) if current == owned => {
                unlinkat(&parent.file, name, UnlinkatFlags::NoRemoveDir)
                    .map_err(|error| os(error, Stage::Cleanup))
            }
            Ok(_) => Err(error(Kind::LockLost)),
            Err(error) if error.os_code == Some(nix::libc::ENOENT) => Ok(()),
            Err(error) => Err(error),
        }
    }
    impl Drop for LockLease<'_> {
        fn drop(&mut self) {
            if !self.released
                && let Err(e) = self.remove_owned()
            {
                self.context.cleanup_failed(e.os_code);
            }
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::operation::{CancelDecision, OperationPool, Outcome};

        async fn cancellation_releases_a_partial_acquisition(stage: Acquisition) {
            let root = std::env::temp_dir().join(random_name("soda-lock-acquire-").unwrap());
            std::fs::create_dir(&root).unwrap();
            let pool = OperationPool::new();
            let wait = Duration::from_secs(3);
            let worker_root = root.clone();
            let (entered, observed) = tokio::sync::oneshot::channel();
            let (release, resume) = std::sync::mpsc::channel();
            let operation = pool
                .start(wait, move |context| {
                    let parent = ParentDir::open(context, &worker_root)?;
                    let entered = std::cell::RefCell::new(Some(entered));
                    LockLease::acquire_with(
                        context,
                        &parent,
                        Path::new("memo"),
                        LockOptions::default(),
                        |current| {
                            if current == stage {
                                entered.borrow_mut().take().unwrap().send(()).unwrap();
                                let _ = resume.recv_timeout(wait);
                            }
                        },
                    )?
                    .release()
                })
                .unwrap();
            tokio::time::timeout(wait, observed).await.unwrap().unwrap();
            let monitor = operation.cancellation();
            assert_eq!(monitor.cancel(), CancelDecision::Cancelled);
            release.send(()).unwrap();
            assert!(matches!(operation.wait().await, Outcome::Cancelled(_)));
            let settlement = tokio::time::timeout(wait, monitor.settled()).await.unwrap();
            assert!(
                !root.join("memo.lock").exists(),
                "unfinished acquisition left a lock"
            );
            assert!(!settlement.cleanup_incomplete);

            let next_root = root.clone();
            let next = pool
                .start(wait, move |context| {
                    let parent = ParentDir::open(context, &next_root)?;
                    LockLease::acquire(context, &parent, Path::new("memo"), LockOptions::default())?
                        .release()
                })
                .unwrap();
            assert!(matches!(next.wait().await, Outcome::Finished(Ok(()))));
            std::fs::remove_dir(root).unwrap();
        }

        #[tokio::test]
        async fn cancellation_after_create_removes_the_unclaimed_lock() {
            cancellation_releases_a_partial_acquisition(Acquisition::Created).await;
        }

        #[tokio::test]
        async fn cancellation_before_marker_removes_the_uninitialized_lock() {
            cancellation_releases_a_partial_acquisition(Acquisition::Locked).await;
        }

        #[tokio::test]
        async fn cancellation_leaves_the_name_while_another_collector_has_the_flock() {
            let root = std::env::temp_dir().join(random_name("soda-lock-collector-").unwrap());
            std::fs::create_dir(&root).unwrap();
            let pool = OperationPool::new();
            let wait = Duration::from_secs(3);
            let worker_root = root.clone();
            let (entered, observed) = tokio::sync::oneshot::channel();
            let (release, resume) = std::sync::mpsc::channel();
            let operation = pool
                .start(wait, move |context| {
                    let parent = ParentDir::open(context, &worker_root)?;
                    let entered = std::cell::RefCell::new(Some(entered));
                    LockLease::acquire_with(
                        context,
                        &parent,
                        Path::new("memo"),
                        LockOptions::default(),
                        |current| {
                            if current == Acquisition::Created {
                                entered.borrow_mut().take().unwrap().send(()).unwrap();
                                let _ = resume.recv_timeout(wait);
                            }
                        },
                    )?
                    .release()
                })
                .unwrap();
            tokio::time::timeout(wait, observed).await.unwrap().unwrap();
            let name = root.join("memo.lock");
            let collector =
                Flock::lock(File::open(&name).unwrap(), FlockArg::LockExclusiveNonblock).unwrap();
            let monitor = operation.cancellation();
            assert_eq!(monitor.cancel(), CancelDecision::Cancelled);
            release.send(()).unwrap();
            assert!(matches!(operation.wait().await, Outcome::Cancelled(_)));
            tokio::time::timeout(wait, monitor.settled()).await.unwrap();
            assert!(
                name.is_file(),
                "cancellation unlinked a lock held by another collector"
            );
            std::fs::remove_file(name).unwrap();
            drop(collector);
            std::fs::remove_dir(root).unwrap();
        }

        #[test]
        fn owner_loss_is_rejected_even_with_unchanged_identity_and_times() {
            let own = file::current_uid().unwrap();
            let meta = Metadata {
                identity: Identity {
                    device: 1,
                    inode: 2,
                },
                file_type: FileType::Regular,
                uid: own.wrapping_add(1),
                mode: 0o600,
                len: 8,
                links: 1,
                mtime: (0, 0),
                ctime: (0, 0),
            };
            assert_eq!(check_meta(meta).unwrap_err().kind, Kind::WrongOwner);
        }
    }
}
#[cfg(target_os = "linux")]
pub use linux::LockLease;
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub struct LockLease<'op> {
    context: &'op Context,
    lock_path: std::path::PathBuf,
    released: bool,
}
#[cfg(any(target_os = "windows", target_os = "macos"))]
impl<'op> LockLease<'op> {
    pub fn acquire(
        context: &'op Context,
        parent: &'op ParentDir<'op>,
        target: &Path,
        options: LockOptions,
    ) -> Result<Self> {
        use std::io::Write;
        context.ensure_live()?;
        crate::file::basename(target)?;
        let lock_name = format!("{}.lock", target.to_string_lossy());
        let lock_path = parent.path().join(lock_name);
        loop {
            context.ensure_live()?;
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock_path)
            {
                Ok(mut f) => {
                    let _ = write!(f, "{}", std::process::id());
                    return Ok(Self {
                        context,
                        lock_path,
                        released: false,
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if let Ok(meta) = std::fs::metadata(&lock_path)
                        && let Ok(modified) = meta.modified()
                        && modified.elapsed().unwrap_or_default() >= options.stale_after
                    {
                        let _ = std::fs::remove_file(&lock_path);
                        continue;
                    }
                    context.wait(options.retry)?;
                }
                Err(e) => return Err(crate::Error::from_io(e, crate::Stage::Lock)),
            }
        }
    }
    pub fn verify(&self, context: &Context) -> Result<()> {
        crate::file::check_context(self.context, context)?;
        if !self.lock_path.exists() {
            return Err(crate::Error::new(crate::Kind::LockLost, crate::Stage::Lock));
        }
        Ok(())
    }
    pub fn release(mut self) -> Result<()> {
        let _ = std::fs::remove_file(&self.lock_path);
        self.released = true;
        Ok(())
    }
}
#[cfg(any(target_os = "windows", target_os = "macos"))]
impl Drop for LockLease<'_> {
    fn drop(&mut self) {
        if !self.released {
            let _ = std::fs::remove_file(&self.lock_path);
        }
    }
}
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub struct LockLease<'op>(std::marker::PhantomData<&'op Context>);
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
impl<'op> LockLease<'op> {
    pub fn acquire(
        _: &'op Context,
        _: &'op ParentDir<'op>,
        _: &Path,
        _: LockOptions,
    ) -> Result<Self> {
        Err(crate::Error::new(
            crate::Kind::Unsupported,
            crate::Stage::Lock,
        ))
    }
    pub fn verify(&self, _: &Context) -> Result<()> {
        Err(crate::Error::new(
            crate::Kind::Unsupported,
            crate::Stage::Lock,
        ))
    }
    pub fn release(self) -> Result<()> {
        Err(crate::Error::new(
            crate::Kind::Unsupported,
            crate::Stage::Lock,
        ))
    }
}
