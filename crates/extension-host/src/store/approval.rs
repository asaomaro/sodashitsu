//! Current native trust records over the host-owned persistence pool.
use super::{
    DiskRead, Signature, StoreError, StoreResult, WriteOperation, WriteReport, disk_read,
    disk_read_at, lift,
};
use crate::{
    registration::Entry,
    trust::{self, Change, Digest, Document},
};
use sodashitsu_persist::{
    Result,
    atomic::PreparedWrite,
    file::ParentDir,
    lock::{LockLease, LockOptions},
    operation::{Context, Operation, OperationPool, WriterGate},
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
pub const FILE_NAME: &str = "extension-approvals.json";
#[derive(Default, Debug)]
pub struct ApprovalLoad {
    pub document: Document,
    pub problem: Option<String>,
    pub available: bool,
}
#[derive(Clone)]
pub struct ApprovalStore {
    directory: PathBuf,
    pool: OperationPool,
    writer: WriterGate,
    timeout: Duration,
    lock_options: LockOptions,
}
impl std::fmt::Debug for ApprovalStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApprovalStore")
            .field("busy", &self.writer.is_busy())
            .finish_non_exhaustive()
    }
}
enum Snapshot {
    Loaded(Document),
    Missing,
    Corrupt,
    Unreadable,
}
fn snapshot(read: DiskRead) -> Snapshot {
    match read {
        DiskRead::Missing => Snapshot::Missing,
        DiskRead::Corrupt(_) => Snapshot::Corrupt,
        DiskRead::Unreadable(_) => Snapshot::Unreadable,
        DiskRead::Bytes(bytes) => match Document::parse(&bytes) {
            Ok(doc) => Snapshot::Loaded(doc),
            Err(_) => Snapshot::Corrupt,
        },
    }
}
fn as_load(snapshot: Snapshot) -> ApprovalLoad {
    match snapshot {
        Snapshot::Loaded(document)=>ApprovalLoad{document,problem:None,available:true},
        Snapshot::Missing=>ApprovalLoad{available:true,..Default::default()},
        Snapshot::Corrupt=>ApprovalLoad{problem:Some("extension-approvals.json: invalid current state; project extensions require approval".into()),..Default::default()},
        Snapshot::Unreadable=>ApprovalLoad{problem:Some("extension-approvals.json: unreadable state; project extensions require approval".into()),..Default::default()},
    }
}
enum Mutation {
    Approve {
        root: String,
        entry: Box<Entry>,
        digest: Digest,
        at_ms: u64,
    },
    Deny {
        root: String,
        id: String,
        digest: Digest,
        at_ms: u64,
    },
    RevokeRecord {
        key: String,
        expected: Digest,
    },
    Revoke {
        root: String,
        id: String,
        approved_only: bool,
    },
}
impl Mutation {
    fn change(&self) -> Change<'_> {
        match self {
            Self::Approve {
                root,
                entry,
                digest,
                at_ms,
            } => Change::Approve {
                root,
                entry,
                expected: *digest,
                at_ms: *at_ms,
            },
            Self::Deny {
                root,
                id,
                digest,
                at_ms,
            } => Change::Deny {
                root,
                id,
                digest: *digest,
                at_ms: *at_ms,
            },
            Self::RevokeRecord { .. } => {
                unreachable!("conditional record plans against locked document")
            }
            Self::Revoke {
                root,
                id,
                approved_only: false,
            } => Change::Revoke { root, id },
            Self::Revoke {
                root,
                id,
                approved_only: true,
            } => Change::RevokeApproved { root, id },
        }
    }
    fn validate(&self) -> StoreResult<()> {
        if let Self::RevokeRecord { key, .. } = self {
            return if trust::valid_project_key(key) {
                Ok(())
            } else {
                Err(StoreError::InvalidInput)
            };
        }
        Document::default()
            .plan(self.change())
            .map(|_| ())
            .map_err(domain_error)
    }
    fn plan(&self, document: &Document) -> StoreResult<Document> {
        if let Self::RevokeRecord { key, expected } = self {
            let record = document
                .records()
                .iter()
                .find(|record| {
                    trust::project_key(record.root(), record.id())
                        .ok()
                        .as_deref()
                        == Some(key.as_str())
                })
                .ok_or(StoreError::ApprovalChanged)?;
            if trust::record_fingerprint(record) != *expected {
                return Err(StoreError::ApprovalChanged);
            }
            return document
                .plan(Change::Revoke {
                    root: record.root(),
                    id: record.id(),
                })
                .map_err(domain_error);
        }
        document.plan(self.change()).map_err(domain_error)
    }
}
fn domain_error(error: trust::Error) -> StoreError {
    match error {
        trust::Error::Limit => StoreError::TooLarge,
        _ => StoreError::InvalidInput,
    }
}
impl ApprovalStore {
    pub fn new(directory: PathBuf, pool: OperationPool) -> Self {
        Self::with_options(
            directory,
            pool,
            Duration::from_secs(2),
            LockOptions::default(),
        )
    }
    pub fn with_options(
        directory: PathBuf,
        pool: OperationPool,
        timeout: Duration,
        lock_options: LockOptions,
    ) -> Self {
        Self {
            directory,
            pool,
            writer: WriterGate::new(),
            timeout,
            lock_options,
        }
    }
    pub fn file_path(&self) -> PathBuf {
        self.directory.join(FILE_NAME)
    }
    pub fn is_writing(&self) -> bool {
        self.writer.is_busy()
    }
    pub fn load(&self) -> Result<Operation<ApprovalLoad>> {
        let path = self.file_path();
        self.pool.start(self.timeout, move |ctx| {
            Ok(as_load(snapshot(disk_read(ctx, &path, trust::FILE_BYTES)?)))
        })
    }
    pub fn signature(&self) -> Result<Operation<Signature>> {
        let path = self.file_path();
        self.pool
            .start(self.timeout, move |ctx| super::signature(ctx, &path))
    }
    /// Numeric wall time is captured by the host at the decision, before lock wait.
    pub fn decide_approved(
        &self,
        root: String,
        entry: Entry,
        digest: Digest,
        at_ms: u64,
    ) -> StoreResult<WriteOperation> {
        self.mutate(Mutation::Approve {
            root,
            entry: Box::new(entry),
            digest,
            at_ms,
        })
    }
    pub fn decide_denied(
        &self,
        root: String,
        id: String,
        digest: Digest,
        at_ms: u64,
    ) -> StoreResult<WriteOperation> {
        self.mutate(Mutation::Deny {
            root,
            id,
            digest,
            at_ms,
        })
    }
    pub fn revoke(&self, root: String, id: String) -> StoreResult<WriteOperation> {
        self.mutate(Mutation::Revoke {
            root,
            id,
            approved_only: false,
        })
    }
    pub fn revoke_record(&self, key: String, expected: Digest) -> StoreResult<WriteOperation> {
        self.mutate(Mutation::RevokeRecord { key, expected })
    }
    pub fn revoke_approved_only(&self, root: String, id: String) -> StoreResult<WriteOperation> {
        self.mutate(Mutation::Revoke {
            root,
            id,
            approved_only: true,
        })
    }
    fn mutate(&self, mutation: Mutation) -> StoreResult<WriteOperation> {
        mutation.validate()?;
        let directory = self.directory.clone();
        let options = self.lock_options;
        let op = self
            .writer
            .start(&self.pool, self.timeout, move |ctx| {
                lift(write(ctx, &directory, options, mutation))
            })
            .map_err(StoreError::from)?;
        Ok(WriteOperation::new(op))
    }
}
fn write(
    context: &Context,
    directory: &Path,
    options: LockOptions,
    mutation: Mutation,
) -> StoreResult<WriteReport> {
    let parent = ParentDir::open(context, directory)?;
    let lease = LockLease::acquire(context, &parent, Path::new(FILE_NAME), options)?;
    lease.verify(context)?;
    let current = snapshot(disk_read_at(
        context,
        &parent,
        Path::new(FILE_NAME),
        trust::FILE_BYTES,
    )?);
    let document = match current {
        Snapshot::Loaded(doc) => doc,
        Snapshot::Missing => Document::default(),
        Snapshot::Corrupt => return Err(StoreError::ApprovalInvalid),
        Snapshot::Unreadable => return Err(StoreError::ApprovalUnreadable),
    };
    let after = mutation.plan(&document)?;
    if after == document {
        lease.release()?;
        return Ok(WriteReport { changed: false });
    }
    let bytes = after.to_json().map_err(domain_error)?;
    if bytes.len() > trust::FILE_BYTES {
        return Err(StoreError::TooLarge);
    }
    lease.verify(context)?;
    PreparedWrite::prepare(context, &parent, Path::new(FILE_NAME), bytes.as_bytes())?
        .commit(context, Some(&lease))?;
    lease.release()?;
    Ok(WriteReport { changed: true })
}
