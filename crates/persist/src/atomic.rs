//! Atomic replacement, without fsync durability. Cleanup never removes the target.
use crate::{Result, file::ParentDir, operation::Context};
use std::path::Path;

#[cfg(target_os = "linux")]
mod directory;
#[cfg(target_os = "linux")]
pub use directory::{PreparedDirectory, is_staging_directory, remove_empty_private_directory};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitMode {
    Replace,
    CreateOnly,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtomicReport {
    pub replaced: bool,
    pub cleanup_incomplete: bool,
}
#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::{
        Error, Kind, Stage, TargetEffect,
        file::{self, BoundedFile, Identity, Metadata, ReadPolicy},
    };
    use nix::{
        fcntl::{AtFlags, OFlag},
        sys::stat::{Mode, fchmod, mkdirat},
        unistd::{UnlinkatFlags, unlinkat},
    };
    use std::{fs::File, io::Write, path::PathBuf};
    const DATA: &str = "data";
    pub(super) const STAGING_PREFIX: &str = ".soda-tmp-";
    pub(crate) fn os(error: nix::errno::Errno, stage: Stage) -> Error {
        file::io(error.into(), stage)
    }
    #[allow(clippy::unnecessary_cast)] // Linux ABI dev_t/ino_t widths differ across targets.
    pub(crate) fn identity_at(parent: &File, name: &Path) -> Result<Identity> {
        let stat = nix::sys::stat::fstatat(parent, name, AtFlags::AT_SYMLINK_NOFOLLOW)
            .map_err(|e| os(e, Stage::Stat))?;
        Ok(Identity {
            device: stat.st_dev as u64,
            inode: stat.st_ino as u64,
        })
    }
    pub(crate) fn random_name(prefix: &str) -> Result<PathBuf> {
        use std::fmt::Write;
        let bytes = file::nonce()?;
        let mut text = String::with_capacity(prefix.len() + 32);
        text.push_str(prefix);
        for byte in bytes {
            write!(text, "{byte:02x}").expect("writing to String cannot fail");
        }
        Ok(text.into())
    }
    pub(super) fn create_private_staging(
        context: &Context,
        parent: &ParentDir<'_>,
    ) -> Result<(PathBuf, File, Identity)> {
        file::check_context(parent.context, context)?;
        parent.verify_current(context)?;
        let name = random_name(STAGING_PREFIX)?;
        context.ensure_live()?;
        mkdirat(&parent.file, &name, Mode::S_IRWXU).map_err(|e| os(e, Stage::Prepare))?;
        // If opening/stat of a just-created directory fails, ownership cannot
        // safely be established. Leave it and report incomplete cleanup.
        let setup = (|| {
            // Complete ownership after mkdir even if cancellation arrives
            // before the descriptor is opened. Drop can then clean our entry.
            let fd = nix::fcntl::openat(
                &parent.file,
                &name,
                OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
                Mode::empty(),
            )
            .map_err(|e| os(e, Stage::Prepare))?;
            let directory = File::from(fd);
            let meta = file::descriptor_metadata(&directory)?;
            if meta.uid != file::current_uid()? || meta.mode & 0o077 != 0 {
                return Err(Error::new(Kind::Permissions, Stage::Prepare));
            }
            Ok((directory, meta.identity))
        })();
        match setup {
            Ok((directory, identity)) => Ok((name, directory, identity)),
            Err(e) => {
                context.cleanup_failed(e.os_code);
                Err(e)
            }
        }
    }
    /// Holds a private directory and its exact entries until replacement or cleanup.
    struct Temporary<'op> {
        context: &'op Context,
        parent: &'op ParentDir<'op>,
        name: PathBuf,
        directory: File,
        identity: Identity,
        data: Option<File>,
        data_identity: Option<Identity>,
        data_moved: bool,
        cleaned: bool,
        report_drop_failure: bool,
    }
    impl<'op> Temporary<'op> {
        fn create(context: &'op Context, parent: &'op ParentDir<'op>) -> Result<Self> {
            let (name, directory, identity) = create_private_staging(context, parent)?;
            let mut temporary = Self {
                context,
                parent,
                name,
                directory,
                identity,
                data: None,
                data_identity: None,
                data_moved: false,
                cleaned: false,
                report_drop_failure: true,
            };
            context.ensure_live()?;
            let fd = nix::fcntl::openat(
                &temporary.directory,
                Path::new(DATA),
                OFlag::O_WRONLY
                    | OFlag::O_CREAT
                    | OFlag::O_EXCL
                    | OFlag::O_NOFOLLOW
                    | OFlag::O_CLOEXEC,
                Mode::S_IRUSR | Mode::S_IWUSR,
            )
            .map_err(|e| os(e, Stage::Prepare))?;
            temporary.data = Some(File::from(fd));
            temporary.data_identity = Some(
                file::descriptor_metadata(temporary.data.as_ref().expect("created data file"))?
                    .identity,
            );
            context.ensure_live()?;
            fchmod(
                temporary.data.as_ref().expect("created data file"),
                Mode::S_IRUSR | Mode::S_IWUSR,
            )
            .map_err(|e| os(e, Stage::Prepare))?;
            Ok(temporary)
        }
        fn verify(&self, context: &Context) -> Result<()> {
            file::check_context(self.context, context)?;
            self.parent.verify_current(context)?;
            context.ensure_live()?;
            if identity_at(&self.parent.file, &self.name)? != self.identity {
                return Err(Error::new(Kind::IdentityChanged, Stage::Commit));
            }
            context.ensure_live()?;
            if Some(identity_at(&self.directory, Path::new(DATA))?) != self.data_identity {
                return Err(Error::new(Kind::IdentityChanged, Stage::Commit));
            }
            Ok(())
        }
        fn rename(
            &mut self,
            context: &Context,
            destination: &ParentDir<'_>,
            target: &Path,
            mode: CommitMode,
            report_unsupported_create: bool,
        ) -> Result<()> {
            let previously_none = context.possible_replacement();
            let result = match mode {
                CommitMode::Replace => nix::fcntl::renameat(
                    &self.directory,
                    Path::new(DATA),
                    &destination.file,
                    target,
                ),
                CommitMode::CreateOnly => {
                    #[cfg(target_env = "gnu")]
                    {
                        nix::fcntl::renameat2(
                            &self.directory,
                            Path::new(DATA),
                            &destination.file,
                            target,
                            nix::fcntl::RenameFlags::RENAME_NOREPLACE,
                        )
                    }
                    #[cfg(not(target_env = "gnu"))]
                    {
                        Err(nix::errno::Errno::ENOSYS)
                    }
                }
            };
            match result {
                Ok(()) => {}
                Err(nix::errno::Errno::EEXIST) if mode == CommitMode::CreateOnly => {
                    context.no_replacement(previously_none);
                    return Err(Error::new(Kind::ConditionChanged, Stage::Commit));
                }
                Err(nix::errno::Errno::EXDEV) => {
                    context.no_replacement(previously_none);
                    return Err(Error::new(Kind::Unsupported, Stage::Commit));
                }
                Err(error) if report_unsupported_create && unsupported_noreplace(error) => {
                    context.no_replacement(previously_none);
                    return Err(Error::new(Kind::Unsupported, Stage::Commit));
                }
                Err(e) => return Err(os(e, Stage::Commit)),
            }
            self.data_moved = true;
            context.set_effect(TargetEffect::Replaced);
            Ok(())
        }

        fn cleanup(&mut self) -> Result<()> {
            if self.cleaned {
                return Ok(());
            }
            // Cancellation must not prevent cleanup of entries proven to be ours.
            // Do not follow a replaced directory name or remove unknown entries.
            if identity_at(&self.parent.file, &self.name)? != self.identity {
                return Err(Error::new(Kind::IdentityChanged, Stage::Cleanup));
            }
            if !self.data_moved {
                match identity_at(&self.directory, Path::new(DATA)) {
                    Ok(identity) if Some(identity) == self.data_identity => {
                        unlinkat(&self.directory, Path::new(DATA), UnlinkatFlags::NoRemoveDir)
                            .map_err(|e| os(e, Stage::Cleanup))?
                    }
                    Ok(_) => return Err(Error::new(Kind::IdentityChanged, Stage::Cleanup)),
                    Err(e) if e.os_code == Some(nix::libc::ENOENT) => {}
                    Err(e) => return Err(e),
                }
            }
            unlinkat(&self.parent.file, &self.name, UnlinkatFlags::RemoveDir)
                .map_err(|e| os(e, Stage::Cleanup))?;
            self.cleaned = true;
            Ok(())
        }
    }

    fn unsupported_noreplace(error: nix::errno::Errno) -> bool {
        use nix::errno::Errno;
        matches!(error, Errno::ENOSYS | Errno::EINVAL | Errno::EOPNOTSUPP)
    }

    /// Reclaim an unfinished write in an exclusively owned, private namespace.
    /// Only the generated directory and its exact private `data` file are eligible.
    pub fn reclaim_staging(
        context: &Context,
        parent: &ParentDir<'_>,
        name: &Path,
        data_limit: usize,
    ) -> Result<()> {
        file::check_context(parent.context, context)?;
        file::basename(name)?;
        let Some(nonce) = name
            .to_str()
            .and_then(|name| name.strip_prefix(STAGING_PREFIX))
        else {
            return Ok(());
        };
        if nonce.len() != 32
            || !nonce
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Ok(());
        }
        let uid = file::current_uid()?;
        let outer = parent.metadata(context)?;
        if outer.uid != uid || outer.mode & 0o077 != 0 {
            return Err(Error::new(Kind::Permissions, Stage::Cleanup));
        }
        let Ok(directory) = ParentDir::open_child(context, parent, name) else {
            return context.ensure_live();
        };
        let pinned = directory.metadata(context)?;
        if pinned.uid != uid
            || pinned.mode & 0o077 != 0
            || pinned.identity.device != outer.identity.device
        {
            return Ok(());
        }
        let Ok(entries) = directory.entry_names(context, 2) else {
            return context.ensure_live();
        };
        let data = Path::new(DATA);
        match entries.as_slice() {
            [] => {}
            [only] if only == data.as_os_str() => {
                let policy = ReadPolicy {
                    max_bytes: data_limit,
                    expected_uid: Some(uid),
                    forbidden_mode: 0o077,
                };
                let Ok(opened) = BoundedFile::open_at(context, &directory, data, policy) else {
                    return context.ensure_live();
                };
                let metadata = opened.metadata();
                if metadata.links != 1 || metadata.mode & 0o7000 != 0 {
                    return Ok(());
                }
                directory.remove_private_file(context, data, metadata)?;
            }
            _ => return Ok(()),
        }
        directory.verify_current(context)?;
        if identity_at(&parent.file, name)? != pinned.identity {
            return Err(Error::new(Kind::IdentityChanged, Stage::Cleanup));
        }
        context.ensure_live()?;
        unlinkat(&parent.file, name, UnlinkatFlags::RemoveDir)
            .map_err(|error| os(error, Stage::Cleanup))
    }
    impl Drop for Temporary<'_> {
        fn drop(&mut self) {
            if let Err(e) = self.cleanup()
                && self.report_drop_failure
            {
                self.context.cleanup_failed(e.os_code);
            }
        }
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum StreamPlacement {
        Placed { cleanup_incomplete: bool },
        Existing,
        Unsupported,
    }

    /// A privately written, synchronized file whose create-only placement
    /// is accepted by a caller's current authority.
    pub struct PreparedStream<'op> {
        temporary: Temporary<'op>,
        target: PathBuf,
        expected: Metadata,
    }

    impl<'op> PreparedStream<'op> {
        pub fn prepare(
            context: &'op Context,
            parent: &'op ParentDir<'op>,
            target: &Path,
            content: impl FnOnce(&mut File) -> Result<()>,
        ) -> Result<Self> {
            file::basename(target)?;
            let mut temporary = Temporary::create(context, parent)?;
            let data = temporary.data.as_mut().expect("private staged file");
            content(data)?;
            context.ensure_live()?;
            data.sync_all()
                .map_err(|error| file::io(error, Stage::Prepare))?;
            let expected = file::descriptor_metadata(data)?;
            if expected.links != 1
                || expected.uid != file::current_uid()?
                || expected.mode & 0o7777 != 0o600
            {
                return Err(Error::new(Kind::Permissions, Stage::Prepare));
            }
            Ok(Self {
                temporary,
                target: target.to_owned(),
                expected,
            })
        }

        pub fn publish(
            mut self,
            context: &Context,
            accept: impl FnOnce(&mut dyn FnMut() -> Result<()>) -> Result<()>,
            final_check: impl FnOnce() -> Result<()>,
        ) -> Result<StreamPlacement> {
            if !cfg!(target_env = "gnu") {
                return Err(Error::new(Kind::Unsupported, Stage::Commit));
            }
            self.verify(context)?;
            context.accept_commit(accept)?;
            final_check()?;
            self.verify(context)?;
            match self.temporary.rename(
                context,
                self.temporary.parent,
                &self.target,
                CommitMode::CreateOnly,
                true,
            ) {
                Ok(()) => {
                    self.temporary.report_drop_failure = false;
                    Ok(StreamPlacement::Placed {
                        cleanup_incomplete: self.temporary.cleanup().is_err(),
                    })
                }
                Err(error) if error.kind == Kind::ConditionChanged => Ok(StreamPlacement::Existing),
                Err(error) if error.kind == Kind::Unsupported => Ok(StreamPlacement::Unsupported),
                Err(error) => Err(error),
            }
        }

        fn verify(&self, context: &Context) -> Result<()> {
            self.temporary.verify(context)?;
            let file = self.temporary.data.as_ref().expect("private staged file");
            if file::descriptor_metadata(file)? != self.expected {
                return Err(Error::new(Kind::IdentityChanged, Stage::Commit));
            }
            Ok(())
        }
    }

    pub struct PreparedWrite<'op> {
        temporary: Temporary<'op>,
        destination: &'op ParentDir<'op>,
        target: PathBuf,
    }
    impl std::fmt::Debug for PreparedWrite<'_> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("PreparedWrite").finish_non_exhaustive()
        }
    }
    impl<'op> PreparedWrite<'op> {
        /// Identity of the data that this write will rename into place.
        pub fn staged_identity(&self) -> Result<Identity> {
            self.temporary
                .data_identity
                .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Stat))
        }
        pub fn prepare(
            context: &'op Context,
            parent: &'op ParentDir<'op>,
            target: &Path,
            bytes: &[u8],
        ) -> Result<Self> {
            Self::prepare_with_mode(context, parent, target, bytes, 0o600)
        }
        /// Prepare a replacement with explicitly chosen ordinary permission bits.
        /// Callers separately validate ownership, links and the current target.
        /// This changes only the private temporary data, never the parent.
        pub fn prepare_with_mode(
            context: &'op Context,
            parent: &'op ParentDir<'op>,
            target: &Path,
            bytes: &[u8],
            mode: u32,
        ) -> Result<Self> {
            Self::prepare_between(context, parent, parent, target, bytes, mode)
        }

        /// Prepare in an independently verified, private staging directory.
        /// A committed file is still published with one atomic rename.
        pub fn prepare_staged(
            context: &'op Context,
            destination: &'op ParentDir<'op>,
            staging: &'op ParentDir<'op>,
            target: &Path,
            bytes: &[u8],
        ) -> Result<Self> {
            Self::prepare_between(context, destination, staging, target, bytes, 0o600)
        }

        fn prepare_between(
            context: &'op Context,
            destination: &'op ParentDir<'op>,
            staging: &'op ParentDir<'op>,
            target: &Path,
            bytes: &[u8],
            mode: u32,
        ) -> Result<Self> {
            if mode & !0o777 != 0 {
                return Err(Error::new(Kind::Permissions, Stage::Prepare));
            }
            file::check_context(destination.context, context)?;
            file::basename(target)?;
            if !std::ptr::eq(destination, staging) {
                destination.verify_current(context)?;
                if destination.identity().device != staging.identity().device {
                    return Err(Error::new(Kind::Unsupported, Stage::Prepare));
                }
            }
            let mut temporary = Temporary::create(context, staging)?;
            let mut remaining = bytes;
            while !remaining.is_empty() {
                context.ensure_live()?;
                let chunk = remaining.len().min(65536);
                match temporary
                    .data
                    .as_mut()
                    .expect("created data file")
                    .write(&remaining[..chunk])
                {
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
            if mode != 0o600 {
                fchmod(
                    temporary.data.as_ref().expect("created data file"),
                    Mode::from_bits_truncate(mode),
                )
                .map_err(|e| os(e, Stage::Prepare))?;
            }
            context.ensure_live()?;
            Ok(Self {
                temporary,
                destination,
                target: target.to_owned(),
            })
        }
        /// A supplied lease must still own this exact parent/target.
        pub fn commit(
            self,
            context: &Context,
            lease: Option<&crate::lock::LockLease<'_>>,
        ) -> Result<AtomicReport> {
            self.commit_with_check(context, lease, CommitMode::Replace, || Ok(()))
        }
        /// Runs a trusted read-only predicate inside commit ownership, then
        /// verifies temporary/parent/lease identities immediately before publication.
        /// A blocked check remains an owned in-progress commit on cancellation.
        pub fn commit_with_check(
            self,
            context: &Context,
            lease: Option<&crate::lock::LockLease<'_>>,
            mode: CommitMode,
            check: impl FnOnce() -> Result<()>,
        ) -> Result<AtomicReport> {
            self.commit_with_final_check(context, lease, mode, check, || Ok(()))
        }

        /// Separates the early authorization from a final target predicate.
        /// The final predicate runs after the staging, directory and lease
        /// checks. The rename itself never follows the destination name.
        pub fn commit_with_final_check(
            self,
            context: &Context,
            lease: Option<&crate::lock::LockLease<'_>>,
            mode: CommitMode,
            check: impl FnOnce() -> Result<()>,
            final_check: impl FnOnce() -> Result<()>,
        ) -> Result<AtomicReport> {
            self.commit_with_publication(context, lease, mode, check, |rename| {
                final_check()?;
                rename()
            })
        }

        /// Runs the actual rename inside the caller's final publication guard.
        /// The one-shot closure must be called to publish; acquire the guard
        /// only after all namespace checks and release it before cleanup.
        pub fn commit_with_publication(
            mut self,
            context: &Context,
            lease: Option<&crate::lock::LockLease<'_>>,
            mode: CommitMode,
            check: impl FnOnce() -> Result<()>,
            publish: impl FnOnce(Box<dyn FnOnce() -> Result<()> + '_>) -> Result<()>,
        ) -> Result<AtomicReport> {
            file::check_context(self.temporary.context, context)?;
            #[cfg(not(target_env = "gnu"))]
            if mode == CommitMode::CreateOnly {
                return Err(Error::new(Kind::Unsupported, Stage::Commit));
            }
            context.commit(|| {
                if let Some(lease) = lease {
                    lease.verify_for(context, self.destination, &self.target)?;
                }
                check()?;
                self.temporary.verify(context)?;
                if !std::ptr::eq(self.destination, self.temporary.parent) {
                    self.destination.verify_current(context)?;
                }
                if let Some(lease) = lease {
                    lease.verify_for(context, self.destination, &self.target)?;
                }
                let mut replaced = false;
                publish(Box::new(|| {
                    self.temporary
                        .rename(context, self.destination, &self.target, mode, false)?;
                    replaced = true;
                    Ok(())
                }))?;
                if !replaced {
                    return Err(Error::new(Kind::ConditionChanged, Stage::Commit));
                }
                if let Err(error) = self.temporary.cleanup() {
                    context.cleanup_failed(error.os_code);
                    return Err(error);
                }
                Ok(AtomicReport {
                    replaced: true,
                    cleanup_incomplete: false,
                })
            })
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::operation::{CancelDecision, OperationPool, Outcome};
        use std::os::unix::fs::DirBuilderExt;
        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        #[tokio::test(start_paused = true)]
        async fn real_rename_started_commit_survives_deadline() {
            let root = std::env::temp_dir().join(random_name("soda-atomic-test-").unwrap());
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&root)
                .unwrap();
            let fixture = Fixture(root.clone());
            std::fs::write(root.join("state"), b"before").unwrap();
            let (entered, ready) = tokio::sync::oneshot::channel();
            let (resume, gate) = std::sync::mpsc::channel();
            let long = std::time::Duration::from_secs(3600);
            let op = OperationPool::new()
                .start(long, move |ctx| {
                    let parent = ParentDir::open(ctx, &root)?;
                    PreparedWrite::prepare(ctx, &parent, Path::new("state"), b"after")?
                        .commit_with_check(ctx, None, CommitMode::Replace, || {
                            entered.send(()).unwrap();
                            let _ = gate.recv();
                            Ok(())
                        })
                })
                .unwrap();
            ready.await.unwrap();
            let cancel = op.cancellation();
            assert_eq!(cancel.cancel(), CancelDecision::CommitInProgress);
            let waiting = tokio::spawn(op.wait());
            tokio::task::yield_now().await;
            tokio::time::advance(long).await;
            let Outcome::CommitInProgress(pending) = waiting.await.unwrap() else {
                panic!("expected commit pending")
            };
            assert_eq!(std::fs::read(fixture.0.join("state")).unwrap(), b"before");
            resume.send(()).unwrap();
            assert!(pending.wait().await.unwrap().replaced);
            assert_eq!(std::fs::read(fixture.0.join("state")).unwrap(), b"after");
            assert_eq!(cancel.settled().await.effect, TargetEffect::Replaced);
        }
    }
}
#[cfg(target_os = "linux")]
pub use linux::{PreparedStream, PreparedWrite, StreamPlacement, reclaim_staging};
#[cfg(target_os = "linux")]
pub(crate) use linux::{identity_at, os, random_name};
#[cfg(any(target_os = "windows", target_os = "macos"))]
mod windows {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;
    pub struct PreparedWrite<'op> {
        context: &'op Context,
        parent: &'op ParentDir<'op>,
        target_name: PathBuf,
        temp_path: PathBuf,
        committed: bool,
    }
    impl<'op> PreparedWrite<'op> {
        pub fn staged_identity(&self) -> Result<crate::file::Identity> {
            Ok(crate::file::Identity {
                device: 0,
                inode: 0,
            })
        }
        pub fn prepare(
            context: &'op Context,
            parent: &'op ParentDir<'op>,
            name: &Path,
            bytes: &[u8],
        ) -> Result<Self> {
            Self::prepare_with_mode(context, parent, name, bytes, 0o600)
        }
        pub fn prepare_staged(
            context: &'op Context,
            destination: &'op ParentDir<'op>,
            _staging: &'op ParentDir<'op>,
            name: &Path,
            bytes: &[u8],
        ) -> Result<Self> {
            Self::prepare_with_mode(context, destination, name, bytes, 0o600)
        }
        pub fn prepare_with_mode(
            context: &'op Context,
            parent: &'op ParentDir<'op>,
            name: &Path,
            bytes: &[u8],
            _mode: u32,
        ) -> Result<Self> {
            context.ensure_live()?;
            crate::file::basename(name)?;
            let hex = {
                use std::collections::hash_map::RandomState;
                use std::hash::{BuildHasher, Hasher};
                let mut h = RandomState::new().build_hasher();
                h.write_u32(std::process::id());
                format!("{:016x}", h.finish())
            };
            let temp_name = format!(".{}.{}.tmp", name.to_string_lossy(), hex);
            let temp_path = parent.path().join(temp_name);
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_path)
                .map_err(|e| crate::Error::from_io(e, crate::Stage::Prepare))?;
            file.write_all(bytes)
                .map_err(|e| crate::Error::from_io(e, crate::Stage::Prepare))?;
            let _ = file.sync_all();
            drop(file);
            Ok(Self {
                context,
                parent,
                target_name: name.to_path_buf(),
                temp_path,
                committed: false,
            })
        }
        pub fn commit_with_check(
            self,
            context: &Context,
            lease: Option<&crate::lock::LockLease<'_>>,
            mode: CommitMode,
            check: impl FnOnce() -> Result<()>,
        ) -> Result<AtomicReport> {
            self.commit_with_publication(context, lease, mode, check, |rename| rename())
        }
        pub fn commit_with_final_check(
            self,
            context: &Context,
            lease: Option<&crate::lock::LockLease<'_>>,
            mode: CommitMode,
            check: impl FnOnce() -> Result<()>,
            final_check: impl FnOnce() -> Result<()>,
        ) -> Result<AtomicReport> {
            self.commit_with_check(context, lease, mode, || {
                check()?;
                final_check()
            })
        }
        pub fn commit_with_publication(
            mut self,
            context: &Context,
            lease: Option<&crate::lock::LockLease<'_>>,
            mode: CommitMode,
            check: impl FnOnce() -> Result<()>,
            publish: impl FnOnce(Box<dyn FnOnce() -> Result<()> + '_>) -> Result<()>,
        ) -> Result<AtomicReport> {
            crate::file::check_context(self.context, context)?;
            context.commit(|| {
                if let Some(l) = lease {
                    l.verify(context)?;
                }
                check()?;
                let dest = self.parent.path().join(&self.target_name);
                let existed = dest.exists();
                if existed && matches!(mode, CommitMode::CreateOnly) {
                    return Err(crate::Error::from_io(
                        std::io::ErrorKind::AlreadyExists.into(),
                        crate::Stage::Commit,
                    ));
                }
                let temp = self.temp_path.clone();
                let committed_flag = &mut self.committed;
                publish(Box::new(move || {
                    if let Err(first_err) = std::fs::rename(&temp, &dest) {
                        if existed {
                            let _ = std::fs::remove_file(&dest);
                            std::fs::rename(&temp, &dest)
                                .map_err(|e| crate::Error::from_io(e, crate::Stage::Commit))?;
                        } else {
                            return Err(crate::Error::from_io(first_err, crate::Stage::Commit));
                        }
                    }
                    context.set_effect(crate::TargetEffect::Replaced);
                    *committed_flag = true;
                    Ok(())
                }))?;
                Ok(AtomicReport {
                    replaced: self.committed,
                    cleanup_incomplete: false,
                })
            })
        }
        pub fn commit(
            self,
            context: &Context,
            lease: Option<&crate::lock::LockLease<'_>>,
        ) -> Result<AtomicReport> {
            self.commit_with_check(context, lease, CommitMode::Replace, || Ok(()))
        }
    }
    impl Drop for PreparedWrite<'_> {
        fn drop(&mut self) {
            if !self.committed {
                let _ = std::fs::remove_file(&self.temp_path);
            }
            let _ = self.context;
        }
    }

    pub const STAGING_PREFIX: &str = ".soda-tmp-";

    pub fn is_staging_directory(name: &Path) -> bool {
        name.to_str()
            .and_then(|name| name.strip_prefix(STAGING_PREFIX))
            .is_some_and(|nonce| {
                nonce.len() == 32
                    && nonce
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            })
    }

    fn random_staging_name() -> Result<PathBuf> {
        use std::fmt::Write as _;
        let bytes = crate::file::nonce()?;
        let mut text = String::with_capacity(STAGING_PREFIX.len() + 32);
        text.push_str(STAGING_PREFIX);
        for byte in bytes {
            write!(text, "{byte:02x}").expect("writing to String cannot fail");
        }
        Ok(text.into())
    }

    pub fn reclaim_staging(
        context: &Context,
        parent: &ParentDir<'_>,
        name: &Path,
        _data_limit: usize,
    ) -> Result<()> {
        crate::file::check_context(parent.context, context)?;
        crate::file::basename(name)?;
        if !is_staging_directory(name) {
            return Ok(());
        }
        context.ensure_live()?;
        let target = parent.path().join(name);
        if target.is_dir() {
            let _ = std::fs::remove_dir_all(&target);
        }
        Ok(())
    }

    pub fn remove_empty_private_directory(
        context: &Context,
        parent: &ParentDir<'_>,
        name: &Path,
        child: &ParentDir<'_>,
    ) -> Result<()> {
        crate::file::check_context(parent.context, context)?;
        crate::file::basename(name)?;
        if child.path().parent() != Some(parent.path())
            || child.path().file_name() != name.file_name()
        {
            return Err(crate::Error::new(
                crate::Kind::InvalidPath,
                crate::Stage::Cleanup,
            ));
        }
        context.ensure_live()?;
        std::fs::remove_dir(parent.path().join(name))
            .map_err(|e| crate::Error::from_io(e, crate::Stage::Cleanup))
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum StreamPlacement {
        Placed { cleanup_incomplete: bool },
        Existing,
        Unsupported,
    }

    pub struct PreparedStream<'op> {
        context: &'op Context,
        parent: &'op ParentDir<'op>,
        target: PathBuf,
        temp_path: PathBuf,
        moved: bool,
    }

    impl<'op> PreparedStream<'op> {
        pub fn prepare(
            context: &'op Context,
            parent: &'op ParentDir<'op>,
            target: &Path,
            content: impl FnOnce(&mut std::fs::File) -> Result<()>,
        ) -> Result<Self> {
            crate::file::check_context(parent.context, context)?;
            crate::file::basename(target)?;
            context.ensure_live()?;
            let temp_name = random_staging_name()?;
            let temp_path = parent.path().join(&temp_name);
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_path)
                .map_err(|e| crate::Error::from_io(e, crate::Stage::Prepare))?;
            if let Err(err) = content(&mut file) {
                drop(file);
                let _ = std::fs::remove_file(&temp_path);
                return Err(err);
            }
            let _ = file.sync_all();
            drop(file);
            Ok(Self {
                context,
                parent,
                target: target.to_owned(),
                temp_path,
                moved: false,
            })
        }

        pub fn publish(
            mut self,
            context: &Context,
            accept: impl FnOnce(&mut dyn FnMut() -> Result<()>) -> Result<()>,
            final_check: impl FnOnce() -> Result<()>,
        ) -> Result<StreamPlacement> {
            crate::file::check_context(self.context, context)?;
            context.accept_commit(accept)?;
            final_check()?;
            let dest = self.parent.path().join(&self.target);
            if dest.exists() {
                return Ok(StreamPlacement::Existing);
            }
            match std::fs::rename(&self.temp_path, &dest) {
                Ok(()) => {
                    self.moved = true;
                    context.set_effect(crate::TargetEffect::Replaced);
                    Ok(StreamPlacement::Placed {
                        cleanup_incomplete: false,
                    })
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    Ok(StreamPlacement::Existing)
                }
                Err(e) => Err(crate::Error::from_io(e, crate::Stage::Commit)),
            }
        }
    }

    impl Drop for PreparedStream<'_> {
        fn drop(&mut self) {
            if !self.moved {
                let _ = std::fs::remove_file(&self.temp_path);
            }
        }
    }

    pub struct PreparedDirectory<'parent, 'op> {
        context: &'op Context,
        parent: &'parent ParentDir<'op>,
        temp_path: PathBuf,
        moved: bool,
    }

    impl<'parent, 'op> PreparedDirectory<'parent, 'op> {
        pub fn prepare(context: &'op Context, parent: &'parent ParentDir<'op>) -> Result<Self> {
            crate::file::check_context(parent.context, context)?;
            context.ensure_live()?;
            let name = random_staging_name()?;
            let temp_path = parent.path().join(name);
            std::fs::create_dir(&temp_path)
                .map_err(|e| crate::Error::from_io(e, crate::Stage::Prepare))?;
            Ok(Self {
                context,
                parent,
                temp_path,
                moved: false,
            })
        }

        pub fn write(
            &mut self,
            name: &Path,
            content: impl FnOnce(&mut std::fs::File) -> Result<()>,
        ) -> Result<()> {
            crate::file::basename(name)?;
            self.context.ensure_live()?;
            let path = self.temp_path.join(name);
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| crate::Error::from_io(e, crate::Stage::Prepare))?;
            content(&mut file)?;
            self.context.ensure_live()?;
            let _ = file.sync_all();
            Ok(())
        }

        pub fn publish(
            self,
            target: &Path,
            accept: impl FnOnce(&mut dyn FnMut() -> Result<()>) -> Result<()>,
            verify_scope: impl FnOnce() -> Result<()>,
        ) -> Result<()> {
            self.publish_guarded(target, accept, verify_scope, |rename| rename())
        }

        pub fn publish_guarded(
            mut self,
            target: &Path,
            accept: impl FnOnce(&mut dyn FnMut() -> Result<()>) -> Result<()>,
            verify_scope: impl FnOnce() -> Result<()>,
            publish: impl FnOnce(&mut dyn FnMut() -> Result<()>) -> Result<()>,
        ) -> Result<()> {
            crate::file::basename(target)?;
            self.context.ensure_live()?;
            self.context.accept_commit(accept)?;
            verify_scope()?;
            let dest = self.parent.path().join(target);
            let mut invoked = false;
            publish(&mut || {
                if std::mem::replace(&mut invoked, true) {
                    return Err(crate::Error::new(
                        crate::Kind::ConditionChanged,
                        crate::Stage::Commit,
                    ));
                }
                if dest.exists() {
                    return Err(crate::Error::new(
                        crate::Kind::ConditionChanged,
                        crate::Stage::Commit,
                    ));
                }
                std::fs::rename(&self.temp_path, &dest)
                    .map_err(|e| crate::Error::from_io(e, crate::Stage::Commit))?;
                self.moved = true;
                self.context.set_effect(crate::TargetEffect::Replaced);
                Ok(())
            })?;
            if !self.moved {
                return Err(crate::Error::new(
                    crate::Kind::ConditionChanged,
                    crate::Stage::Commit,
                ));
            }
            Ok(())
        }
    }

    impl Drop for PreparedDirectory<'_, '_> {
        fn drop(&mut self) {
            if !self.moved {
                let _ = std::fs::remove_dir_all(&self.temp_path);
            }
        }
    }
}
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub use windows::{
    PreparedDirectory, PreparedStream, PreparedWrite, StreamPlacement, is_staging_directory,
    reclaim_staging, remove_empty_private_directory,
};
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
mod unsupported {
    use super::*;
    pub struct PreparedWrite<'op>(std::marker::PhantomData<&'op Context>);
    impl<'op> PreparedWrite<'op> {
        pub fn staged_identity(&self) -> Result<crate::file::Identity> {
            Err(crate::Error::new(
                crate::Kind::Unsupported,
                crate::Stage::Stat,
            ))
        }
        pub fn prepare(
            _: &'op Context,
            _: &'op ParentDir<'op>,
            _: &Path,
            _: &[u8],
        ) -> Result<Self> {
            Err(crate::Error::new(
                crate::Kind::Unsupported,
                crate::Stage::Prepare,
            ))
        }
        pub fn prepare_with_mode(
            _: &'op Context,
            _: &'op ParentDir<'op>,
            _: &Path,
            _: &[u8],
            _: u32,
        ) -> Result<Self> {
            Err(crate::Error::new(
                crate::Kind::Unsupported,
                crate::Stage::Prepare,
            ))
        }
        pub fn commit_with_check(
            self,
            _: &Context,
            _: Option<&crate::lock::LockLease<'_>>,
            _: CommitMode,
            _: impl FnOnce() -> Result<()>,
        ) -> Result<AtomicReport> {
            Err(crate::Error::new(
                crate::Kind::Unsupported,
                crate::Stage::Commit,
            ))
        }
        pub fn commit_with_final_check(
            self,
            context: &Context,
            lease: Option<&crate::lock::LockLease<'_>>,
            mode: CommitMode,
            check: impl FnOnce() -> Result<()>,
            _final_check: impl FnOnce() -> Result<()>,
        ) -> Result<AtomicReport> {
            self.commit_with_check(context, lease, mode, check)
        }
        pub fn commit_with_publication(
            self,
            context: &Context,
            lease: Option<&crate::lock::LockLease<'_>>,
            mode: CommitMode,
            check: impl FnOnce() -> Result<()>,
            _publish: impl FnOnce(Box<dyn FnOnce() -> Result<()> + '_>) -> Result<()>,
        ) -> Result<AtomicReport> {
            self.commit_with_check(context, lease, mode, check)
        }
        pub fn commit(
            self,
            _: &Context,
            _: Option<&crate::lock::LockLease<'_>>,
        ) -> Result<AtomicReport> {
            Err(crate::Error::new(
                crate::Kind::Unsupported,
                crate::Stage::Commit,
            ))
        }
    }
}
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub use unsupported::PreparedWrite;
