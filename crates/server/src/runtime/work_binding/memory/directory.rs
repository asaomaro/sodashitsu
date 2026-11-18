use super::{Error, Result, io_error};
use sodashitsu_persist::{
    Kind,
    file::{self, FileType, Metadata, ParentDir},
    operation::Context,
};
use sodashitsu_protocol::work_memory::{FILE_COUNT, NAME_BYTES, Name, TEXT_BYTES};
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Instant,
};
use uuid::Uuid;

const DEPTH: usize = 3;

pub(super) struct Area<'op> {
    chain: Vec<ParentDir<'op>>,
    names: [PathBuf; DEPTH],
    uid: u32,
}

fn metadata(context: &Context, parent: &ParentDir<'_>, name: &Path) -> Result<Option<Metadata>> {
    match parent.entry_metadata(context, name) {
        Ok(info) => Ok(Some(info)),
        Err(error) if error.kind == Kind::Io(ErrorKind::NotFound) => Ok(None),
        Err(error) => Err(io_error(error)),
    }
}

fn validate_dir(info: Metadata, uid: u32, index: usize) -> Result<()> {
    let forbidden = if index == 0 { 0o022 } else { 0o077 };
    if info.file_type != FileType::Directory
        || info.uid != uid
        || info.mode & forbidden != 0
        || info.mode & 0o500 != 0o500
    {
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
    pub(super) fn open(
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

    pub(super) fn leaf(&self) -> Option<&ParentDir<'op>> {
        self.chain.get(DEPTH)
    }

    pub(super) fn uid(&self) -> u32 {
        self.uid
    }

    pub(super) fn verify(&self, context: &Context) -> Result<()> {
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

    pub(super) fn list(
        &self,
        context: &Context,
        deadline: Instant,
        preparation: Option<&Path>,
    ) -> Result<Vec<Name>> {
        let Some(dir) = self.leaf() else {
            return Ok(Vec::new());
        };
        let allowance = usize::from(preparation.is_some());
        let entries = dir
            .names(
                context,
                FILE_COUNT + 1 + allowance,
                (FILE_COUNT + 1 + allowance) * NAME_BYTES,
                deadline,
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
            if preparation.is_some_and(|name| name.as_os_str() == entry) {
                continue;
            }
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
