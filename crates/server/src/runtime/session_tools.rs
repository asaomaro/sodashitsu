//! Session-scoped note documents. Disk names derive only from reported sources.
use crate::runtime::{Error, Result};
use crate::runtime::{
    agents,
    lifecycle::{Clients, Status},
    panes::BindingScope,
    storage::StateFiles,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sodashitsu_persist::{
    Kind, Stage, TargetEffect,
    atomic::{CommitMode, PreparedWrite},
    operation::{Context, Outcome},
};
use sodashitsu_protocol::{
    agent_report::{ReportedEngine, SessionId},
    json::{self as wire, Limits},
    session_tools::{self, Note, NoteFields, ReportRef},
};
use std::fmt::Write;
use std::{
    path::Path,
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

const LIMITS: Limits = Limits {
    input_bytes: session_tools::DOCUMENT_BYTES,
    output_bytes: session_tools::DOCUMENT_BYTES,
    max_depth: 12,
    max_nodes: 8192,
};

#[derive(Clone)]
pub(super) struct Key {
    pub engine: ReportedEngine,
    pub session: SessionId,
}
impl Key {
    pub fn from_source(source: &ReportRef) -> Result<Self> {
        let engine = ReportedEngine::parse(&source.kind).ok_or(Error::InvalidInput)?;
        let session = engine
            .parse_session(&source.session_id)
            .ok_or(Error::InvalidInput)?;
        if source.report_revision.is_nil() {
            return Err(Error::InvalidInput);
        }
        Ok(Self { engine, session })
    }
    pub fn filename(&self) -> String {
        let mut digest = Sha256::new();
        digest.update(b"session-notes\0");
        digest.update(self.engine.as_str());
        digest.update(b"\0");
        digest.update(self.session.as_str());
        let mut name = String::from("session-notes-");
        for byte in digest.finalize() {
            write!(name, "{byte:02x}").unwrap();
        }
        name.push_str(".json");
        name
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: u8,
    kind: String,
    session_id: String,
    notes: Vec<Note>,
}

impl Document {
    fn new(key: &Key) -> Self {
        Self {
            schema: 1,
            kind: key.engine.as_str().into(),
            session_id: key.session.as_str().into(),
            notes: Vec::new(),
        }
    }
    fn valid(&self, key: &Key) -> bool {
        let mut ids = std::collections::HashSet::new();
        self.schema == 1
            && self.kind == key.engine.as_str()
            && self.session_id == key.session.as_str()
            && self.notes.len() <= session_tools::MAX_NOTES
            && self.notes.iter().all(|note| {
                !note.id.is_nil()
                    && ids.insert(note.id)
                    && (1..=session_tools::MAX_SAFE_INTEGER).contains(&note.revision)
                    && note.created_at_ms <= session_tools::MAX_SAFE_INTEGER
                    && note.updated_at_ms <= session_tools::MAX_SAFE_INTEGER
                    && note.fields.clone().normalize().as_ref() == Some(&note.fields)
                    && serde_json::to_vec(note).is_ok_and(|v| v.len() <= session_tools::NOTE_BYTES)
            })
    }
    fn parse(bytes: &[u8], key: &Key) -> Result<Self> {
        let value = wire::parse(bytes, LIMITS).map_err(|_| Error::InvalidState)?;
        let doc: Self = serde_json::from_value(value).map_err(|_| Error::InvalidState)?;
        if !doc.valid(key) {
            return Err(Error::InvalidState);
        }
        Ok(doc)
    }
    fn encode(&self, key: &Key) -> Result<String> {
        if !self.valid(key) {
            return Err(Error::InvalidState);
        }
        wire::encode(
            &serde_json::to_value(self).map_err(|_| Error::InvalidState)?,
            LIMITS,
        )
        .map_err(|_| Error::InvalidInput)
    }
    fn change(&mut self, change: Change, now: u64) -> std::result::Result<Option<Uuid>, Failure> {
        match change {
            Change::Save { fields, previous } => {
                let fields = fields.normalize().ok_or(Failure::Limit)?;
                if let Some(previous) = previous {
                    let note = self
                        .notes
                        .iter_mut()
                        .find(|n| n.id == previous.id)
                        .ok_or(Failure::Conflict)?;
                    if note.revision != previous.revision
                        || note.revision >= session_tools::MAX_SAFE_INTEGER
                    {
                        return Err(Failure::Conflict);
                    }
                    note.revision += 1;
                    note.updated_at_ms = now;
                    note.fields = fields;
                    Ok(Some(note.id))
                } else {
                    if self.notes.len() >= session_tools::MAX_NOTES {
                        return Err(Failure::Limit);
                    }
                    let id = sodashitsu_domain::new_id().map_err(|_| Failure::Unreadable)?;
                    self.notes.push(Note {
                        id,
                        revision: 1,
                        created_at_ms: now,
                        updated_at_ms: now,
                        fields,
                    });
                    Ok(Some(id))
                }
            }
            Change::Delete { previous } => {
                let index = self
                    .notes
                    .iter()
                    .position(|n| n.id == previous.id && n.revision == previous.revision)
                    .ok_or(Failure::Conflict)?;
                self.notes.remove(index);
                Ok(None)
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Previous {
    pub id: Uuid,
    pub revision: u64,
}
pub(super) enum Change {
    Save {
        fields: NoteFields,
        previous: Option<Previous>,
    },
    Delete {
        previous: Previous,
    },
}
pub(super) struct ChangeResult {
    pub notes: session_tools::Notes,
    pub saved_id: Option<Uuid>,
}
#[derive(Debug)]
pub(super) enum Failure {
    Agent(agents::Failure),
    Conflict,
    Limit,
    Unreadable,
    OutcomeUnknown,
}
impl From<agents::Failure> for Failure {
    fn from(e: agents::Failure) -> Self {
        Self::Agent(e)
    }
}

pub(super) struct Service {
    files: Arc<StateFiles>,
    clients: Arc<Clients>,
    reads: Arc<tokio::sync::Semaphore>,
    writes: Arc<tokio::sync::Semaphore>,
    #[cfg(test)]
    before_commit: Arc<std::sync::Mutex<Option<TestPause>>>,
    #[cfg(test)]
    fail_after_replace: Arc<std::sync::atomic::AtomicBool>,
}
#[cfg(test)]
type TestPause = (
    tokio::sync::oneshot::Sender<()>,
    std::sync::mpsc::Receiver<()>,
);
impl Service {
    pub fn new(files: Arc<StateFiles>, clients: Arc<Clients>) -> Arc<Self> {
        Arc::new(Self {
            files,
            clients,
            reads: Arc::new(tokio::sync::Semaphore::new(2)),
            writes: Arc::new(tokio::sync::Semaphore::new(1)),
            #[cfg(test)]
            before_commit: Arc::default(),
            #[cfg(test)]
            fail_after_replace: Arc::default(),
        })
    }
    #[cfg(test)]
    pub(in crate::runtime) fn pause_before_commit(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        assert!(
            self.before_commit
                .lock()
                .unwrap()
                .replace((entered, wait))
                .is_none()
        );
        (ready, release)
    }
    #[cfg(test)]
    pub(in crate::runtime) fn fail_after_replace(&self) {
        self.fail_after_replace
            .store(true, std::sync::atomic::Ordering::Release);
    }
    pub async fn drain(&self) -> Result<()> {
        let _reads = self
            .reads
            .acquire_many(2)
            .await
            .map_err(|_| Error::ShutdownIncomplete)?;
        let _write = self
            .writes
            .acquire()
            .await
            .map_err(|_| Error::ShutdownIncomplete)?;
        self.reads.close();
        self.writes.close();
        Ok(())
    }
    fn source(
        scope: &BindingScope,
        expected: Option<&ReportRef>,
    ) -> std::result::Result<ReportRef, Failure> {
        let source = scope
            .session_tools_source()?
            .ok_or(agents::Failure::NotFound)?;
        if expected.is_some_and(|wanted| wanted != &source) {
            return Err(agents::Failure::Changed.into());
        }
        Ok(source)
    }
    pub async fn read(
        &self,
        scope: BindingScope,
        expected: Option<ReportRef>,
        deadline: Instant,
    ) -> std::result::Result<(session_tools::Notes, BindingScope), Failure> {
        let source = Self::source(&scope, expected.as_ref())?;
        let notes = self.read_source(source.clone(), deadline).await?;
        Self::source(&scope, Some(&source))?;
        Ok((notes, scope))
    }
    /// The caller owns and validates the pane capability proof before and
    /// after this IO, including on every partial response write.
    pub async fn read_source(
        &self,
        source: ReportRef,
        deadline: Instant,
    ) -> std::result::Result<session_tools::Notes, Failure> {
        let key = Key::from_source(&source).map_err(|_| Failure::Unreadable)?;
        let permit = self
            .reads
            .clone()
            .try_acquire_owned()
            .map_err(|_| agents::Failure::Busy)?;
        let files = self.files.clone();
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() || self.clients.status() != Status::Running {
            return Err(agents::Failure::Cancelled.into());
        }
        let op = self
            .files
            .pool
            .start(remaining, move |ctx| {
                let _permit = permit;
                Ok(load(ctx, &files, &key))
            })
            .map_err(|_| agents::Failure::Busy)?;
        let result = match op.wait().await {
            Outcome::Finished(value) => value.map_err(|_| Failure::Unreadable)?,
            Outcome::CommitInProgress(pending) => {
                pending.wait().await.map_err(|_| Failure::Unreadable)?
            }
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => {
                return Err(agents::Failure::Cancelled.into());
            }
        }?;
        Ok(session_tools::Notes {
            source,
            notes: result.notes,
        })
    }
    pub async fn change(
        self: &Arc<Self>,
        scope: BindingScope,
        expected: ReportRef,
        change: Change,
        auth: Arc<crate::auth::AuthService>,
        verifier: crate::auth::Verifier,
        deadline: Instant,
    ) -> std::result::Result<(ChangeResult, BindingScope), Failure> {
        Self::source(&scope, Some(&expected))?;
        let permit = self
            .writes
            .clone()
            .try_acquire_owned()
            .map_err(|_| agents::Failure::Busy)?;
        let service = self.clone();
        let (send, receive) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let _permit = permit;
            let result = service
                .change_owned(scope, expected, change, auth, verifier, deadline)
                .await;
            let _ = send.send(result);
        });
        receive.await.unwrap_or(Err(Failure::OutcomeUnknown))
    }
    async fn change_owned(
        &self,
        scope: BindingScope,
        source: ReportRef,
        change: Change,
        auth: Arc<crate::auth::AuthService>,
        verifier: crate::auth::Verifier,
        deadline: Instant,
    ) -> std::result::Result<(ChangeResult, BindingScope), Failure> {
        let key = Key::from_source(&source).map_err(|_| Failure::Unreadable)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() || self.clients.status() != Status::Running {
            return Err(agents::Failure::Cancelled.into());
        }
        let files = self.files.clone();
        let clients = self.clients.clone();
        let held_scope = scope.clone();
        let held_source = source.clone();
        #[cfg(test)]
        let pause = self.before_commit.clone();
        #[cfg(test)]
        let fail_after_replace = self.fail_after_replace.clone();
        let op = self
            .files
            .pool
            .start(remaining, move |ctx| {
                Ok(apply(
                    ctx,
                    &files,
                    &clients,
                    &held_scope,
                    &held_source,
                    &key,
                    change,
                    &auth,
                    &verifier,
                    deadline,
                    #[cfg(test)]
                    pause,
                    #[cfg(test)]
                    fail_after_replace,
                ))
            })
            .map_err(|_| agents::Failure::Busy)?;
        let monitor = op.cancellation();
        let result = match op.wait().await {
            Outcome::Finished(value) => value.map_err(|_| Failure::Unreadable),
            Outcome::CommitInProgress(pending) => {
                pending.wait().await.map_err(|_| Failure::OutcomeUnknown)
            }
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => Err(agents::Failure::Cancelled.into()),
        };
        let actual = monitor.settled().await;
        if actual.cleanup_incomplete
            || (actual.effect != TargetEffect::None && !matches!(&result, Ok(Ok(_))))
        {
            return Err(Failure::OutcomeUnknown);
        }
        let (notes, saved_id) = result??;
        Ok((
            ChangeResult {
                notes: session_tools::Notes { source, notes },
                saved_id,
            },
            scope,
        ))
    }
}

fn load(ctx: &Context, files: &StateFiles, key: &Key) -> std::result::Result<Document, Failure> {
    files
        .read(ctx, &key.filename(), session_tools::DOCUMENT_BYTES)
        .map_err(|_| Failure::Unreadable)?
        .map(|bytes| Document::parse(&bytes, key).map_err(|_| Failure::Unreadable))
        .unwrap_or_else(|| Ok(Document::new(key)))
}

fn apply(
    ctx: &Context,
    files: &StateFiles,
    clients: &Clients,
    scope: &BindingScope,
    source: &ReportRef,
    key: &Key,
    change: Change,
    auth: &crate::auth::AuthService,
    verifier: &crate::auth::Verifier,
    deadline: Instant,
    #[cfg(test)] pause: Arc<std::sync::Mutex<Option<TestPause>>>,
    #[cfg(test)] fail_after_replace: Arc<std::sync::atomic::AtomicBool>,
) -> std::result::Result<(Vec<Note>, Option<Uuid>), Failure> {
    let name = key.filename();
    let original = files
        .read(ctx, &name, session_tools::DOCUMENT_BYTES)
        .map_err(|_| Failure::Unreadable)?;
    let mut doc = match &original {
        Some(bytes) => Document::parse(bytes, key).map_err(|_| Failure::Unreadable)?,
        None => Document::new(key),
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Failure::Unreadable)?
        .as_millis();
    let now = u64::try_from(now)
        .ok()
        .filter(|n| *n <= session_tools::MAX_SAFE_INTEGER)
        .ok_or(Failure::Unreadable)?;
    let saved_id = doc.change(change, now)?;
    let bytes = doc.encode(key).map_err(|_| Failure::Limit)?;
    let parent = files.checked_parent(ctx).map_err(|_| Failure::Unreadable)?;
    let writer = PreparedWrite::prepare(ctx, &parent, Path::new(&name), bytes.as_bytes())
        .map_err(|_| Failure::Unreadable)?;
    let rejected = std::cell::Cell::new(None);
    let changed = || sodashitsu_persist::Error::new(Kind::ConditionChanged, Stage::Commit);
    #[cfg(test)]
    if let Some((entered, release)) = pause.lock().unwrap().take() {
        let _ = entered.send(());
        let _ = release.recv();
    }
    let outcome = writer.commit_with_publication(
        ctx,
        None,
        CommitMode::Replace,
        || {
            if Instant::now() >= deadline || clients.status() != Status::Running {
                rejected.set(Some(agents::Failure::Cancelled));
                return Err(changed());
            }
            if files
                .read(ctx, &name, session_tools::DOCUMENT_BYTES)
                .ok()
                .as_ref()
                != Some(&original)
            {
                rejected.set(Some(agents::Failure::Changed));
                return Err(changed());
            }
            Ok(())
        },
        |rename| {
            scope
                .publish_report_for_session(auth, verifier, || {
                    if Instant::now() >= deadline || clients.status() != Status::Running {
                        return Err(agents::Failure::Cancelled);
                    }
                    rename().map_err(|_| agents::Failure::Internal)
                })
                .map_err(|error| {
                    rejected.set(Some(error));
                    changed()
                })?;
            Ok(())
        },
    );
    if let Some(error) = rejected.get() {
        return Err(error.into());
    }
    let report = outcome.map_err(|_| Failure::Unreadable)?;
    if !report.replaced || report.cleanup_incomplete {
        return Err(Failure::OutcomeUnknown);
    }
    #[cfg(test)]
    if fail_after_replace.swap(false, std::sync::atomic::Ordering::AcqRel) {
        return Err(Failure::OutcomeUnknown);
    }
    let _ = source;
    Ok((doc.notes, saved_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn documents_are_keyed_by_engine_and_session_and_reject_corruption() {
        let source = ReportRef {
            kind: "claude".into(),
            session_id: "abc".into(),
            report_revision: Uuid::from_u128(1),
        };
        let a = Key::from_source(&source).unwrap();
        let mut other = source.clone();
        other.kind = "codex".into();
        let b = Key::from_source(&other).unwrap();
        assert_ne!(a.filename(), b.filename());
        let doc = Document::new(&a);
        let encoded = doc.encode(&a).unwrap();
        assert!(Document::parse(encoded.as_bytes(), &a).is_ok());
        assert!(Document::parse(encoded.as_bytes(), &b).is_err());
        let bad = encoded.replace("\"schema\":1", "\"schema\":2");
        assert!(Document::parse(bad.as_bytes(), &a).is_err());
    }
    #[test]
    fn stale_edits_and_deletes_preserve_the_new_version() {
        let source = ReportRef {
            kind: "claude".into(),
            session_id: "abc".into(),
            report_revision: Uuid::from_u128(1),
        };
        let key = Key::from_source(&source).unwrap();
        let mut doc = Document::new(&key);
        let fields = |title: &str| NoteFields {
            title: title.into(),
            body: String::new(),
            tags: vec![],
            group: String::new(),
        };
        let id = doc
            .change(
                Change::Save {
                    fields: fields("first"),
                    previous: None,
                },
                1,
            )
            .unwrap()
            .unwrap();
        let previous = Previous { id, revision: 1 };
        doc.change(
            Change::Save {
                fields: fields("second"),
                previous: Some(previous.clone()),
            },
            2,
        )
        .unwrap();
        assert!(matches!(
            doc.change(
                Change::Save {
                    fields: fields("stale"),
                    previous: Some(previous.clone())
                },
                3
            ),
            Err(Failure::Conflict)
        ));
        assert!(matches!(
            doc.change(Change::Delete { previous }, 3),
            Err(Failure::Conflict)
        ));
        assert_eq!(doc.notes[0].fields.title, "second");
        assert_eq!(doc.notes[0].revision, 2);
    }
}
