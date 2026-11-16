use super::{ConfigLocation, Error, Result};
use crate::{CONTAINER_BYTES, HEADER_BYTES, Manifest, Metadata, Package, PackageHeader};
use sha2::{Digest, Sha256};
use sodashitsu_extension_host::registration::{Entry, Scope};
use sodashitsu_persist::{
    Kind, Stage,
    file::{self, BoundedFile, FileType, ParentDir, ReadPolicy},
    operation::Context,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    path::{Component, Path, PathBuf},
};
const HEADER: &str = "package.header";
const PAYLOAD: &str = "payload";

pub(crate) fn location_path(location: &ConfigLocation) -> &Path {
    match location {
        ConfigLocation::User { directory } => directory,
        ConfigLocation::Project { root } => root,
    }
}
pub(crate) fn validate_location(location: &ConfigLocation) -> sodashitsu_persist::Result<()> {
    let path = location_path(location);
    if !path.is_absolute()
        || path.to_str().is_none()
        || path.as_os_str().len() > 4096
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err(sodashitsu_persist::Error::new(
            Kind::InvalidPath,
            Stage::Open,
        ));
    }
    Ok(())
}
pub(crate) fn root<'a>(ctx: &'a Context, location: &ConfigLocation) -> Result<ParentDir<'a>> {
    validate_location(location)?;
    let path = location_path(location);
    // Reject a final root link before ParentDir's canonicalization.
    if file::metadata(ctx, path)?.file_type != FileType::Directory {
        return Err(Error::Scope);
    }
    let dir = ParentDir::open(ctx, path)?;
    if dir.path() != path {
        return Err(Error::Scope);
    }
    Ok(dir)
}
pub(crate) fn scope_dir<'a>(
    ctx: &'a Context,
    location: &ConfigLocation,
    root: ParentDir<'a>,
    create: bool,
) -> Result<(Vec<ParentDir<'a>>, bool)> {
    let mut dirs = vec![root];
    let mut created = false;
    if location.scope() == Scope::Project {
        let child = if create {
            let (child, made) = ParentDir::create_child_private(ctx, &dirs[0], Path::new(".soda"))?;
            created = made;
            child
        } else {
            ParentDir::open_child(ctx, &dirs[0], Path::new(".soda"))?
        };
        dirs.push(child);
    }
    Ok((dirs, created))
}
fn private(ctx: &Context, dir: &ParentDir<'_>) -> Result<()> {
    let meta = dir.metadata(ctx)?;
    if meta.mode != 0o700 || meta.uid != file::current_uid()? {
        return Err(Error::Integrity);
    }
    dir.verify_current(ctx)?;
    Ok(())
}
pub(crate) fn payload_path(location: &ConfigLocation, id: &str) -> PathBuf {
    let base = location_path(location);
    let base = if location.scope() == Scope::Project {
        base.join(".soda")
    } else {
        base.to_owned()
    };
    base.join("packages").join(id).join(PAYLOAD)
}
pub(crate) fn open<'a>(
    ctx: &'a Context,
    location: &ConfigLocation,
    id: &str,
) -> Result<Vec<ParentDir<'a>>> {
    let (mut dirs, _) = scope_dir(ctx, location, root(ctx, location)?, false)?;
    for name in ["packages", id, PAYLOAD] {
        let child = ParentDir::open_child(ctx, dirs.last().expect("scope"), Path::new(name))?;
        private(ctx, &child)?;
        dirs.push(child);
    }
    Ok(dirs)
}
pub(crate) fn read_header(ctx: &Context, dirs: &[ParentDir<'_>]) -> Result<Vec<u8>> {
    let parent = &dirs[dirs.len() - 2];
    let file = BoundedFile::open_at(
        ctx,
        parent,
        Path::new(HEADER),
        ReadPolicy::private(HEADER_BYTES + 12)?,
    )?;
    let meta = file.metadata();
    if meta.mode != 0o600 {
        return Err(Error::Integrity);
    }
    let bytes = file.read_stable(ctx)?;
    if file::metadata(ctx, &parent.path().join(HEADER))? != meta {
        return Err(Error::Integrity);
    }
    parent.verify_current(ctx)?;
    Ok(bytes)
}
pub(crate) fn bound(
    header: &PackageHeader<'_>,
    location: &ConfigLocation,
    entry: &Entry,
) -> Result<()> {
    if location.scope() != entry.scope() {
        return Err(Error::Scope);
    }
    let reference = entry.package().ok_or(Error::NotManaged)?;
    if !entry
        .package_binding_matches()
        .map_err(|_| Error::Integrity)?
    {
        return Err(Error::Conflict);
    }
    let expected = header.manifest().bind(
        &payload_path(location, reference.install_id()),
        location.scope(),
        std::env::consts::OS,
        std::env::consts::ARCH,
    )?;
    if expected
        .package_binding_digest()
        .map_err(|_| Error::Integrity)?
        != reference.registration_digest()
    {
        return Err(Error::Conflict);
    }
    Ok(())
}
type Inventory = BTreeMap<String, BTreeSet<OsString>>;
fn inventory(manifest: &Manifest) -> Inventory {
    let mut map = Inventory::new();
    map.insert(String::new(), BTreeSet::new());
    for file in manifest.files() {
        let mut parent = String::new();
        let parts: Vec<_> = file.path().split('/').collect();
        for (index, part) in parts.iter().enumerate() {
            map.entry(parent.clone())
                .or_default()
                .insert(OsString::from(part));
            if index + 1 < parts.len() {
                if !parent.is_empty() {
                    parent.push('/');
                }
                parent.push_str(part);
                map.entry(parent.clone()).or_default();
            }
        }
    }
    map
}
fn tree(
    ctx: &Context,
    dir: &ParentDir<'_>,
    relative: &str,
    expected: &Inventory,
    budget: &mut usize,
) -> Result<()> {
    private(ctx, dir)?;
    let actual = dir.entry_names(ctx, 1024)?;
    *budget = budget.checked_add(actual.len()).ok_or(Error::Integrity)?;
    if *budget > 1024 {
        return Err(Error::Integrity);
    }
    let wanted = expected.get(relative).ok_or(Error::Integrity)?;
    if actual.iter().collect::<BTreeSet<_>>() != wanted.iter().collect::<BTreeSet<_>>() {
        return Err(Error::Integrity);
    }
    for name in actual {
        let name = name.to_str().ok_or(Error::Integrity)?;
        let path = if relative.is_empty() {
            name.to_owned()
        } else {
            format!("{relative}/{name}")
        };
        if expected.contains_key(&path) {
            let child = ParentDir::open_child(ctx, dir, Path::new(name))?;
            tree(ctx, &child, &path, expected, budget)?;
        }
    }
    dir.verify_current(ctx)?;
    Ok(())
}
/// Full installed-content verification inside an existing owned IO worker.
/// This neither grants approval nor starts a process or another worker.
pub fn verify_in(ctx: &Context, location: &ConfigLocation, entry: &Entry) -> Result<Metadata> {
    if entry.scope() != location.scope() {
        return Err(Error::Scope);
    }
    let reference = entry.package().ok_or(Error::NotManaged)?;
    let dirs = open(ctx, location, reference.install_id())?;
    let bytes = read_header(ctx, &dirs)?;
    let header = PackageHeader::parse(&bytes)?;
    bound(&header, location, entry)?;
    let parent = &dirs[dirs.len() - 2];
    if parent.entry_names(ctx, 3)? != vec![OsString::from(HEADER), OsString::from(PAYLOAD)] {
        return Err(Error::Integrity);
    }
    let payload = dirs.last().expect("payload");
    let expected = inventory(header.manifest());
    tree(ctx, payload, "", &expected, &mut 0)?;
    let mut hash = Sha256::new();
    hash.update(header.raw());
    let mut total = header.raw().len();
    for info in header.files() {
        let mut subdirs = Vec::new();
        let parts: Vec<_> = info.path.split('/').collect();
        for part in &parts[..parts.len() - 1] {
            let from = subdirs.last().unwrap_or(payload);
            let child = ParentDir::open_child(ctx, from, Path::new(part))?;
            private(ctx, &child)?;
            subdirs.push(child);
        }
        let parent = subdirs.last().unwrap_or(payload);
        let name = Path::new(parts.last().expect("file"));
        let opened = BoundedFile::open_at(
            ctx,
            parent,
            name,
            ReadPolicy::private(usize::try_from(info.bytes).map_err(|_| Error::Integrity)?)?,
        )?;
        let meta = opened.metadata();
        if meta.mode != if info.executable { 0o700 } else { 0o600 } || meta.len != info.bytes {
            return Err(Error::Integrity);
        }
        let data = opened.read_stable(ctx)?;
        if crate::bundle::hash(&data) != info.sha256 {
            return Err(Error::Integrity);
        }
        if file::metadata(ctx, &parent.path().join(name))? != meta {
            return Err(Error::Integrity);
        }
        hash.update(&data);
        total = total.checked_add(data.len()).ok_or(Error::Integrity)?;
        if total > CONTAINER_BYTES {
            return Err(Error::Integrity);
        }
        for dir in &subdirs {
            dir.verify_current(ctx)?;
        }
    }
    use std::fmt::Write;
    let mut digest = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(digest, "{byte:02x}").expect("String write");
    }
    if digest != reference.digest() || total != header.container_bytes() {
        return Err(Error::Integrity);
    }
    tree(ctx, payload, "", &expected, &mut 0)?;
    for dir in &dirs {
        dir.verify_current(ctx)?;
    }
    Ok(Metadata {
        digest,
        bytes: total,
        manifest: header.manifest().clone(),
        files: header.files().collect(),
    })
}
pub(crate) fn populate(
    ctx: &Context,
    dirs: &mut Vec<ParentDir<'_>>,
    package: &Package<'_>,
) -> Result<()> {
    let payload = dirs.last().expect("payload");
    for (index, info) in package.files().enumerate() {
        let mut subdirs = Vec::new();
        let parts: Vec<_> = info.path.split('/').collect();
        for part in &parts[..parts.len() - 1] {
            let from = subdirs.last().unwrap_or(payload);
            let (child, _) = ParentDir::create_child_private(ctx, from, Path::new(part))?;
            private(ctx, &child)?;
            subdirs.push(child);
        }
        let parent = subdirs.last().unwrap_or(payload);
        parent.create_artifact_file(
            ctx,
            Path::new(parts.last().expect("file")),
            package.file_data(index).expect("validated file"),
            info.executable,
        )?;
        for dir in &subdirs {
            dir.verify_current(ctx)?;
        }
    }
    let parent = &dirs[dirs.len() - 2];
    parent.create_artifact_file(ctx, Path::new(HEADER), package.header().raw(), false)?;
    for dir in dirs {
        dir.verify_current(ctx)?;
    }
    Ok(())
}
