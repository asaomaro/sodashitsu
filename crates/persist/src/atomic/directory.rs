//! Publish a group of private files through a single create-only rename.
use super::linux::{create_private_staging, identity_at, os};
use crate::{
    Error, Kind, Result, Stage, TargetEffect,
    file::{self, FileType, Identity, Metadata, ParentDir},
    operation::Context,
};
use nix::{
    dir::Dir,
    errno::Errno,
    fcntl::{OFlag, openat},
    sys::stat::{Mode, fchmod},
    unistd::{UnlinkatFlags, unlinkat},
};
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    fs::File,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

struct Entry {
    name: PathBuf,
    file: File,
    identity: Identity,
    complete: Option<Metadata>,
}

pub struct PreparedDirectory<'parent, 'op> {
    context: &'op Context,
    parent: &'parent ParentDir<'op>,
    temporary: PathBuf,
    directory: File,
    identity: Identity,
    entries: Vec<Entry>,
    moved: bool,
}

impl<'parent, 'op> PreparedDirectory<'parent, 'op> {
    pub fn prepare(context: &'op Context, parent: &'parent ParentDir<'op>) -> Result<Self> {
        let (temporary, directory, identity) = create_private_staging(context, parent)?;
        Ok(Self {
            context,
            parent,
            temporary,
            directory,
            identity,
            entries: Vec::new(),
            moved: false,
        })
    }

    pub fn write(
        &mut self,
        name: &Path,
        content: impl FnOnce(&mut File) -> Result<()>,
    ) -> Result<()> {
        file::basename(name)?;
        self.context.ensure_live()?;
        let fd = openat(
            &self.directory,
            name,
            OFlag::O_WRONLY | OFlag::O_CREAT | OFlag::O_EXCL | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
            Mode::S_IRUSR | Mode::S_IWUSR,
        )
        .map_err(|error| os(error, Stage::Prepare))?;
        let file = File::from(fd);
        let identity = file::descriptor_metadata(&file)?.identity;
        self.entries.push(Entry {
            name: name.to_owned(),
            file,
            identity,
            complete: None,
        });
        let entry = self.entries.last_mut().expect("created entry");
        fchmod(&entry.file, Mode::S_IRUSR | Mode::S_IWUSR)
            .map_err(|error| os(error, Stage::Prepare))?;
        self.context.ensure_live()?;
        content(&mut entry.file)?;
        self.context.ensure_live()?;
        entry
            .file
            .sync_all()
            .map_err(|e| file::io(e, Stage::Prepare))?;
        let meta = file::descriptor_metadata(&entry.file)?;
        if meta.file_type != FileType::Regular
            || meta.uid != file::current_uid()?
            || meta.mode & 0o7777 != 0o600
            || meta.links != 1
        {
            return Err(Error::new(Kind::Permissions, Stage::Prepare));
        }
        entry.complete = Some(meta);
        Ok(())
    }

    /// The acceptance callback invokes the claim while holding the caller's
    /// current authority. It releases those guards before names and effects
    /// are inspected. A claimed operation remains tracked through completion.
    #[cfg(target_env = "gnu")]
    pub fn publish(
        mut self,
        target: &Path,
        accept: impl FnOnce(&mut dyn FnMut() -> Result<()>) -> Result<()>,
        verify_scope: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        use nix::fcntl::{RenameFlags, renameat2};
        file::basename(target)?;
        self.context.ensure_live()?;
        self.directory
            .sync_all()
            .map_err(|e| file::io(e, Stage::Prepare))?;
        self.verify()?;
        let mut accepted = false;
        accept(&mut || {
            self.context.claim_commit()?;
            accepted = true;
            Ok(())
        })?;
        if !accepted {
            return Err(Error::new(Kind::ConditionChanged, Stage::Commit));
        }
        verify_scope()?;
        self.verify()?;

        let previously_none = self.context.possible_replacement();
        match renameat2(
            &self.parent.file,
            &self.temporary,
            &self.parent.file,
            target,
            RenameFlags::RENAME_NOREPLACE,
        ) {
            Ok(()) => {
                self.moved = true;
                self.context.set_effect(TargetEffect::Replaced);
                Ok(())
            }
            Err(Errno::EEXIST) => {
                self.context.no_replacement(previously_none);
                Err(Error::new(Kind::ConditionChanged, Stage::Commit))
            }
            Err(Errno::EXDEV | Errno::ENOSYS | Errno::EOPNOTSUPP) => {
                self.context.no_replacement(previously_none);
                Err(Error::new(Kind::Unsupported, Stage::Commit))
            }
            Err(error) => Err(os(error, Stage::Commit)),
        }
    }

    #[cfg(not(target_env = "gnu"))]
    pub fn publish(
        self,
        _: &Path,
        _: impl FnOnce(&mut dyn FnMut() -> Result<()>) -> Result<()>,
        _: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        Err(Error::new(Kind::Unsupported, Stage::Commit))
    }

    #[cfg(target_env = "gnu")]
    fn verify(&self) -> Result<()> {
        let changed = || Error::new(Kind::IdentityChanged, Stage::Commit);
        let before = file::descriptor_metadata(&self.directory)?;
        if before.mode & 0o7777 != 0o700 || before.uid != file::current_uid()? {
            return Err(Error::new(Kind::Permissions, Stage::Commit));
        }
        let mut stream = Dir::openat(
            &self.directory,
            ".",
            OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
            Mode::empty(),
        )
        .map_err(|e| os(e, Stage::Read))?;
        let mut seen = BTreeSet::new();
        for entry in stream.iter() {
            self.context.ensure_live()?;
            let entry = entry.map_err(|e| os(e, Stage::Read))?;
            let name = entry.file_name().to_bytes();
            if name == b"." || name == b".." {
                continue;
            }
            let name = Path::new(OsStr::from_bytes(name));
            if !seen.insert(name.to_owned()) || seen.len() > self.entries.len() {
                return Err(changed());
            }
            let entry = self
                .entries
                .iter()
                .find(|entry| entry.name == name)
                .ok_or_else(changed)?;
            let current = file::open_relative(
                self.context,
                &self.directory,
                name,
                (OFlag::O_PATH | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC).bits(),
            )?;
            if Some(file::descriptor_metadata(&current)?) != entry.complete {
                return Err(changed());
            }
        }
        if seen.len() != self.entries.len() || file::descriptor_metadata(&self.directory)? != before
        {
            return Err(changed());
        }
        self.parent.verify_current(self.context)?;
        if identity_at(&self.parent.file, &self.temporary)? != self.identity {
            return Err(changed());
        }
        Ok(())
    }

    fn cleanup(&self) -> Result<()> {
        if self.moved {
            return Ok(());
        }
        if identity_at(&self.parent.file, &self.temporary)? != self.identity {
            return Err(Error::new(Kind::IdentityChanged, Stage::Cleanup));
        }
        for entry in &self.entries {
            match identity_at(&self.directory, &entry.name) {
                Ok(identity) if identity == entry.identity => {
                    unlinkat(&self.directory, &entry.name, UnlinkatFlags::NoRemoveDir)
                        .map_err(|e| os(e, Stage::Cleanup))?;
                }
                Err(error) if error.os_code == Some(Errno::ENOENT as i32) => {}
                Err(error) => return Err(error),
                Ok(_) => return Err(Error::new(Kind::IdentityChanged, Stage::Cleanup)),
            }
        }
        if identity_at(&self.parent.file, &self.temporary)? != self.identity {
            return Err(Error::new(Kind::IdentityChanged, Stage::Cleanup));
        }
        unlinkat(&self.parent.file, &self.temporary, UnlinkatFlags::RemoveDir)
            .map_err(|e| os(e, Stage::Cleanup))
    }
}

impl Drop for PreparedDirectory<'_, '_> {
    fn drop(&mut self) {
        if let Err(error) = self.cleanup() {
            self.context.cleanup_failed(error.os_code);
        }
    }
}
