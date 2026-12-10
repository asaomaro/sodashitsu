//! Discovery proof passed only by trusted local callers; never deserialize from a request.
use super::{Error, Result};
use crate::CONTAINER_BYTES;
use sodashitsu_extension_host::trust::Digest;
use sodashitsu_persist::{
    file::{self, BoundedFile, ParentDir, ReadPolicy},
    operation::Context,
};
use std::{
    ffi::OsString,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Copy, Debug)]
pub enum Placement {
    Root,
    Plugins,
    SodaPlugins,
    SodaPackages,
}
impl Placement {
    fn components(self) -> &'static [&'static str] {
        match self {
            Self::Root => &[],
            Self::Plugins => &["plugins"],
            Self::SodaPlugins => &[".soda", "plugins"],
            Self::SodaPackages => &[".soda", "packages"],
        }
    }
}
#[derive(Clone)]
pub struct CheckedSource {
    root: PathBuf,
    placement: Placement,
    directory_ids: Vec<file::Identity>,
    basename: OsString,
    file_id: file::Identity,
    pub(super) package_digest: Digest,
}
impl CheckedSource {
    /// Called by trusted discovery after a stable parse. The digest is the
    /// native package hash, not a registration/approval fingerprint.
    pub fn new(
        root: PathBuf,
        placement: Placement,
        directory_ids: Vec<file::Identity>,
        basename: OsString,
        file_id: file::Identity,
        package_digest: Digest,
    ) -> Result<Self> {
        let path = Path::new(&basename);
        let mut components = path.components();
        if !root.is_absolute()
            || root.as_os_str().len() > 4096
            || root
                .components()
                .any(|c| matches!(c, Component::CurDir | Component::ParentDir))
            || directory_ids.len() != placement.components().len() + 1
            || !matches!(components.next(), Some(Component::Normal(_)))
            || components.next().is_some()
            || path.extension() != Some(std::ffi::OsStr::new("sodaplugin"))
        {
            return Err(Error::Scope);
        }
        Ok(Self {
            root,
            placement,
            directory_ids,
            basename,
            file_id,
            package_digest,
        })
    }
    pub(super) fn read(&self, ctx: &Context) -> Result<Vec<u8>> {
        let mut dirs = vec![ParentDir::open_exact(ctx, &self.root)?];
        if dirs[0].identity() != self.directory_ids[0] {
            return Err(Error::Conflict);
        }
        for (i, component) in self.placement.components().iter().enumerate() {
            let next =
                ParentDir::open_child(ctx, dirs.last().expect("root"), Path::new(component))?;
            if next.identity() != self.directory_ids[i + 1] {
                return Err(Error::Conflict);
            }
            dirs.push(next);
        }
        let parent = dirs.last().expect("root");
        let name = Path::new(&self.basename);
        let before = parent.entry_metadata(ctx, name)?;
        let opened =
            BoundedFile::open_at(ctx, parent, name, ReadPolicy::private(CONTAINER_BYTES)?)?;
        if before != opened.metadata() || before.identity != self.file_id {
            return Err(Error::Conflict);
        }
        let bytes = opened.read_stable(ctx)?;
        if parent.entry_metadata(ctx, name)? != before {
            return Err(Error::Conflict);
        }
        for dir in &dirs {
            dir.verify_current(ctx)?;
        }
        Ok(bytes)
    }
}
