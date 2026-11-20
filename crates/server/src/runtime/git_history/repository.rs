use super::{Failure, Result, io_failure};
use sodashitsu_persist::{
    Kind,
    file::{DirectoryPolicy, FileType, Metadata, ParentDir},
    operation::Context,
};
use sodashitsu_workspace_files::{self as files, ProjectInstance};
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

const MAX_ANCESTORS: usize = 64;
const GIT_DIR: &str = ".git";

pub(super) struct Repository<'op> {
    // In order from the project root to the closest physical .git parent.
    inspected: Vec<ParentDir<'op>>,
    selected: Option<(ParentDir<'op>, Option<PathBuf>)>,
}

pub(super) struct Worktree<'repo, 'op> {
    pub(super) metadata: &'repo ParentDir<'op>,
    pub(super) root: &'repo ParentDir<'op>,
    pub(super) project: &'repo ParentDir<'op>,
    pub(super) ancestors: &'repo [ParentDir<'op>],
    pub(super) prefix: Option<&'repo Path>,
}

fn entry(context: &Context, parent: &ParentDir<'_>, name: &str) -> Result<Option<Metadata>> {
    match parent.entry_metadata(context, Path::new(name)) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind == Kind::Io(ErrorKind::NotFound) => Ok(None),
        Err(error) => Err(io_failure(error)),
    }
}

fn repository_child<'op>(
    context: &'op Context,
    parent: &ParentDir<'op>,
    name: &str,
) -> Result<Option<ParentDir<'op>>> {
    let Some(expected) = entry(context, parent, name)? else {
        return Ok(None);
    };
    if expected.file_type != FileType::Directory {
        return Err(Failure::Unsupported);
    }
    let child = ParentDir::open_child(context, parent, Path::new(name)).map_err(io_failure)?;
    if child.identity() != expected.identity {
        return Err(Failure::Changed);
    }
    Ok(Some(child))
}

fn verify_metadata<'op>(context: &'op Context, metadata: &ParentDir<'op>) -> Result<()> {
    if entry(context, metadata, "commondir")?.is_some() {
        return Err(Failure::Unsupported);
    }
    if let Some(objects) = repository_child(context, metadata, "objects")?
        && let Some(info) = repository_child(context, &objects, "info")?
        && entry(context, &info, "alternates")?.is_some()
    {
        return Err(Failure::Unsupported);
    }
    Ok(())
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
        Self::find_pinned(context, project)
    }

    pub(super) fn find_pinned(context: &'op Context, project: ParentDir<'op>) -> Result<Self> {
        let mut inspected = vec![project];
        for _ in 0..MAX_ANCESTORS {
            let parent = inspected.last().expect("project root pinned");
            if let Some(metadata) = repository_child(context, parent, GIT_DIR)? {
                verify_metadata(context, &metadata)?;
                let relative = inspected[0]
                    .path()
                    .strip_prefix(parent.path())
                    .map_err(|_| Failure::Changed)?;
                let path = (!relative.as_os_str().is_empty()).then(|| relative.to_owned());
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

    pub(super) fn target(&self) -> Option<(&ParentDir<'op>, Option<&Path>)> {
        self.selected
            .as_ref()
            .map(|(directory, relative)| (directory, relative.as_deref()))
    }

    pub(super) fn worktree(&self) -> Option<Worktree<'_, 'op>> {
        let (metadata, prefix) = self.target()?;
        Some(Worktree {
            metadata,
            root: self.inspected.last().expect("repository root pinned"),
            project: &self.inspected[0],
            ancestors: &self.inspected[1..],
            prefix,
        })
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
                }) {
                    return Err(Failure::Changed);
                }
                verify_metadata(context, selected)?;
            } else if current.is_some() {
                return Err(Failure::Changed);
            }
        }
        Ok(())
    }
}

#[derive(PartialEq, Eq)]
pub(in crate::runtime) struct RepositoryBinding(Option<(ProjectInstance, Option<PathBuf>)>);

impl RepositoryBinding {
    pub(super) fn observe(context: &Context, repository: &Repository<'_>) -> Result<Self> {
        let Some((metadata, relative)) = repository.target() else {
            return Ok(Self(None));
        };
        let instance = ProjectInstance {
            stat: metadata.identity(),
            handle: metadata.stable_handle(context).map_err(io_failure)?,
        };
        Ok(Self(Some((instance, relative.map(Path::to_owned)))))
    }

    pub(in crate::runtime) fn verify<'op>(
        &self,
        context: &'op Context,
        project: &ParentDir<'op>,
    ) -> crate::runtime::Result<()> {
        use crate::runtime::Error;

        let compare = || {
            let duplicate = project.duplicate(context).map_err(io_failure)?;
            let repository = Repository::find_pinned(context, duplicate)?;
            let actual = Self::observe(context, &repository)?;
            repository.recheck(context)?;
            if actual != *self {
                return Err(Failure::Changed);
            }
            Ok(())
        };
        compare().map_err(|error| match error {
            Failure::Changed | Failure::Unsupported => Error::Conflict,
            _ => Error::Unavailable,
        })
    }
}
