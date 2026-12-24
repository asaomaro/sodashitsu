use super::{Error, Result, io_error};
use sodashitsu_persist::{
    Kind,
    file::{self, FileType, Identity, Metadata, ParentDir},
    operation::Context,
};
use sodashitsu_protocol::{
    agent_transfer::archive_name,
    pane_invocation::parse_id,
    work_memory::{FILE_COUNT, NAME_BYTES, Name, TEXT_BYTES},
};
#[cfg(unix)]
use std::os::fd::{AsFd, OwnedFd};
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Instant,
};
use uuid::Uuid;

const DEPTH: usize = 3;
const STAGING: &str = ".pending";

pub(in crate::runtime) struct Area<'op> {
    chain: Vec<ParentDir<'op>>,
    names: [PathBuf; DEPTH],
    uid: u32,
}

pub(in crate::runtime) struct AreaWitness {
    names: [PathBuf; DEPTH],
    #[cfg(unix)]
    parents: Vec<(Identity, OwnedFd)>,
    #[cfg(not(unix))]
    parents: Vec<(Identity, ())>,
}

impl AreaWitness {
    /// Recheck literal names against already held directories. Each component
    /// costs one no-follow stat; the publication guard bounds the wait.
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn verify_names(
        &self,
        context: &Context,
        project: &ParentDir<'_>,
    ) -> Result<()> {
        use rustix::{
            fs::{AtFlags, FileType as StatType, statat},
            io::Errno,
        };
        let uid = file::current_uid().map_err(io_error)?;
        for (index, name) in self.names.iter().take(self.parents.len() + 1).enumerate() {
            context.ensure_live().map_err(io_error)?;
            let parent = index
                .checked_sub(1)
                .map_or_else(|| project.as_fd(), |parent| self.parents[parent].1.as_fd());
            match (
                self.parents.get(index),
                statat(parent, name, AtFlags::SYMLINK_NOFOLLOW),
            ) {
                (Some((expected, _)), Ok(stat))
                    if stat.st_dev == expected.device && stat.st_ino == expected.inode =>
                {
                    let mode = stat.st_mode;
                    let is_directory = StatType::from_raw_mode(mode) == StatType::Directory;
                    validate_dir_parts(is_directory, stat.st_uid, mode, uid, index)?;
                }
                (None, Err(Errno::NOENT)) => return Ok(()),
                (_, Ok(_) | Err(Errno::NOENT | Errno::NOTDIR)) => return Err(Error::Conflict),
                (_, Err(_)) => return Err(Error::Unavailable),
            }
        }
        Ok(())
    }

    #[cfg(not(target_os = "linux"))]
    pub(in crate::runtime) fn verify_names(
        &self,
        context: &Context,
        project: &ParentDir<'_>,
    ) -> Result<()> {
        self.verify(context, project)
    }

    pub(in crate::runtime) fn verify(
        &self,
        context: &Context,
        project: &ParentDir<'_>,
    ) -> Result<()> {
        let uid = file::current_uid().map_err(io_error)?;
        let mut reopened = Vec::with_capacity(self.parents.len());
        for (index, ((expected, _), name)) in self.parents.iter().zip(self.names.iter()).enumerate()
        {
            let parent = reopened.last().unwrap_or(project);
            let info = metadata(context, parent, name)?.ok_or(Error::Conflict)?;
            if info.identity != *expected {
                return Err(Error::Conflict);
            }
            validate_dir(info, uid, index)?;
            let child = ParentDir::open_child(context, parent, name).map_err(io_error)?;
            if child.identity() != *expected {
                return Err(Error::Conflict);
            }
            reopened.push(child);
        }
        for child in &reopened {
            child.verify_current(context).map_err(io_error)?;
        }
        if let Some(name) = self.names.get(reopened.len())
            && metadata(context, reopened.last().unwrap_or(project), name)?.is_some()
        {
            return Err(Error::Conflict);
        }
        Ok(())
    }
}

fn metadata(context: &Context, parent: &ParentDir<'_>, name: &Path) -> Result<Option<Metadata>> {
    match parent.entry_metadata(context, name) {
        Ok(info) => Ok(Some(info)),
        Err(error) if error.kind == Kind::Io(ErrorKind::NotFound) => Ok(None),
        Err(error) => Err(io_error(error)),
    }
}

fn validate_dir(info: Metadata, uid: u32, index: usize) -> Result<()> {
    validate_dir_parts(
        info.file_type == FileType::Directory,
        info.uid,
        info.mode,
        uid,
        index,
    )
}

fn validate_dir_parts(
    is_directory: bool,
    owner: u32,
    mode: u32,
    uid: u32,
    index: usize,
) -> Result<()> {
    let forbidden = if index == 0 { 0o022 } else { 0o077 };
    if !is_directory || owner != uid || mode & forbidden != 0 || mode & 0o500 != 0o500 {
        return Err(Error::Unsupported);
    }
    Ok(())
}

pub(super) fn validate_file(info: Metadata, uid: u32) -> Result<()> {
    if info.file_type != FileType::Regular
        || info.uid != uid
        || info.links != 1
        || info.mode & 0o177 != 0
        || info.mode & 0o400 == 0
    {
        return Err(Error::Unsupported);
    }
    if info.len > TEXT_BYTES as u64 {
        return Err(Error::ResourceLimit);
    }
    Ok(())
}

impl<'op> Area<'op> {
    pub(in crate::runtime) fn open(
        context: &'op Context,
        project: ParentDir<'op>,
        pane: Uuid,
        create: bool,
    ) -> Result<Self> {
        let uid = file::current_uid().map_err(io_error)?;
        let names = [
            PathBuf::from(".soda"),
            PathBuf::from("agent-memory"),
            pane.to_string().into(),
        ];
        let mut chain = vec![project];
        for (index, name) in names.iter().enumerate() {
            let parent = chain.last().expect("pinned project");
            let child = match metadata(context, parent, name)? {
                Some(expected) => {
                    validate_dir(expected, uid, index)?;
                    let child = ParentDir::open_child(context, parent, name).map_err(io_error)?;
                    if child.identity() != expected.identity {
                        return Err(Error::Conflict);
                    }
                    child
                }
                None if create => {
                    ParentDir::create_child_private(context, parent, name)
                        .map_err(io_error)?
                        .0
                }
                None => break,
            };
            validate_dir(child.metadata(context).map_err(io_error)?, uid, index)?;
            chain.push(child);
        }
        let area = Self { chain, names, uid };
        area.verify(context)?;
        Ok(area)
    }

    pub(super) fn witness(&self) -> Result<AreaWitness> {
        let parents = self
            .chain
            .iter()
            .skip(1)
            .map(|directory| {
                #[cfg(unix)]
                {
                    // Retain the inode until publication so a replacement cannot reuse its identity.
                    let descriptor = directory
                        .as_fd()
                        .try_clone_to_owned()
                        .map_err(|_| Error::Persistence)?;
                    Ok((directory.identity(), descriptor))
                }
                #[cfg(not(unix))]
                {
                    Ok((directory.identity(), ()))
                }
            })
            .collect::<Result<_>>()?;
        Ok(AreaWitness {
            names: self.names.clone(),
            parents,
        })
    }

    pub(in crate::runtime) fn leaf(&self) -> Option<&ParentDir<'op>> {
        self.chain.get(DEPTH)
    }

    pub(in crate::runtime) fn uid(&self) -> u32 {
        self.uid
    }

    pub(in crate::runtime) fn verify(&self, context: &Context) -> Result<()> {
        self.chain[0].verify_current(context).map_err(io_error)?;
        for (index, (parent, child)) in self.chain.iter().zip(self.chain.iter().skip(1)).enumerate()
        {
            let current = metadata(context, parent, &self.names[index])?.ok_or(Error::Conflict)?;
            validate_dir(current, self.uid, index)?;
            if current.identity != child.identity() {
                return Err(Error::Conflict);
            }
            child.verify_current(context).map_err(io_error)?;
        }
        let last = self.chain.len() - 1;
        if let Some(missing) = self.names.get(last)
            && metadata(context, &self.chain[last], missing)?.is_some()
        {
            return Err(Error::Conflict);
        }
        Ok(())
    }

    pub(super) fn staging(&self, context: &'op Context) -> Result<ParentDir<'op>> {
        let parent = self.chain.get(DEPTH - 1).ok_or(Error::Conflict)?;
        let name = Path::new(STAGING);
        if let Some(current) = metadata(context, parent, name)? {
            validate_dir(current, self.uid, 1)?;
        }
        let (directory, _) =
            ParentDir::create_child_private(context, parent, name).map_err(io_error)?;
        self.verify_staging(context, &directory)?;
        Ok(directory)
    }

    pub(super) fn verify_staging(&self, context: &Context, staging: &ParentDir<'_>) -> Result<()> {
        let parent = self.chain.get(DEPTH - 1).ok_or(Error::Conflict)?;
        let info = metadata(context, parent, Path::new(STAGING))?.ok_or(Error::Conflict)?;
        validate_dir(info, self.uid, 1)?;
        if info.identity != staging.identity() {
            return Err(Error::Conflict);
        }
        staging.verify_current(context).map_err(io_error)
    }

    pub(in crate::runtime) fn open_handoff(
        &self,
        context: &'op Context,
        id: Uuid,
    ) -> Result<ParentDir<'op>> {
        let parent = self.leaf().ok_or(Error::NotFound)?;
        let name = archive_name(id);
        let directory =
            ParentDir::open_child(context, parent, Path::new(&name)).map_err(|error| {
                if error.kind == Kind::Io(ErrorKind::NotFound) {
                    Error::NotFound
                } else {
                    io_error(error)
                }
            })?;
        self.verify_handoff(context, &directory, id)?;
        Ok(directory)
    }

    pub(in crate::runtime) fn verify_handoff(
        &self,
        context: &Context,
        directory: &ParentDir<'_>,
        id: Uuid,
    ) -> Result<()> {
        self.verify(context)?;
        let parent = self.leaf().ok_or(Error::NotFound)?;
        let name = archive_name(id);
        let current = metadata(context, parent, Path::new(&name))?.ok_or(Error::NotFound)?;
        validate_dir(current, self.uid, DEPTH)?;
        if current.identity != directory.identity() {
            return Err(Error::Conflict);
        }
        directory.verify_current(context).map_err(io_error)
    }

    pub(in crate::runtime) fn sync_placement(&self, context: &Context) -> Result<()> {
        for directory in self.chain.iter().rev() {
            directory.sync_entries(context).map_err(io_error)?;
        }
        Ok(())
    }

    pub(super) fn list(&self, context: &Context, deadline: Instant) -> Result<Vec<Name>> {
        let Some(dir) = self.leaf() else {
            return Ok(Vec::new());
        };
        let entries = dir
            .names_excluding_directories(
                context,
                FILE_COUNT + 1,
                (FILE_COUNT + 1) * NAME_BYTES,
                deadline,
                archive_entry,
            )
            .map_err(io_error)?;
        if entries.limited {
            context.ensure_live().map_err(io_error)?;
            if Instant::now() >= deadline {
                return Err(Error::Unavailable);
            }
            return Err(Error::ResourceLimit);
        }
        let mut names = Vec::new();
        for entry in entries.names {
            if names.len() == FILE_COUNT {
                return Err(Error::ResourceLimit);
            }
            let name = Name::new(entry.into_string().map_err(|_| Error::Unsupported)?)
                .map_err(|_| Error::Unsupported)?;
            let info = metadata(context, dir, Path::new(name.as_str()))?.ok_or(Error::Conflict)?;
            validate_file(info, self.uid)?;
            names.push(name);
        }
        names.sort_unstable();
        Ok(names)
    }
}

fn archive_entry(name: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    if let Some(id) = name.strip_prefix("handoff-") {
        return parse_id(id).is_some();
    }
    name.strip_prefix(".soda-tmp-").is_some_and(|token| {
        token.len() == 32
            && token
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    })
}

#[cfg(all(test, target_env = "gnu"))]
mod tests;
