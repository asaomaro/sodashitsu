//! Physical file phase within the existing integration operation pool.
use crate::runtime::lifecycle::ConnectionGrant;
use sodashitsu_persist::{
    Error, Kind, Result, Stage,
    atomic::{CommitMode, PreparedWrite},
    file::{BoundedFile, Metadata, ParentDir, ReadPolicy},
    operation::Context,
};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub metadata: Option<Metadata>,
    pub bytes: Option<Vec<u8>>,
}
fn changed() -> Error {
    Error::new(Kind::IdentityChanged, Stage::Commit)
}

pub fn snapshot<'a>(
    ctx: &'a Context,
    parent: &ParentDir<'a>,
    name: &Path,
    maximum: usize,
) -> Result<Snapshot> {
    match BoundedFile::open_at(ctx, parent, name, ReadPolicy::private(maximum)?) {
        Ok(file) => {
            let metadata = file.metadata();
            let bytes = file.read_stable(ctx)?;
            parent.verify_current(ctx)?;
            Ok(Snapshot {
                metadata: Some(metadata),
                bytes: Some(bytes),
            })
        }
        Err(e) if e.kind == Kind::Io(std::io::ErrorKind::NotFound) => {
            parent.verify_current(ctx)?;
            Ok(Snapshot {
                metadata: None,
                bytes: None,
            })
        }
        Err(e) => Err(e),
    }
}

/// Final publication checks the normal connection across the single rename.
/// The expected snapshot was captured before staging; both identity and bytes
/// are checked again, including the expected non-existence case.
pub fn replace<'a>(
    ctx: &'a Context,
    parent: &'a ParentDir<'a>,
    name: &Path,
    expected: &Snapshot,
    bytes: &[u8],
    maximum: usize,
    grant: &ConnectionGrant,
) -> Result<()> {
    let mode = expected.metadata.map_or(0o600, |m| m.mode & 0o777);
    let writer = PreparedWrite::prepare_with_mode(ctx, parent, name, bytes, mode)?;
    writer.commit_with_publication(
        ctx,
        None,
        CommitMode::Replace,
        || {
            if snapshot(ctx, parent, name, maximum)? == *expected {
                Ok(())
            } else {
                Err(changed())
            }
        },
        |rename| grant.publish(rename).map_err(|_| changed())?,
    )?;
    Ok(())
}

/// Persistent deletion is guarded by the current connection at publication.
pub fn remove(
    ctx: &Context,
    parent: &ParentDir<'_>,
    name: &Path,
    expected: &Snapshot,
    grant: &ConnectionGrant,
) -> Result<()> {
    let (Some(meta), Some(bytes)) = (expected.metadata, expected.bytes.as_deref()) else {
        return Err(changed());
    };
    parent.delete_checked_with_publication(ctx, name, meta, bytes, |unlink| {
        grant.publish(unlink).map_err(|_| changed())?
    })
}
