//! Trusted filesystem results, not wire capabilities.
use crate::{FilePath, Version};
use sodashitsu_persist::file::{DirectoryHandle, Identity, Metadata};
use std::{fmt, path::PathBuf};
/// Produced by project verification, never accepted from a wire document.
/// ```compile_fail
/// let _: sodashitsu_workspace_files::ProjectSpec = serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone)]
pub struct ProjectSpec {
    pub(crate) root: PathBuf,
    pub(crate) identity: Identity,
}
impl ProjectSpec {
    pub fn identity(&self) -> Identity {
        self.identity
    }
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }
}
impl fmt::Debug for ProjectSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ProjectSpec([redacted])")
    }
}
/// Identity that also distinguishes reincarnations of one filesystem inode.
#[derive(Clone, PartialEq, Eq)]
pub struct ProjectInstance {
    pub stat: Identity,
    pub handle: DirectoryHandle,
}
/// Only an actual stable read creates this value. Authentication stays in callers.
/// ```compile_fail
/// let _: sodashitsu_workspace_files::ReadTicket = serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone)]
pub struct ReadTicket {
    pub(crate) project: ProjectSpec,
    pub(crate) path: FilePath,
    pub(crate) metadata: Metadata,
    pub(crate) version: Version,
    pub(crate) writable: bool,
}
impl ReadTicket {
    pub fn project(&self) -> &ProjectSpec {
        &self.project
    }
    pub fn path(&self) -> &FilePath {
        &self.path
    }
    pub fn metadata(&self) -> Metadata {
        self.metadata
    }
    pub fn version(&self) -> &Version {
        &self.version
    }
    pub fn writable(&self) -> bool {
        self.writable
    }
}
impl fmt::Debug for ReadTicket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ReadTicket([redacted])")
    }
}

/// A file version read through the verified physical project instance.
/// Only a successful scoped read can produce this ticket.
/// ```compile_fail
/// fn fixed(ticket: sodashitsu_workspace_files::ReadTicket) -> sodashitsu_workspace_files::ScopedReadTicket {
///     ticket
/// }
/// ```
#[derive(Clone)]
pub struct ScopedReadTicket {
    pub(crate) file: ReadTicket,
    pub(crate) instance: ProjectInstance,
}
impl ScopedReadTicket {
    pub fn version(&self) -> &Version {
        self.file.version()
    }

    pub fn writable(&self) -> bool {
        self.file.writable()
    }
}
impl fmt::Debug for ScopedReadTicket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ScopedReadTicket([redacted])")
    }
}
