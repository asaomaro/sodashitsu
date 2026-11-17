use crate::{Error, FilePath, Result, Version};
use sodashitsu_persist::{
    file::{DirectoryPolicy, Identity, Metadata, ParentDir},
    operation::Context,
};
use sodashitsu_workspace_files::{self as files, ProjectSpec, ReadData, RelativePath};
use std::path::Path;

pub(crate) fn persistence(e: sodashitsu_persist::Error) -> Error {
    use sodashitsu_persist::Kind;
    match e.kind {
        Kind::Cancelled => Error::Cancelled,
        Kind::TimedOut => Error::TimedOut,
        Kind::IdentityChanged | Kind::ParentChanged | Kind::ConditionChanged => Error::Changed,
        Kind::Io(std::io::ErrorKind::NotFound) => Error::NotFound,
        Kind::Io(std::io::ErrorKind::NotADirectory) => Error::Unsupported,
        Kind::Symlink
        | Kind::NotDirectory
        | Kind::NotRegular
        | Kind::WrongOwner
        | Kind::Permissions => Error::Unsupported,
        Kind::TooLarge | Kind::Allocation => Error::Limit,
        Kind::InvalidPath | Kind::InvalidLimit => Error::Invalid,
        Kind::WorkerPanic
        | Kind::WorkerLost
        | Kind::OperationMismatch
        | Kind::NoRuntime
        | Kind::Finished
        | Kind::AlreadyCommitting => Error::Internal,
        Kind::PoolFull | Kind::WriteBusy => Error::Busy,
        _ => Error::Io,
    }
}
pub(crate) fn root<'a>(ctx: &'a Context, p: &ProjectSpec) -> Result<ParentDir<'a>> {
    let d = ParentDir::open_with_policy(ctx, p.root(), DirectoryPolicy::project())
        .map_err(persistence)?;
    if d.identity() != p.identity() {
        return Err(Error::Changed);
    }
    Ok(d)
}
pub(crate) fn chain<'a>(
    ctx: &'a Context,
    p: &ProjectSpec,
    path: &RelativePath,
) -> Result<Vec<ParentDir<'a>>> {
    let mut dirs = vec![root(ctx, p)?];
    for part in path.components() {
        let next = ParentDir::open_child(ctx, dirs.last().unwrap(), Path::new(part))
            .map_err(persistence)?;
        dirs.push(next);
    }
    for d in &dirs {
        d.verify_current(ctx).map_err(persistence)?;
    }
    Ok(dirs)
}
/// Observe a fixed candidate without reading it; missing parents mean absence.
/// The trusted anchor and every parent actually opened are still revalidated.
pub(crate) fn entry(ctx: &Context, p: &ProjectSpec, path: &FilePath) -> Result<Option<Metadata>> {
    let mut parts = path.as_str().split('/').collect::<Vec<_>>();
    let name = parts.pop().ok_or(Error::Invalid)?;
    let mut dirs = vec![root(ctx, p)?];
    for part in parts {
        match ParentDir::open_child(ctx, dirs.last().unwrap(), Path::new(part)).map_err(persistence)
        {
            Ok(d) => dirs.push(d),
            Err(Error::NotFound) => {
                for d in &dirs {
                    d.verify_current(ctx).map_err(persistence)?;
                }
                root(ctx, p)?;
                return Ok(None);
            }
            Err(e) => return Err(e),
        }
    }
    let observed = match dirs
        .last()
        .unwrap()
        .entry_metadata(ctx, Path::new(name))
        .map_err(persistence)
    {
        Ok(m) => Some(m),
        Err(Error::NotFound) => None,
        Err(e) => return Err(e),
    };
    for d in &dirs {
        d.verify_current(ctx).map_err(persistence)?;
    }
    root(ctx, p)?;
    Ok(observed)
}
#[derive(Clone)]
pub(crate) struct Directory {
    pub path: RelativePath,
    pub identities: Vec<Identity>,
}
impl Directory {
    pub fn capture(ctx: &Context, p: &ProjectSpec, path: RelativePath) -> Result<Self> {
        let dirs = chain(ctx, p, &path)?;
        Ok(Self {
            path,
            identities: dirs.iter().map(|d| d.identity()).collect(),
        })
    }
    pub fn verify(&self, ctx: &Context, p: &ProjectSpec) -> Result<()> {
        let dirs = chain(ctx, p, &self.path).map_err(changed)?;
        if !dirs
            .iter()
            .map(|d| d.identity())
            .eq(self.identities.iter().copied())
        {
            return Err(Error::Changed);
        }
        Ok(())
    }
    pub fn bytes(&self) -> usize {
        self.path.as_str().len() + self.identities.len() * 16 + 48
    }
}
#[derive(Clone)]
pub(crate) struct Guard {
    pub root: usize,
    pub path: FilePath,
    pub directory: Directory,
    pub metadata: Metadata,
    pub version: Version,
}
impl Guard {
    pub fn maximum_bytes(path: &FilePath) -> usize {
        let parent = path.as_str().rsplit_once('/').map_or("", |(p, _)| p);
        let identities = parent.split('/').filter(|p| !p.is_empty()).count() + 1;
        path.as_str().len() + parent.len() + identities * 16 + 48 + 192
    }
    pub fn capture(
        ctx: &Context,
        root: usize,
        p: &ProjectSpec,
        path: FilePath,
        max: usize,
    ) -> Result<(Self, ReadData)> {
        let parent = path.as_str().rsplit_once('/').map_or("", |(a, _)| a);
        let directory = Directory::capture(ctx, p, RelativePath::parse(parent)?)?;
        let data = files::read_bounded(ctx, p, &path, max)?;
        directory.verify(ctx, p)?;
        let g = Self {
            root,
            path,
            directory,
            metadata: data.ticket.metadata(),
            version: data.ticket.version().clone(),
        };
        Ok((g, data))
    }
    pub fn verify(&self, ctx: &Context, p: &ProjectSpec) -> Result<()> {
        self.directory.verify(ctx, p)?;
        let dirs = chain(ctx, p, &self.directory.path).map_err(changed)?;
        let name = self
            .path
            .as_str()
            .rsplit('/')
            .next()
            .ok_or(Error::Internal)?;
        let meta = dirs
            .last()
            .unwrap()
            .entry_metadata(ctx, Path::new(name))
            .map_err(persistence)
            .map_err(changed)?;
        if meta != self.metadata {
            return Err(Error::Changed);
        }
        Ok(())
    }
    pub fn bytes(&self) -> usize {
        self.path.as_str().len() + self.directory.bytes() + 192
    }
}
pub(crate) fn changed(e: Error) -> Error {
    match e {
        Error::NotFound | Error::Unsupported | Error::Invalid => Error::Changed,
        _ => e,
    }
}
pub(crate) fn joined(prefix: &str, name: &str) -> Result<FilePath> {
    FilePath::parse(&if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}/{name}")
    })
}
