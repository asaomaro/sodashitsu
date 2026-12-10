//! Durable, revision-checked summary preferences shared by all connections.
use super::record::Settings;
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
use sodashitsu_protocol::agent_summary::{SavedSettings, SetSettings, SettingsSnapshot};
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;
const FILE: &str = "summary-settings.json";
const MAX: usize = 8192;
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema_version: u8,
    revision: Uuid,
    #[serde(deserialize_with = "required_settings")]
    settings: Option<SavedSettings>,
}
fn required_settings<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<SavedSettings>, D::Error> {
    let mut value = Option::<serde_json::Value>::deserialize(deserializer)?;
    if let Some(serde_json::Value::Object(fields)) = &mut value {
        fields
            .entry("auto_update")
            .or_insert(serde_json::Value::Bool(false));
    }
    value
        .map(serde_json::from_value)
        .transpose()
        .map_err(serde::de::Error::custom)
}
#[derive(Clone, PartialEq, Eq)]
struct Disk {
    document: Document,
    metadata: Metadata,
}
fn valid(value: &SavedSettings) -> bool {
    Settings::from_saved(value)
        .is_ok_and(|v| v.valid() && v.model == value.model && v.effort == value.effort)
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
            max_depth: 6,
            max_nodes: 32,
        },
    )
    .map_err(|_| invalid())?;
    let document: Document = serde_json::from_value(value).map_err(|_| invalid())?;
    if document.schema_version != 1
        || document.revision.is_nil()
        || document
            .settings
            .as_ref()
            .is_some_and(|value| !valid(value))
    {
        return Err(invalid());
    }
    Ok(Some(Disk { document, metadata }))
}
fn snapshot(disk: &Option<Disk>) -> SettingsSnapshot {
    match disk {
        Some(d) => SettingsSnapshot {
            revision: Some(d.document.revision),
            settings: d.document.settings.clone(),
        },
        None => SettingsSnapshot {
            revision: None,
            settings: None,
        },
    }
}
struct Job {
    grant: ConnectionGrant,
    change: SetSettings,
    reply: oneshot::Sender<Result<SettingsSnapshot>>,
}
#[derive(Clone)]
pub(in crate::runtime) struct SummarySettingsStore {
    send: mpsc::Sender<Job>,
    latest: watch::Sender<SettingsSnapshot>,
    clients: Arc<Clients>,
    available: watch::Sender<bool>,
}
impl SummarySettingsStore {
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
                let result = Self::execute(
                    files.clone(),
                    &published,
                    &mut disk,
                    job.grant,
                    job.change,
                    &worker_available,
                )
                .await;
                let _ = job.reply.send(result);
                if !*worker_available.borrow() {
                    break;
                }
            }
        });
        Ok(Self {
            send,
            latest,
            clients,
            available,
        })
    }
    pub fn get(&self, grant: &ConnectionGrant) -> Result<SettingsSnapshot> {
        self.check_kind(grant)?;
        grant.publish(|| self.while_available(|| Ok(self.latest.borrow().clone())))?
    }
    pub fn subscribe(&self, grant: &ConnectionGrant) -> Result<watch::Receiver<SettingsSnapshot>> {
        self.check_kind(grant)?;
        grant.publish(|| self.while_available(|| Ok(self.latest.subscribe())))?
    }
    /// Internal completion jobs read the latest opted-in revision without
    /// manufacturing a browser session; publication still checks that revision.
    pub(in crate::runtime) fn auto_snapshot(&self) -> Result<SettingsSnapshot> {
        self.while_available(|| Ok(self.latest.borrow().clone()))
    }
    // Used inside the caller's authorization and notice gates. Keep both
    // watches stable through the synchronous publication.
    pub(in crate::runtime) fn publish_revision<T>(
        &self,
        revision: Option<Uuid>,
        effect: impl FnOnce() -> T,
    ) -> Result<T> {
        self.while_available(|| {
            let current = self.latest.borrow();
            if current.revision != revision {
                return Err(Error::Conflict);
            }
            Ok(effect())
        })
    }

    pub(in crate::runtime) async fn revision_ended(&self, revision: Uuid) {
        let mut available = self.available.subscribe();
        let mut latest = self.latest.subscribe();
        loop {
            if !*available.borrow_and_update()
                || latest.borrow_and_update().revision != Some(revision)
            {
                return;
            }
            tokio::select! {
                changed = available.changed() => {
                    if changed.is_err() { return; }
                }
                changed = latest.changed() => {
                    if changed.is_err() { return; }
                }
            }
        }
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
        change: SetSettings,
    ) -> Result<oneshot::Receiver<Result<SettingsSnapshot>>> {
        self.check_kind(&grant)?;
        grant.check()?;
        if change.settings.as_ref().is_some_and(|value| !valid(value))
            || change.expected_revision.is_some_and(|v| v.is_nil())
        {
            return Err(Error::InvalidState);
        }
        let (reply, receive) = oneshot::channel();
        self.while_available(|| {
            self.send
                .try_send(Job {
                    grant,
                    change,
                    reply,
                })
                .map_err(|e| match e {
                    mpsc::error::TrySendError::Full(_) => Error::Busy,
                    mpsc::error::TrySendError::Closed(_) => Error::Closed,
                })
        })?;
        Ok(receive)
    }
    async fn execute(
        files: Arc<StateFiles>,
        latest: &watch::Sender<SettingsSnapshot>,
        disk: &mut Option<Disk>,
        grant: ConnectionGrant,
        change: SetSettings,
        available: &watch::Sender<bool>,
    ) -> Result<SettingsSnapshot> {
        grant.check()?;
        if snapshot(disk).revision != change.expected_revision {
            return Err(Error::Conflict);
        }
        let unchanged = disk
            .as_ref()
            .is_some_and(|d| d.document.settings == change.settings);
        let revision = if unchanged {
            change.expected_revision.expect("existing settings")
        } else {
            Uuid::new_v4()
        };
        let document = Document {
            schema_version: 1,
            revision,
            settings: change.settings,
        };
        let bytes = serde_json::to_vec(&document).map_err(|_| Error::Internal)?;
        if bytes.len() > MAX {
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

    #[test]
    fn only_current_disk_missing_auto_update_defaults_false() {
        let base = serde_json::json!({"schema_version":1,"revision":Uuid::from_u128(1),"settings":{"kind":"claude","model":"","effort":"","notification_summary":true}});
        let decoded: Document = serde_json::from_value(base.clone()).unwrap();
        assert!(!decoded.settings.unwrap().auto_update);
        let mut invalid = base.clone();
        invalid["settings"]["auto_update"] = serde_json::json!("false");
        assert!(serde_json::from_value::<Document>(invalid).is_err());
        let mut unknown = base;
        unknown["settings"]["extra"] = serde_json::json!(true);
        assert!(serde_json::from_value::<Document>(unknown).is_err());
    }

    #[tokio::test]
    async fn only_a_confirmed_available_revision_can_publish() {
        let (send, _requests) = mpsc::channel(1);
        let revision = Uuid::new_v4();
        let replacement = Uuid::new_v4();
        let settings = |revision| SettingsSnapshot {
            revision: Some(revision),
            settings: Some(SavedSettings {
                kind: "claude".into(),
                model: String::new(),
                effort: String::new(),
                notification_summary: true,
                auto_update: false,
            }),
        };
        let (latest, _) = watch::channel(settings(revision));
        let (available, _) = watch::channel(true);
        let store = SummarySettingsStore {
            send,
            latest,
            clients: Clients::new(),
            available,
        };

        assert_eq!(store.publish_revision(Some(revision), || 42).unwrap(), 42);
        let first = store.revision_ended(revision);
        tokio::pin!(first);
        tokio::select! { biased;
            () = &mut first => panic!("current revision ended"),
            () = async {} => {},
        }
        store.latest.send_replace(settings(replacement));
        tokio::time::timeout(Duration::from_secs(1), first)
            .await
            .unwrap();
        assert!(matches!(
            store.publish_revision(Some(revision), || panic!("stale revision published")),
            Err(Error::Conflict)
        ));

        let second = store.revision_ended(replacement);
        tokio::pin!(second);
        tokio::select! { biased;
            () = &mut second => panic!("available revision ended"),
            () = async {} => {},
        }
        store.available.send_replace(false);
        tokio::time::timeout(Duration::from_secs(1), second)
            .await
            .unwrap();
        assert!(matches!(
            store.publish_revision(Some(replacement), || panic!(
                "unavailable settings published"
            )),
            Err(Error::Unavailable)
        ));
    }

    #[test]
    fn saved_values_must_be_valid_and_canonical() {
        let mut value = SavedSettings {
            kind: "codex".into(),
            model: "gpt-6".into(),
            effort: "high".into(),
            notification_summary: true,
            auto_update: false,
        };
        assert!(valid(&value));
        value.model = "GPT-6".into();
        assert!(!valid(&value));
        value.model = "gpt-6".into();
        value.effort = "invalid".into();
        assert!(!valid(&value));
    }

    #[tokio::test]
    async fn clear_is_persisted_notified_and_retains_revision_for_cas() {
        use crate::{
            auth::{AuthService, Command, Reply},
            runtime::auth_command,
        };
        let directory = tempfile::tempdir().unwrap();
        let clients = Clients::new();
        let (files, _) = StateFiles::open(directory.path().to_owned(), clients.clone())
            .await
            .unwrap();
        let auth = AuthService::start(
            files.clone(),
            crate::auth::Options::default(),
            clients.clone(),
        )
        .unwrap();
        auth_command(&auth, Command::Initialize).await.unwrap();
        let Reply::TokenIssue {
            token: Some(token), ..
        } = auth_command(&auth, Command::EnsureToken).await.unwrap()
        else {
            panic!("token")
        };
        let Reply::Login {
            session_id: Some(secret),
        } = auth_command(&auth, Command::Login { token }).await.unwrap()
        else {
            panic!("login")
        };
        let lease = clients.register(&auth, secret).unwrap();
        let grant = lease.grant(&auth).unwrap();
        let store = SummarySettingsStore::load(files.clone(), clients.clone())
            .await
            .unwrap();
        assert_eq!(
            store.get(&grant).unwrap(),
            SettingsSnapshot {
                revision: None,
                settings: None
            }
        );
        let mut updates = store.subscribe(&grant).unwrap();
        let saved = store
            .change(
                grant.clone(),
                SetSettings {
                    expected_revision: None,
                    settings: Some(SavedSettings {
                        kind: "codex".into(),
                        model: "gpt-6".into(),
                        effort: "high".into(),
                        notification_summary: true,
                        auto_update: false,
                    }),
                },
            )
            .unwrap()
            .await
            .unwrap()
            .unwrap();
        updates.changed().await.unwrap();
        assert_eq!(*updates.borrow_and_update(), saved);
        let cleared = store
            .change(
                grant.clone(),
                SetSettings {
                    expected_revision: saved.revision,
                    settings: None,
                },
            )
            .unwrap()
            .await
            .unwrap()
            .unwrap();
        assert!(cleared.revision.is_some());
        assert_ne!(cleared.revision, saved.revision);
        assert!(cleared.settings.is_none());
        updates.changed().await.unwrap();
        assert_eq!(*updates.borrow_and_update(), cleared);
        let stale = store
            .change(
                grant.clone(),
                SetSettings {
                    expected_revision: saved.revision,
                    settings: None,
                },
            )
            .unwrap()
            .await
            .unwrap();
        assert!(matches!(stale, Err(Error::Conflict)));
        let reopened = SummarySettingsStore::load(files.clone(), clients.clone())
            .await
            .unwrap();
        assert_eq!(reopened.get(&grant).unwrap(), cleared);
        let unchanged = reopened
            .change(
                grant.clone(),
                SetSettings {
                    expected_revision: cleared.revision,
                    settings: None,
                },
            )
            .unwrap()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(unchanged, cleared);
        let bytes = std::fs::read(directory.path().join(FILE)).unwrap();
        let stored: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(stored["settings"], serde_json::Value::Null);
        assert!(
            serde_json::from_value::<Document>(
                serde_json::json!({"schema_version":1,"revision":Uuid::new_v4()})
            )
            .is_err()
        );
    }
}
