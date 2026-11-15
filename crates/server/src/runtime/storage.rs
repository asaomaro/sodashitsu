use super::{Error, Result, lifecycle::Clients};
use crate::auth::{self, AuthData, AuthStorage, StorageFuture};
use sodashitsu_domain::SessionDocument;
use sodashitsu_persist::{
    Kind,
    atomic::PreparedWrite,
    file::{self, BoundedFile, Identity, ParentDir, ReadPolicy},
    operation::{Context, Operation, OperationPool, Outcome, WriterGate},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const IO_TIMEOUT: Duration = Duration::from_secs(5);
struct ServerLease {
    directory: PathBuf,
    identity: Identity,
    #[cfg(target_os = "linux")]
    lock: nix::fcntl::Flock<std::fs::File>,
}
#[cfg(test)]
struct PausedSave {
    entered: tokio::sync::oneshot::Sender<()>,
    release: std::sync::mpsc::Receiver<()>,
}
impl ServerLease {
    #[cfg(target_os = "linux")]
    fn acquire(ctx: &Context, path: &Path) -> Result<Self> {
        use nix::fcntl::{Flock, FlockArg, OFlag};
        use std::{
            fs::OpenOptions,
            os::unix::fs::{MetadataExt, OpenOptionsExt},
        };
        match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(Error::InvalidState),
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return Err(Error::Persistence),
        }
        let parent = ParentDir::create_private(ctx, path).map_err(|_| Error::Persistence)?;
        let directory = parent.path().to_owned();
        let meta = file::metadata(ctx, &directory).map_err(|_| Error::Persistence)?;
        if meta.mode & 0o077 != 0 {
            return Err(Error::InvalidState);
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags((OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC).bits())
            .open(directory.join("server.lock"))
            .map_err(|_| Error::Persistence)?;
        let lock_meta = lock.metadata().map_err(|_| Error::Persistence)?;
        if !lock_meta.is_file()
            || lock_meta.uid() != meta.uid
            || lock_meta.mode() & 0o077 != 0
            || lock_meta.nlink() != 1
        {
            return Err(Error::InvalidState);
        }
        let lock = Flock::lock(lock, FlockArg::LockExclusiveNonblock).map_err(|(_, e)| {
            if e == nix::errno::Errno::EWOULDBLOCK {
                Error::StateInUse
            } else {
                Error::Persistence
            }
        })?;
        parent.verify_current(ctx).map_err(|_| Error::Persistence)?;
        let lease = Self {
            directory,
            identity: parent.identity(),
            lock,
        };
        lease.parent(ctx)?;
        Ok(lease)
    }
    #[cfg(not(target_os = "linux"))]
    fn acquire(_: &Context, _: &Path) -> Result<Self> {
        Err(Error::Unsupported)
    }
    fn parent<'a>(&self, ctx: &'a Context) -> Result<ParentDir<'a>> {
        let parent = ParentDir::open(ctx, &self.directory).map_err(|_| Error::Persistence)?;
        let meta = file::metadata(ctx, parent.path()).map_err(|_| Error::Persistence)?;
        if parent.identity() != self.identity || meta.mode & 0o077 != 0 {
            return Err(Error::InvalidState);
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::MetadataExt;
            let held = self.lock.metadata().map_err(|_| Error::Persistence)?;
            let current = std::fs::symlink_metadata(self.directory.join("server.lock"))
                .map_err(|_| Error::Persistence)?;
            if !current.is_file()
                || current.dev() != held.dev()
                || current.ino() != held.ino()
                || current.nlink() != 1
                || current.mode() & 0o077 != 0
            {
                return Err(Error::InvalidState);
            }
        }
        Ok(parent)
    }
}
async fn settle<T>(operation: Operation<Result<T>>) -> Result<T> {
    match operation.wait().await {
        Outcome::Finished(result) => result.map_err(|_| Error::Persistence)?,
        Outcome::CommitInProgress(pending) => {
            pending.wait().await.map_err(|_| Error::Persistence)?
        }
        Outcome::Cancelled(monitor) | Outcome::TimedOut(monitor) => {
            monitor.settled().await;
            Err(Error::Persistence)
        }
    }
}
#[derive(Clone)]
pub(super) struct StateFiles {
    lease: Arc<ServerLease>,
    pub pool: OperationPool,
    writer: WriterGate,
    clients: Arc<Clients>,
    #[cfg(test)]
    pause: Arc<std::sync::Mutex<Option<PausedSave>>>,
}
impl StateFiles {
    pub async fn open(
        path: PathBuf,
        clients: Arc<Clients>,
    ) -> Result<(Arc<Self>, Option<SessionDocument>)> {
        let pool = OperationPool::with_limit(2).map_err(|_| Error::Internal)?;
        let op = pool
            .start(IO_TIMEOUT, move |ctx| Ok(ServerLease::acquire(ctx, &path)))
            .map_err(|_| Error::Persistence)?;
        let lease = Arc::new(settle(op).await?);
        let files = Arc::new(Self {
            lease,
            pool,
            writer: WriterGate::new(),
            clients,
            #[cfg(test)]
            pause: Arc::new(std::sync::Mutex::new(None)),
        });
        let document = files
            .work(false, |ctx, files| {
                files.read_auth(ctx)?;
                files
                    .read(ctx, "session.json", sodashitsu_domain::MAX_DOCUMENT_BYTES)?
                    .map(|bytes| SessionDocument::parse(&bytes).map_err(|_| Error::InvalidState))
                    .transpose()
            })
            .await?;
        Ok((files, document))
    }
    #[cfg(test)]
    pub(super) fn pause_next_auth_save(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, receiver) = tokio::sync::oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel();
        assert!(
            self.pause
                .lock()
                .unwrap()
                .replace(PausedSave {
                    entered,
                    release: blocked
                })
                .is_none()
        );
        (receiver, release)
    }
    #[cfg(test)]
    fn paused_save(&self, ctx: &Context) -> Result<()> {
        let gate = self.pause.lock().unwrap().take();
        if let Some(gate) = gate {
            let _ = gate.entered.send(());
            let _ = gate.release.recv();
            ctx.ensure_live().map_err(|_| Error::Persistence)?;
        }
        Ok(())
    }
    async fn work<T: Send + 'static>(
        &self,
        writing: bool,
        work: impl FnOnce(&Context, &Self) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let owned = self.clone();
        let job = move |ctx: &Context| Ok(work(ctx, &owned));
        let operation = if writing {
            self.writer.start(&self.pool, IO_TIMEOUT, job)
        } else {
            self.pool.start(IO_TIMEOUT, job)
        };
        let result = match operation {
            Ok(op) => settle(op).await,
            Err(_) => Err(Error::Persistence),
        };
        if result.is_err() {
            self.clients.fault();
        }
        result
    }
    fn read(&self, ctx: &Context, name: &str, maximum: usize) -> Result<Option<Vec<u8>>> {
        let parent = self.lease.parent(ctx)?;
        let policy = ReadPolicy {
            max_bytes: maximum,
            expected_uid: Some(file::current_uid().map_err(|_| Error::Unsupported)?),
            forbidden_mode: 0o077,
        };
        match BoundedFile::open_at(ctx, &parent, Path::new(name), policy) {
            Ok(file) => file.read(ctx).map(Some).map_err(|_| Error::Persistence),
            Err(e) if e.kind == Kind::Io(std::io::ErrorKind::NotFound) => Ok(None),
            Err(_) => Err(Error::InvalidState),
        }
    }
    fn read_auth(&self, ctx: &Context) -> Result<Option<AuthData>> {
        self.read(ctx, "auth.json", auth::MAX_AUTH_DATA_BYTES)?
            .map(|bytes| AuthData::parse(&bytes).map_err(|_| Error::InvalidState))
            .transpose()
    }
    fn replace(&self, ctx: &Context, name: &str, bytes: &[u8]) -> Result<()> {
        let parent = self.lease.parent(ctx)?;
        let write = PreparedWrite::prepare(ctx, &parent, Path::new(name), bytes)
            .map_err(|_| Error::Persistence)?;
        let report = write.commit(ctx, None).map_err(|_| Error::Persistence)?;
        if !report.replaced || report.cleanup_incomplete {
            return Err(Error::Persistence);
        }
        Ok(())
    }
    pub async fn initialize_domain(
        &self,
        existing: Option<SessionDocument>,
    ) -> Result<Arc<SessionDocument>> {
        if let Some(doc) = existing {
            return Ok(Arc::new(doc));
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::Internal)?
            .as_millis()
            .try_into()
            .map_err(|_| Error::Internal)?;
        let doc = SessionDocument::empty(now);
        let bytes = doc.to_json().map_err(|_| Error::InvalidState)?;
        self.work(true, move |ctx, files| {
            // The process lease owns creation; never replace an unexpected new file.
            if files
                .read(ctx, "session.json", sodashitsu_domain::MAX_DOCUMENT_BYTES)?
                .is_some()
            {
                return Err(Error::InvalidState);
            }
            files.replace(ctx, "session.json", &bytes)
        })
        .await?;
        Ok(Arc::new(doc))
    }
}
impl AuthStorage for StateFiles {
    fn load(&self) -> StorageFuture<'_, Option<AuthData>> {
        Box::pin(async move {
            self.work(false, |ctx, files| files.read_auth(ctx))
                .await
                .map_err(|_| auth::Error::Storage)
        })
    }
    fn save(&self, data: AuthData) -> StorageFuture<'_, ()> {
        Box::pin(async move {
            let bytes = data.to_json()?;
            self.work(true, move |ctx, files| {
                #[cfg(test)]
                files.paused_save(ctx)?;
                files.read_auth(ctx)?;
                files.replace(ctx, "auth.json", &bytes)
            })
            .await
            .map_err(|_| auth::Error::Storage)
        })
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    #[tokio::test]
    async fn cancelled_io_keeps_process_lease_until_worker_settles() {
        let path = std::env::temp_dir().join(format!(
            "soda-lease-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let (files, _) = StateFiles::open(path.clone(), Clients::new())
            .await
            .unwrap();
        let pool = files.pool.clone();
        let (entered, started) = tokio::sync::oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel::<()>();
        let owned = files.clone();
        let task = tokio::spawn(async move {
            owned
                .work(false, move |ctx, _| {
                    let _ = entered.send(());
                    let _ = blocked.recv();
                    ctx.ensure_live().map_err(|_| Error::Persistence)?;
                    Ok(())
                })
                .await
        });
        tokio::time::timeout(Duration::from_secs(3), started)
            .await
            .unwrap()
            .unwrap();
        task.abort();
        let _ = task.await;
        drop(files);
        assert!(matches!(
            StateFiles::open(path.clone(), Clients::new()).await,
            Err(Error::StateInUse)
        ));
        drop(release);
        tokio::time::timeout(Duration::from_secs(3), async {
            while pool.in_flight() != 0 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        let (replacement, _) = StateFiles::open(path.clone(), Clients::new())
            .await
            .unwrap();
        drop(replacement);
        std::fs::remove_dir_all(path).unwrap();
    }
}
