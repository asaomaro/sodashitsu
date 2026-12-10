//! Durable, revision-checked browser preferences shared by all connections.
use crate::runtime::{
    Error, Result,
    lifecycle::{Clients, ConnectionGrant},
    storage::StateFiles,
};
use serde::{Deserialize, Serialize};
use sodashitsu_persist::{
    self as persist, Kind, Stage, TargetEffect,
    atomic::{CommitMode, PreparedWrite},
    file::{self, BoundedFile, Metadata, ParentDir, ReadPolicy},
    operation::{Context, Outcome},
};
use sodashitsu_protocol::web_preferences::{Patch, Snapshot, Values};
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;
const FILE: &str = "web-preferences.json";
const MAX: usize = 256 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema_version: u8,
    revision: Uuid,
    values: Values,
}
#[derive(Clone, PartialEq)]
struct Disk {
    document: Document,
    metadata: Metadata,
}
fn invalid() -> persist::Error {
    persist::Error::new(Kind::ConditionChanged, Stage::Read)
}
fn condition() -> persist::Error {
    persist::Error::new(Kind::ConditionChanged, Stage::Commit)
}
fn parent<'a>(files: &StateFiles, ctx: &'a Context) -> persist::Result<ParentDir<'a>> {
    files
        .checked_parent(ctx)
        .map_err(|_| persist::Error::new(Kind::ParentChanged, Stage::Open))
}
fn read(ctx: &Context, parent: &ParentDir<'_>) -> persist::Result<Option<Disk>> {
    parent.verify_current(ctx)?;
    let file = match BoundedFile::open_at(
        ctx,
        parent,
        Path::new(FILE),
        ReadPolicy {
            max_bytes: MAX,
            expected_uid: Some(file::current_uid()?),
            forbidden_mode: 0o077,
        },
    ) {
        Ok(file) => file,
        Err(e) if e.kind == Kind::Io(std::io::ErrorKind::NotFound) => {
            parent.verify_current(ctx)?;
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    let metadata = file.metadata();
    let bytes = file.read_stable(ctx)?;
    parent.verify_current(ctx)?;
    if file::metadata(ctx, &parent.path().join(FILE))? != metadata {
        return Err(condition());
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let current = std::fs::symlink_metadata(parent.path().join(FILE))
            .map_err(|e| persist::Error::from_io(e, Stage::Stat))?;
        if current.nlink() != 1
            || current.dev() != metadata.identity.device
            || current.ino() != metadata.identity.inode
        {
            return Err(condition());
        }
    }
    let value = sodashitsu_protocol::json::parse(
        &bytes,
        sodashitsu_protocol::json::Limits {
            input_bytes: MAX,
            output_bytes: MAX,
            max_depth: 12,
            max_nodes: 4096,
        },
    )
    .map_err(|_| invalid())?;
    let document: Document = serde_json::from_value(value).map_err(|_| invalid())?;
    if document.schema_version != 1 || document.revision.is_nil() || !document.values.valid() {
        return Err(invalid());
    }
    Ok(Some(Disk { document, metadata }))
}
fn snapshot(disk: &Option<Disk>) -> Snapshot {
    match disk {
        Some(d) => Snapshot {
            revision: Some(d.document.revision),
            values: d.document.values.clone(),
        },
        None => Snapshot {
            revision: None,
            values: Values::default(),
        },
    }
}
struct ChangeJob {
    grant: ConnectionGrant,
    change: Patch,
    reply: oneshot::Sender<Result<Snapshot>>,
}
enum Job {
    Change(ChangeJob),
    Drain(oneshot::Sender<()>),
}
#[derive(Clone)]
pub(in crate::runtime) struct WebPreferencesStore {
    send: mpsc::Sender<Job>,
    latest: watch::Sender<Snapshot>,
    clients: Arc<Clients>,
    available: watch::Sender<bool>,
}
impl WebPreferencesStore {
    pub async fn load(files: Arc<StateFiles>, clients: Arc<Clients>) -> Result<Self> {
        let pool = files.pool.clone();
        let source = files.clone();
        let op = pool
            .start(TIMEOUT, move |ctx| read(ctx, &parent(&source, ctx)?))
            .map_err(|_| Error::Persistence)?;
        let disk = match op.wait().await {
            Outcome::Finished(r) => r.map_err(|_| Error::InvalidState)?,
            Outcome::CommitInProgress(p) => p.wait().await.map_err(|_| Error::InvalidState)?,
            Outcome::Cancelled(m) | Outcome::TimedOut(m) => {
                m.settled().await;
                return Err(Error::Persistence);
            }
        };
        let (latest, _) = watch::channel(snapshot(&disk));
        let (send, mut recv) = mpsc::channel::<Job>(8);
        let published = latest.clone();
        let (available, _) = watch::channel(true);
        let worker_available = available.clone();
        tokio::spawn(async move {
            let mut disk = disk;
            while let Some(job) = recv.recv().await {
                let job = match job {
                    Job::Change(job) => job,
                    Job::Drain(reply) => {
                        let _ = reply.send(());
                        break;
                    }
                };
                let available_now = *worker_available.borrow();
                let result = if available_now {
                    Self::execute(
                        files.clone(),
                        &published,
                        &mut disk,
                        job.grant,
                        job.change,
                        &worker_available,
                    )
                    .await
                } else {
                    Err(Error::Unavailable)
                };
                let _ = job.reply.send(result);
            }
        });
        Ok(Self {
            send,
            latest,
            clients,
            available,
        })
    }
    pub async fn shutdown(&self) -> Result<()> {
        let (reply, done) = oneshot::channel();
        self.send
            .send(Job::Drain(reply))
            .await
            .map_err(|_| Error::Closed)?;
        done.await.map_err(|_| Error::Closed)
    }
    pub fn get(&self, grant: &ConnectionGrant) -> Result<Snapshot> {
        self.check_kind(grant)?;
        grant.publish(|| self.while_available(|| Ok(self.latest.borrow().clone())))?
    }
    pub fn subscribe(&self, grant: &ConnectionGrant) -> Result<watch::Receiver<Snapshot>> {
        self.check_kind(grant)?;
        grant.publish(|| self.while_available(|| Ok(self.latest.subscribe())))?
    }
    fn check_kind(&self, grant: &ConnectionGrant) -> Result<()> {
        if !grant.is_normal_for(&self.clients) {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }

    fn while_available<T>(&self, effect: impl FnOnce() -> Result<T>) -> Result<T> {
        let available = self.available.borrow();
        if !*available {
            return Err(Error::Unavailable);
        }
        effect()
    }
    pub fn change(
        &self,
        grant: ConnectionGrant,
        change: Patch,
    ) -> Result<oneshot::Receiver<Result<Snapshot>>> {
        self.check_kind(&grant)?;
        grant.check()?;
        if !change.valid() || change.expected_revision.is_some_and(|v| v.is_nil()) {
            return Err(Error::InvalidState);
        }
        let (reply, receive) = oneshot::channel();
        self.while_available(|| {
            self.send
                .try_send(Job::Change(ChangeJob {
                    grant,
                    change,
                    reply,
                }))
                .map_err(|e| match e {
                    mpsc::error::TrySendError::Full(_) => Error::Busy,
                    mpsc::error::TrySendError::Closed(_) => Error::Closed,
                })
        })?;
        Ok(receive)
    }
    async fn execute(
        files: Arc<StateFiles>,
        latest: &watch::Sender<Snapshot>,
        disk: &mut Option<Disk>,
        grant: ConnectionGrant,
        change: Patch,
        available: &watch::Sender<bool>,
    ) -> Result<Snapshot> {
        grant.check()?;
        if snapshot(disk).revision != change.expected_revision {
            return Err(Error::Conflict);
        }
        let values = change
            .apply(&snapshot(disk).values)
            .ok_or(Error::InvalidInput)?;
        if !values.valid() {
            return Err(Error::InvalidInput);
        }
        let unchanged = values == snapshot(disk).values;
        let document = Document {
            schema_version: 1,
            revision: Uuid::new_v4(),
            values,
        };
        let bytes = serde_json::to_vec(&document).map_err(|_| Error::Internal)?;
        if bytes.len() > MAX
            || sodashitsu_protocol::json::parse(
                &bytes,
                sodashitsu_protocol::json::Limits {
                    input_bytes: MAX,
                    output_bytes: MAX,
                    max_depth: 12,
                    max_nodes: 4096,
                },
            )
            .is_err()
        {
            return Err(Error::InvalidState);
        }
        let expected = disk.clone();
        let recovery_expected = expected.clone();
        let recovery_document = document.clone();
        let recovery_files = files.clone();
        let output = Arc::new(Mutex::new(None));
        let result = output.clone();
        let publish = latest.clone();
        let pool = files.pool.clone();
        let op = pool
            .start(TIMEOUT, move |ctx| {
                let value = (|| {
                    let parent = parent(&files, ctx)?;
                    if read(ctx, &parent)? != expected {
                        return Err(condition());
                    }
                    if unchanged {
                        grant.publish(|| ()).map_err(|_| condition())?;
                        return Ok(expected);
                    }
                    let write = PreparedWrite::prepare(ctx, &parent, Path::new(FILE), &bytes)?;
                    write.commit_with_publication(
                        ctx,
                        None,
                        if expected.is_none() {
                            CommitMode::CreateOnly
                        } else {
                            CommitMode::Replace
                        },
                        || {
                            files.checked_parent(ctx).map_err(|_| condition())?;
                            if read(ctx, &parent)? != expected {
                                return Err(condition());
                            }
                            Ok(())
                        },
                        |rename| grant.publish(rename).map_err(|_| condition())?,
                    )?;
                    let saved = read(ctx, &parent)?.ok_or_else(condition)?;
                    if saved.document != document {
                        return Err(condition());
                    }
                    publish.send_replace(snapshot(&Some(saved.clone())));
                    Ok(Some(saved))
                })();
                *result.lock().unwrap_or_else(|p| p.into_inner()) = Some(value);
                Ok(())
            })
            .map_err(|_| Error::Busy)?;
        let monitor = op.cancellation();
        match op.wait().await {
            Outcome::Finished(_) => (),
            Outcome::CommitInProgress(p) => {
                let _ = p.wait().await;
            }
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => (),
        }
        let settled = monitor.settled().await;
        let actual = output.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(Ok(saved)) = actual.as_ref() {
            *disk = saved.clone();
            if settled.cancel_cause.is_none()
                && !settled.cleanup_incomplete
                && settled.effect != TargetEffect::Unknown
            {
                return Ok(snapshot(disk));
            }
        }
        if settled.effect == TargetEffect::None {
            return match actual {
                Some(Err(e)) if e.kind == Kind::ConditionChanged => Err(Error::Conflict),
                _ => Err(Error::Persistence),
            };
        }
        // A rename may have happened. Once the original operation has settled,
        // verify either its exact candidate or the previously confirmed file.
        let pool = recovery_files.pool.clone();
        let readback = match pool.start(TIMEOUT, move |ctx| {
            read(ctx, &parent(&recovery_files, ctx)?)
        }) {
            Ok(op) => match op.wait().await {
                Outcome::Finished(r) => r.ok(),
                Outcome::CommitInProgress(p) => p.wait().await.ok(),
                Outcome::Cancelled(m) | Outcome::TimedOut(m) => {
                    m.settled().await;
                    None
                }
            },
            Err(_) => None,
        };
        match readback {
            Some(actual) if actual == recovery_expected => {
                *disk = actual;
            }
            Some(Some(actual)) if actual.document == recovery_document => {
                *disk = Some(actual);
                let verified = snapshot(disk);
                if *latest.borrow() != verified {
                    latest.send_replace(verified);
                }
            }
            _ => {
                available.send_replace(false);
            }
        }
        Err(Error::Persistence)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        auth::{Command, Reply},
        runtime::{Config, Server, auth_command},
    };
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;

    #[tokio::test]
    async fn absent_cas_publication_and_cancelled_wait() {
        let path = std::env::temp_dir().join(format!("soda-web-preferences-{}", Uuid::new_v4()));
        std::fs::create_dir(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut server = Server::start(Config {
            state_dir: path.clone(),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        })
        .await
        .unwrap();
        let token = server.take_initial_token().unwrap();
        let secret = match auth_command(&server.shared.auth, Command::Login { token })
            .await
            .unwrap()
        {
            Reply::Login {
                session_id: Some(secret),
            } => secret,
            _ => panic!("login"),
        };
        let client = server
            .shared
            .clients
            .register(&server.shared.auth, secret.clone())
            .unwrap();
        let grant = client.grant(&server.shared.auth).unwrap();
        let store = &server.shared.web_preferences;
        let mut watch = store.subscribe(&grant).unwrap();
        assert_eq!(store.get(&grant).unwrap().revision, None);
        assert!(!path.join(FILE).exists());
        let patch =
            Patch::parse(json!({"expected_revision":null,"set":{"themeAuto":false},"reset":[]}))
                .unwrap();
        let saved = store
            .change(grant.clone(), patch)
            .unwrap()
            .await
            .unwrap()
            .unwrap();
        assert!(saved.revision.is_some());
        watch.changed().await.unwrap();
        assert_eq!(*watch.borrow(), saved);
        let stale =
            Patch::parse(json!({"expected_revision":null,"set":{"themeAuto":true},"reset":[]}))
                .unwrap();
        assert!(matches!(
            store.change(grant.clone(), stale).unwrap().await.unwrap(),
            Err(Error::Conflict)
        ));
        let same = Patch::parse(
            json!({"expected_revision":saved.revision,"set":{"themeAuto":false},"reset":[]}),
        )
        .unwrap();
        let again = store
            .change(grant.clone(), same)
            .unwrap()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(again.revision, saved.revision);
        let next = Patch::parse(
            json!({"expected_revision":saved.revision,"set":{"themeAuto":true},"reset":[]}),
        )
        .unwrap();
        drop(store.change(grant.clone(), next).unwrap());
        tokio::time::timeout(Duration::from_secs(5), watch.changed())
            .await
            .unwrap()
            .unwrap();
        assert_ne!(watch.borrow().revision, saved.revision);
        auth_command(&server.shared.auth, Command::Logout { session_id: secret })
            .await
            .unwrap();
        assert!(store.get(&grant).is_err());
        drop(client);
        assert!(server.shutdown().await.unwrap().complete);
        std::fs::remove_dir_all(path).unwrap();
    }
    #[tokio::test]
    async fn corrupt_document_is_rejected_without_rewriting() {
        let path =
            std::env::temp_dir().join(format!("soda-web-preferences-corrupt-{}", Uuid::new_v4()));
        std::fs::create_dir(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let bytes = br#"{"schema_version":2,"revision":"00000000-0000-4000-8000-000000000001","values":{}}"#;
        std::fs::write(path.join(FILE), bytes).unwrap();
        std::fs::set_permissions(path.join(FILE), std::fs::Permissions::from_mode(0o600)).unwrap();
        let clients = Clients::new();
        let (files, _) = StateFiles::open(path.clone(), clients.clone())
            .await
            .unwrap();
        assert!(matches!(
            WebPreferencesStore::load(files.clone(), clients).await,
            Err(Error::InvalidState)
        ));
        assert_eq!(std::fs::read(path.join(FILE)).unwrap(), bytes);
        drop(files);
        std::fs::remove_dir_all(path).unwrap();
    }
}
