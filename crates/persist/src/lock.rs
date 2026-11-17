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
            file::check_context(parent.context, context)?;
            file::basename(target)?;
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
                        let setup: Result<(Flock<File>, Identity)> = (|| {
                            context.ensure_live()?;
                            let meta = file::descriptor_metadata(&file)?;
                            check_meta(meta)?;
                            context.ensure_live()?;
                            fchmod(&file, Mode::S_IRUSR | Mode::S_IWUSR)
                                .map_err(|e| os(e, Stage::Lock))?;
                            context.ensure_live()?;
                            let guard = Flock::lock(file, FlockArg::LockExclusiveNonblock)
                                .map_err(|(_, e)| os(e, Stage::Lock))?;
                            Ok((guard, meta.identity))
                        })();
                        let (guard, identity) = match setup {
                            Ok(value) => value,
                            Err(e) => {
                                context.cleanup_failed(e.os_code);
                                return Err(e);
                            }
                        };
                        let mut lease = Self {
                            context,
                            parent,
                            target: target.to_owned(),
                            name: name.clone(),
                            guard,
                            identity,
                            mark: mark.clone(),
                            released: false,
                        };
                        let mut remaining = lease.mark.as_slice();
                        while !remaining.is_empty() {
                            context.ensure_live()?;
                            match lease.guard.write(remaining) {
                                Ok(0) => {
                                    return Err(Error::from_io(
                                        std::io::ErrorKind::WriteZero.into(),
                                        Stage::Lock,
                                    ));
                                }
                                Ok(n) => remaining = &remaining[n..],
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
            file::check_context(self.context, context)?;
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
#[cfg(not(target_os = "linux"))]
pub struct LockLease<'op>(std::marker::PhantomData<&'op Context>);
#[cfg(not(target_os = "linux"))]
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
