use super::{Failure, Result, io_failure};
use sodashitsu_persist::{
    Kind,
    file::{DirectoryPolicy, FileType, Metadata, ParentDir},
    operation::Context,
};
use sodashitsu_workspace_files as files;
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

const MAX_ANCESTORS: usize = 64;
const GIT_DIR: &str = ".git";

pub(super) struct Repository<'op> {
    // In order from the project root to the closest physical .git parent.
    inspected: Vec<ParentDir<'op>>,
    selected: Option<(ParentDir<'op>, PathBuf)>,
}

fn entry(context: &Context, parent: &ParentDir<'_>, name: &str) -> Result<Option<Metadata>> {
    match parent.entry_metadata(context, Path::new(name)) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind == Kind::Io(ErrorKind::NotFound) => Ok(None),
        Err(error) => Err(io_failure(error)),
    }
}

impl<'op> Repository<'op> {
    pub(super) fn find(context: &'op Context, configured: &Path) -> Result<Self> {
        let project = files::open_project(context, configured).map_err(|error| match error {
            files::Error::Changed | files::Error::Stale | files::Error::NotFound => {
                Failure::Changed
            }
            files::Error::Unsupported | files::Error::Invalid => Failure::Unsupported,
            files::Error::Cancelled | files::Error::TimedOut => Failure::Cancelled,
            files::Error::Limit => Failure::Limit,
            _ => Failure::Failed,
        })?;
        let mut inspected = vec![project];
        for _ in 0..MAX_ANCESTORS {
            let parent = inspected.last().expect("project root pinned");
            if let Some(expected) = entry(context, parent, GIT_DIR)? {
                if expected.file_type != FileType::Directory {
                    return Err(Failure::Unsupported);
                }
                let metadata = ParentDir::open_child(context, parent, Path::new(GIT_DIR))
                    .map_err(io_failure)?;
                if metadata.identity() != expected.identity {
                    return Err(Failure::Changed);
                }
                if entry(context, &metadata, "commondir")?.is_some() {
                    return Err(Failure::Unsupported);
                }
                let relative = inspected[0]
                    .path()
                    .strip_prefix(parent.path())
                    .map_err(|_| Failure::Changed)?;
                let path = if relative.as_os_str().is_empty() {
                    PathBuf::from(".")
                } else {
                    relative.to_owned()
                };
                let repository = Self {
                    inspected,
                    selected: Some((metadata, path)),
                };
                repository.recheck(context)?;
                return Ok(repository);
            }
            let Some(outer) = parent.path().parent() else {
                return Ok(Self {
                    inspected,
                    selected: None,
                });
            };
            if inspected.len() == MAX_ANCESTORS {
                break;
            }
            inspected.push(
                ParentDir::open_with_policy(context, outer, DirectoryPolicy::project())
                    .map_err(io_failure)?,
            );
        }
        Err(Failure::Limit)
    }

    pub(super) fn target(&self) -> Option<(&ParentDir<'op>, &Path)> {
        self.selected
            .as_ref()
            .map(|(directory, relative)| (directory, relative.as_path()))
    }

    pub(super) fn recheck(&self, context: &Context) -> Result<()> {
        let last = self.inspected.len() - 1;
        for (index, parent) in self.inspected.iter().enumerate() {
            parent.verify_current(context).map_err(io_failure)?;
            let current = entry(context, parent, GIT_DIR)?;
            if let Some((selected, _)) = &self.selected
                && index == last
            {
                selected.verify_current(context).map_err(io_failure)?;
                if current.is_none_or(|data| {
                    data.file_type != FileType::Directory || data.identity != selected.identity()
                }) || entry(context, selected, "commondir")?.is_some()
                {
                    return Err(Failure::Changed);
                }
            } else if current.is_some() {
                return Err(Failure::Changed);
            }
        }
        Ok(())
    }
}
