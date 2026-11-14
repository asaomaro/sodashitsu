use super::{
    DiskRead, Signature, StoreError, StoreResult, WriteOperation, WriteReport, disk_read,
    disk_read_at, lift, utf8,
};
use crate::{
    approval::{self, ApprovalSet, Change, Denied, Digest, Read, Record},
    config::{PathFlavor, ValidatedEntry},
};
use sodashitsu_persist::{
    Result,
    atomic::PreparedWrite,
    file::ParentDir,
    lock::{LockLease, LockOptions},
    operation::{Context, Operation, OperationPool, WriterGate},
};
use sodashitsu_protocol::raw_json::Utf16String;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
pub const FILE_NAME: &str = "extension-approvals.json";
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
    Loaded(Vec<Record>),
    Missing,
    Corrupt(&'static str),
    Future,
    Unreadable(String),
}
fn snapshot(read: DiskRead) -> Snapshot {
    match read {
        DiskRead::Missing => Snapshot::Missing,
        DiskRead::Corrupt(reason) => Snapshot::Corrupt(reason),
        DiskRead::Unreadable(reason) => Snapshot::Unreadable(reason),
        DiskRead::Bytes(bytes) => {
            match utf8(&bytes).map(|text| approval::parse_approval_json(text, PathFlavor::Posix)) {
                Some(Read::Loaded(records)) => Snapshot::Loaded(records),
                Some(Read::Future) => Snapshot::Future,
                Some(Read::Corrupt(reason)) => Snapshot::Corrupt(reason),
                None => Snapshot::Corrupt("JSON として読めません"),
            }
        }
    }
}
fn as_set(read: Snapshot) -> ApprovalSet {
    match read {
        Snapshot::Loaded(records) => Read::Loaded(records).into_set(),
        Snapshot::Missing => Read::Loaded(Vec::new()).into_set(),
        Snapshot::Corrupt(reason) => Read::Corrupt(reason).into_set(),
        Snapshot::Future => Read::Future.into_set(),
        Snapshot::Unreadable(reason) => ApprovalSet {
            records: Vec::new(),
            problem: Some(format!(
                "{FILE_NAME}: {reason}。承認の記録がないものとして扱います（すべて承認待ちです）"
            )),
        },
    }
}
enum Mutation {
    Approve {
        root: String,
        entry: Box<ValidatedEntry>,
        digest: Digest,
        at: Utf16String,
    },
    Deny {
        root: String,
        id: String,
        digest: Digest,
        at: Utf16String,
    },
    Revoke {
        root: String,
        id: String,
        approved_only: bool,
    },
}
impl Mutation {
    fn identity(&self) -> (&str, &str) {
        match self {
            Self::Approve { root, entry, .. } => (root, &entry.entry().id),
            Self::Deny { root, id, .. } | Self::Revoke { root, id, .. } => (root, id),
        }
    }
    fn validate(&self) -> StoreResult<()> {
        let (root, id) = self.identity();
        if root.chars().take(1025).count() > 1024 || id.len() > 64 {
            return Err(StoreError::InvalidInput);
        }
        let placeholder = Utf16String::from("1");
        let at = match self {
            Self::Approve { at, .. } | Self::Deny { at, .. } => at,
            Self::Revoke { .. } => &placeholder,
        };
        if char::decode_utf16(at.units().iter().copied())
            .take(41)
            .count()
            > 40
        {
            return Err(StoreError::InvalidInput);
        }
        // Reuse the storage schema for root/id/at instead of a second validator.
        let probe = Record {
            root: root.to_owned(),
            id: id.to_owned(),
            approved: None,
            denied: Some(Denied {
                digest: Digest::from_hex(&"0".repeat(64)).expect("fixed valid digest"),
                at: at.clone(),
            }),
        };
        if !matches!(
            approval::parse_approval_json(&approval::records_json(&[probe]), PathFlavor::Posix),
            Read::Loaded(_)
        ) {
            return Err(StoreError::InvalidInput);
        }
        Ok(())
    }
    fn plan(&self, records: &[Record]) -> StoreResult<Vec<Record>> {
        let empty = Utf16String::from("1");
        let (change, at) = match self {
            Self::Approve {
                root,
                entry,
                digest,
                at,
            } => (
                Change::Approve {
                    root,
                    entry,
                    digest: *digest,
                },
                at,
            ),
            Self::Deny {
                root,
                id,
                digest,
                at,
            } => (
                Change::Deny {
                    root,
                    id,
                    digest: *digest,
                },
                at,
            ),
            Self::Revoke {
                root,
                id,
                approved_only: false,
            } => (Change::Revoke { root, id }, &empty),
            Self::Revoke {
                root,
                id,
                approved_only: true,
            } => (Change::RevokeApproved { root, id }, &empty),
        };
        approval::plan_change(records, change, at).map_err(|_| StoreError::LegacyOrderingRequired)
    }
}
impl ApprovalStore {
    pub fn new(directory: PathBuf, pool: OperationPool) -> Self {
        Self {
            directory,
            pool,
            writer: WriterGate::new(),
            timeout: Duration::from_secs(2),
            lock_options: LockOptions::default(),
        }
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
    pub fn load(&self) -> Result<Operation<ApprovalSet>> {
        let path = self.file_path();
        self.pool.start(self.timeout, move |ctx| {
            Ok(as_set(snapshot(disk_read(
                ctx,
                &path,
                approval::FILE_BYTES,
            )?)))
        })
    }
    pub fn signature(&self) -> Result<Operation<Signature>> {
        let path = self.file_path();
        self.pool
            .start(self.timeout, move |ctx| super::signature(ctx, &path))
    }
    /// The host supplies its UTC timestamp captured at the user decision, before
    /// waiting for the lock. Stored legacy timestamps remain supported on read.
    pub fn decide_approved(
        &self,
        root: String,
        entry: ValidatedEntry,
        digest: Digest,
        at: Utf16String,
    ) -> StoreResult<WriteOperation> {
        self.mutate(Mutation::Approve {
            root,
            entry: Box::new(entry),
            digest,
            at,
        })
    }
    pub fn decide_denied(
        &self,
        root: String,
        id: String,
        digest: Digest,
        at: Utf16String,
    ) -> StoreResult<WriteOperation> {
        self.mutate(Mutation::Deny {
            root,
            id,
            digest,
            at,
        })
    }
    pub fn revoke(&self, root: String, id: String) -> StoreResult<WriteOperation> {
        self.mutate(Mutation::Revoke {
            root,
            id,
            approved_only: false,
        })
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
        approval::FILE_BYTES,
    )?);
    let corrupt = matches!(current, Snapshot::Corrupt(_));
    let records = match current {
        Snapshot::Loaded(records) => records,
        Snapshot::Missing | Snapshot::Corrupt(_) => Vec::new(),
        Snapshot::Future => return Err(StoreError::ApprovalFuture),
        Snapshot::Unreadable(_) => return Err(StoreError::ApprovalUnreadable),
    };
    let after = mutation.plan(&records)?;
    if matches!(mutation, Mutation::Revoke { .. }) && !corrupt && after == records {
        lease.release()?;
        return Ok(WriteReport { changed: false });
    }
    let bytes = approval::records_json(&after);
    if bytes.len() > approval::FILE_BYTES {
        return Err(StoreError::TooLarge);
    }
    if !matches!(
        approval::parse_approval_json(&bytes, PathFlavor::Posix),
        Read::Loaded(_)
    ) {
        return Err(StoreError::InvalidInput);
    }
    lease.verify(context)?;
    PreparedWrite::prepare(context, &parent, Path::new(FILE_NAME), bytes.as_bytes())?
        .commit(context, Some(&lease))?;
    lease.release()?;
    Ok(WriteReport { changed: true })
}
