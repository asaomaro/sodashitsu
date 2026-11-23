use super::super::{Error, Result, storage::StateFiles};
use serde::{Deserialize, Serialize};
use sodashitsu_persist::{
    Kind,
    atomic::PreparedWrite,
    file::{self, BoundedFile, DirectoryPolicy, FileType, Identity, ParentDir, ReadPolicy},
    operation::{Context, OperationPool, Outcome},
};
use sodashitsu_protocol::json::{self, Limits};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::net::{UnixListener, UnixStream};
use uuid::Uuid;
const NAME: &str = "bridge.json";
const MAX_BYTES: usize = 4096;
const TIMEOUT: Duration = Duration::from_secs(5);
fn limits() -> Limits {
    Limits {
        input_bytes: MAX_BYTES,
        output_bytes: MAX_BYTES,
        max_depth: 3,
        max_nodes: 16,
    }
}
fn uuid(value: &str) -> Result<Uuid> {
    let id = Uuid::parse_str(value).map_err(|_| Error::InvalidState)?;
    if id.is_nil() || id.to_string() != value {
        return Err(Error::InvalidState);
    }
    Ok(id)
}
#[derive(Clone, Serialize)]
pub(super) struct Record {
    version: u8,
    server_instance_id: Uuid,
    address: String,
}
impl Record {
    pub(super) fn new(instance: Uuid) -> Result<Self> {
        if instance.is_nil() {
            return Err(Error::InvalidState);
        }
        Ok(Self {
            version: 1,
            server_instance_id: instance,
            address: format!("soda-bridge-{instance}"),
        })
    }
    fn parse(bytes: &[u8]) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            version: u8,
            server_instance_id: String,
            address: String,
        }
        let raw: Raw =
            serde_json::from_value(json::parse(bytes, limits()).map_err(|_| Error::InvalidState)?)
                .map_err(|_| Error::InvalidState)?;
        let record = Self::new(uuid(&raw.server_instance_id)?)?;
        if raw.version != 1 || raw.address != record.address {
            return Err(Error::InvalidState);
        }
        Ok(record)
    }
    fn encode(&self) -> Result<Vec<u8>> {
        Ok(json::encode(
            &serde_json::to_value(self).map_err(|_| Error::Internal)?,
            limits(),
        )
        .map_err(|_| Error::InvalidState)?
        .into_bytes())
    }
    pub(super) fn instance(&self) -> Uuid {
        self.server_instance_id
    }
    pub(super) fn socket_address(&self) -> Result<tokio::net::unix::SocketAddr> {
        use std::os::linux::net::SocketAddrExt;
        std::os::unix::net::SocketAddr::from_abstract_name(self.address.as_bytes())
            .map(Into::into)
            .map_err(|_| Error::Bind)
    }
}
#[derive(Clone)]
pub(super) struct RootSnapshot {
    pub(super) path: PathBuf,
    pub(super) identity: Identity,
    pub(super) uid: u32,
}
fn root_snapshot(ctx: &Context, parent: &ParentDir<'_>) -> Result<RootSnapshot> {
    let metadata = parent.metadata(ctx).map_err(|_| Error::InvalidState)?;
    let uid = file::current_uid().map_err(|_| Error::Unsupported)?;
    if metadata.uid != uid || metadata.mode & 0o077 != 0 {
        return Err(Error::InvalidState);
    }
    parent
        .verify_current(ctx)
        .map_err(|_| Error::InvalidState)?;
    Ok(RootSnapshot {
        path: parent.path().to_owned(),
        identity: parent.identity(),
        uid,
    })
}
fn read(ctx: &Context, parent: &ParentDir<'_>, uid: u32) -> Result<Option<(Record, Identity)>> {
    let policy = ReadPolicy {
        max_bytes: MAX_BYTES,
        expected_uid: Some(uid),
        forbidden_mode: 0o077,
    };
    let file = match BoundedFile::open_at(ctx, parent, Path::new(NAME), policy) {
        Ok(file) => file,
        Err(e) if e.kind == Kind::Io(std::io::ErrorKind::NotFound) => return Ok(None),
        Err(_) => return Err(Error::InvalidState),
    };
    let metadata = file.metadata();
    if metadata.links != 1 {
        return Err(Error::InvalidState);
    }
    let bytes = file.read_stable(ctx).map_err(|_| Error::InvalidState)?;
    parent
        .verify_current(ctx)
        .map_err(|_| Error::InvalidState)?;
    Ok(Some((Record::parse(&bytes)?, metadata.identity)))
}
async fn work<T: Send + 'static>(
    pool: &OperationPool,
    job: impl FnOnce(&Context) -> Result<T> + Send + 'static,
) -> Result<T> {
    let op = pool
        .start(TIMEOUT, move |ctx| Ok(job(ctx)))
        .map_err(|_| Error::Busy)?;
    let monitor = op.cancellation();
    let result = match op.wait().await {
        Outcome::Finished(result) => result.map_err(|_| Error::Persistence).and_then(|r| r),
        Outcome::CommitInProgress(pending) => pending
            .wait()
            .await
            .map_err(|_| Error::Persistence)
            .and_then(|r| r),
        Outcome::Cancelled(_) | Outcome::TimedOut(_) => Err(Error::OutcomeUnknown),
    };
    if monitor.settled().await.cleanup_incomplete {
        return Err(Error::ShutdownIncomplete);
    }
    result
}
pub(super) struct Published {
    record: Record,
    identity: Identity,
    root: RootSnapshot,
    files: Arc<StateFiles>,
    #[cfg(test)]
    check_pause: Arc<
        std::sync::Mutex<
            Option<(
                tokio::sync::oneshot::Sender<()>,
                std::sync::mpsc::Receiver<()>,
            )>,
        >,
    >,
}
// Drop the held StateFiles lease before returning its monitor permit.
struct NamespaceCheck {
    files: Arc<StateFiles>,
    _permit: tokio::sync::OwnedSemaphorePermit,
}
impl Published {
    pub(super) fn record(&self) -> &Record {
        &self.record
    }
    pub(super) async fn current_root(&self) -> Result<RootSnapshot> {
        let files = self.files.clone();
        let permit = files.reserve_namespace_check()?;
        let owner = NamespaceCheck {
            files,
            _permit: permit,
        };
        let expected = self.root.clone();
        #[cfg(test)]
        let pause = self.check_pause.clone();
        // The accepted validation and its namespace invalidation belong to the
        // host, even if a bootstrap deadline/caller drops this waiting future.
        tokio::spawn(async move {
            let owner = owner; // Capture the whole lease/permit guard, not only its files field.
            let owned = owner.files.clone();
            let result = work(&owner.files.pool, move |ctx| {
                #[cfg(test)]
                {
                    let pause = pause.lock().unwrap().take();
                    if let Some((entered, release)) = pause {
                        let _ = entered.send(());
                        release.recv_timeout(Duration::from_secs(4)).unwrap();
                    }
                }
                let parent = owned.checked_parent(ctx)?;
                let root = root_snapshot(ctx, &parent)?;
                if root.identity != expected.identity || root.uid != expected.uid {
                    return Err(Error::InvalidState);
                }
                Ok(root)
            })
            .await;
            if matches!(
                result,
                Err(Error::InvalidState | Error::Persistence | Error::ShutdownIncomplete)
            ) {
                owner.files.invalidate_namespace();
            }
            result
        })
        .await
        .map_err(|_| Error::ShutdownIncomplete)?
    }
    /// Host calls only after listener/physical/virtual streams have actually joined.
    pub(super) async fn cleanup(&self) -> Result<()> {
        let files = self.files.clone();
        let record = self.record.clone();
        let expected = self.identity;
        let root = self.root.clone();
        work(&self.files.pool, move |ctx| {
            let parent = files.checked_parent(ctx)?;
            let actual = root_snapshot(ctx, &parent)?;
            if actual.identity != root.identity || actual.uid != root.uid {
                return Err(Error::InvalidState);
            }
            let Some((current, identity)) = read(ctx, &parent, actual.uid)? else {
                return Err(Error::InvalidState);
            };
            if identity != expected || current.instance() != record.instance() {
                return Err(Error::InvalidState);
            }
            parent
                .cleanup_private_file(ctx, Path::new(NAME), expected)
                .map_err(|_| Error::Persistence)
        })
        .await
    }
}
pub(super) async fn bind(
    files: Arc<StateFiles>,
    instance: Uuid,
) -> Result<(UnixListener, Published)> {
    let record = Record::new(instance)?;
    let listener = UnixListener::bind_addr(&record.socket_address()?).map_err(|_| Error::Bind)?;
    let owned = files.clone();
    let published = record.clone();
    let (root, identity) = work(&files.pool, move |ctx| {
        let parent = owned.checked_parent(ctx)?;
        let root = root_snapshot(ctx, &parent)?;
        // Existing native records are stale only under the actual held server lock.
        read(ctx, &parent, root.uid)?;
        let write = PreparedWrite::prepare(ctx, &parent, Path::new(NAME), &published.encode()?)
            .map_err(|_| Error::Persistence)?;
        let report = write.commit(ctx, None).map_err(|_| Error::Persistence)?;
        if !report.replaced || report.cleanup_incomplete {
            return Err(Error::Persistence);
        }
        let Some((current, identity)) = read(ctx, &parent, root.uid)? else {
            return Err(Error::InvalidState);
        };
        if current.instance() != published.instance() {
            return Err(Error::InvalidState);
        }
        Ok((root, identity))
    })
    .await?;
    Ok((
        listener,
        Published {
            record,
            identity,
            root,
            files,
            #[cfg(test)]
            check_pause: Arc::new(std::sync::Mutex::new(None)),
        },
    ))
}
pub(super) struct Located {
    pub(super) record: Record,
    pub(super) root: RootSnapshot,
    pool: OperationPool,
}
impl Located {
    pub(super) async fn read(path: PathBuf) -> Result<Self> {
        let pool = OperationPool::with_limit(1).map_err(|_| Error::Internal)?;
        let (record, root) = work(&pool, move |ctx| {
            let metadata = file::metadata(ctx, &path).map_err(|error| match error.kind {
                Kind::Io(std::io::ErrorKind::NotFound) => Error::Unavailable,
                _ => Error::InvalidState,
            })?;
            if metadata.file_type != FileType::Directory {
                return Err(Error::InvalidState);
            }
            let parent = ParentDir::open_with_policy(
                ctx,
                &path,
                DirectoryPolicy {
                    expected_uid: Some(file::current_uid().map_err(|_| Error::Unsupported)?),
                    forbidden_mode: 0o077,
                },
            )
            .map_err(|_| Error::InvalidState)?;
            let root = root_snapshot(ctx, &parent)?;
            let Some((record, _)) = read(ctx, &parent, root.uid)? else {
                return Err(Error::Unavailable);
            };
            Ok((record, root))
        })
        .await?;
        Ok(Self { record, root, pool })
    }
    pub(super) async fn connect(&self) -> Result<UnixStream> {
        let stream = tokio::time::timeout(
            TIMEOUT,
            UnixStream::connect_addr(&self.record.socket_address()?),
        )
        .await
        .map_err(|_| Error::Unavailable)?
        .map_err(|_| Error::Unavailable)?;
        let uid = stream.peer_cred().map_err(|_| Error::Unauthorized)?.uid();
        if uid != self.root.uid || uid != file::current_uid().map_err(|_| Error::Unsupported)? {
            return Err(Error::Unauthorized);
        }
        self.verify_current().await?;
        Ok(stream)
    }

    pub(super) async fn verify_current(&self) -> Result<()> {
        // Keep the root/record check current after connect and before private Attach.
        let root = self.root.clone();
        let instance = self.record.instance();
        work(&self.pool, move |ctx| {
            let parent = ParentDir::open_with_policy(
                ctx,
                &root.path,
                DirectoryPolicy {
                    expected_uid: Some(root.uid),
                    forbidden_mode: 0o077,
                },
            )
            .map_err(|_| Error::InvalidState)?;
            if parent.identity() != root.identity {
                return Err(Error::InvalidState);
            }
            let Some((record, _)) = read(ctx, &parent, root.uid)? else {
                return Err(Error::Unavailable);
            };
            if record.instance() != instance {
                return Err(Error::InvalidState);
            }
            Ok(())
        })
        .await
    }
}

#[cfg(test)]
mod tests;
