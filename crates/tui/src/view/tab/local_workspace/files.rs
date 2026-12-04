//! File reads and single-attempt saves; UI owns the futures and their cancellation.
use super::{Draft, Editor, SaveRecord, WorkspaceOwner, WorkspacePersistent};
use crate::connection::{Endpoint, local_workspace::WorkspaceError};
use sodashitsu_workspace_files as f;

#[derive(Clone)]
pub(super) enum ReadKind {
    List(f::RelativePath),
    Search {
        path: f::RelativePath,
        query: f::Query,
        mode: f::SearchMode,
        case_sensitive: bool,
    },
    Read(f::FilePath),
}
pub(super) enum ReadResult {
    List(f::ListReply),
    Search(f::SearchReply),
    Read(f::ReadReply),
}
pub(super) struct ReadPlan {
    generation: u64,
    owner: WorkspaceOwner,
    project: String,
    kind: ReadKind,
}
pub(super) struct ReadCompletion {
    generation: u64,
    owner: WorkspaceOwner,
    result: Result<ReadReady, WorkspaceError>,
}
pub(super) struct ReadReady {
    generation: u64,
    owner: WorkspaceOwner,
    pub scope: f::ScopeReply,
    pub result: ReadResult,
}
impl ReadPlan {
    /// Dropping this future cancels the read; the controller must also retire its generation.
    pub async fn run(self, endpoint: Endpoint, session: String) -> ReadCompletion {
        let generation = self.generation;
        let owner = self.owner.clone();
        ReadCompletion {
            generation,
            owner,
            result: self.execute(endpoint, session).await,
        }
    }
    async fn execute(
        self,
        endpoint: Endpoint,
        session: String,
    ) -> Result<ReadReady, WorkspaceError> {
        if self.owner.realm.is_some() || endpoint.is_remote() {
            return Err(WorkspaceError::NotSent);
        }
        let expected = self
            .owner
            .run
            .map(|run_id| sodashitsu_protocol::pane_invocation::Target {
                pane_id: self.owner.pane,
                run_id,
            });
        verify_read_run(&endpoint, &session, self.owner.pane, expected).await?;
        let workspace =
            f::Id::parse(&self.owner.workspace.to_string()).map_err(|_| WorkspaceError::NotSent)?;
        let scope = endpoint
            .file_scope(
                &session,
                f::ScopeRequest::new(workspace).map_err(|_| WorkspaceError::NotSent)?,
            )
            .await?;
        if scope.workspace_id() != &workspace || scope.project_dir().as_str() != self.project {
            return Err(WorkspaceError::Unknown);
        }
        let scope_id = *scope.scope_id();
        verify_read_run(&endpoint, &session, self.owner.pane, expected).await?;
        let result = match self.kind {
            ReadKind::List(path) => {
                let request = f::ListRequest::new(scope_id, path.clone())
                    .map_err(|_| WorkspaceError::NotSent)?;
                let reply = endpoint.file_list(&session, request).await?;
                if reply.path() != &path {
                    return Err(WorkspaceError::Unknown);
                }
                ReadResult::List(reply)
            }
            ReadKind::Search {
                path,
                query,
                mode,
                case_sensitive,
            } => {
                let request = f::SearchRequest::new(scope_id, path, query, mode, case_sensitive)
                    .map_err(|_| WorkspaceError::NotSent)?;
                ReadResult::Search(endpoint.file_search(&session, request).await?)
            }
            ReadKind::Read(path) => {
                let request = f::ReadRequest::new(scope_id, path.clone())
                    .map_err(|_| WorkspaceError::NotSent)?;
                let reply = endpoint.file_read(&session, request).await?;
                if reply.path() != &path
                    || f::Version::of(reply.text().as_str().as_bytes()) != *reply.version()
                {
                    return Err(WorkspaceError::Unknown);
                }
                ReadResult::Read(reply)
            }
        };
        verify_read_run(&endpoint, &session, self.owner.pane, expected).await?;
        Ok(ReadReady {
            generation: self.generation,
            owner: self.owner,
            scope,
            result,
        })
    }
}
async fn verify_read_run(
    endpoint: &Endpoint,
    session: &str,
    pane: uuid::Uuid,
    expected: Option<sodashitsu_protocol::pane_invocation::Target>,
) -> Result<(), WorkspaceError> {
    classify_run(endpoint.verify_git_run(session, pane, expected).await)
}

pub(super) fn classify_run(
    result: Result<bool, crate::connection::Error>,
) -> Result<(), WorkspaceError> {
    match result {
        Ok(true) => Ok(()),
        Ok(false) => Err(WorkspaceError::TargetChanged),
        Err(_) => Err(WorkspaceError::Unknown),
    }
}
impl ReadReady {
    /// A read grants a fresh lease only to the new draft, never to an old one.
    /// An attempted document may only be replaced by a different document ID.
    pub fn into_draft(self, previous: Option<&Draft>, now_ms: u64) -> Option<Draft> {
        let ReadResult::Read(reply) = self.result else {
            return None;
        };
        if previous
            .is_some_and(|d| d.dirty() || (d.attempted && d.document == *reply.document_id()))
        {
            return None;
        }
        let expiry = self
            .scope
            .expires_at()
            .milliseconds()
            .min(reply.expires_at().milliseconds());
        if now_ms >= expiry {
            return None;
        }
        let mut owner = self.owner;
        owner.scope = Some(*self.scope.scope_id());
        let original = reply.text().as_str().to_owned();
        Some(Draft {
            original,
            owner,
            document: *reply.document_id(),
            path: reply.path().clone(),
            editor: Editor::new(reply.text().as_str().to_owned())?,
            baseline: reply.version().clone(),
            revision: 0,
            writable: *reply.writable(),
            attempted: false,
            authority: true,
            expires_at_ms: expiry,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Active {
    Read(u64),
    Save(u64),
    Status(u64),
}
#[derive(Default)]
pub(super) struct FileController {
    generation: u64,
    active: Option<Active>,
}
pub(super) struct SavePlan {
    generation: u64,
    request: f::SaveRequest,
}
pub(super) struct StatusPlan {
    generation: u64,
    request: f::StatusRequest,
}
pub(super) struct SaveResult {
    generation: u64,
    result: Result<f::WriteStatus, WorkspaceError>,
}
#[derive(Debug)]
pub(super) enum SaveFinish {
    Observed,
    NotSent,
    Rejected(String),
    Unknown,
    Ignored,
}
impl SavePlan {
    pub async fn run(self, endpoint: Endpoint, session: String) -> SaveResult {
        SaveResult {
            generation: self.generation,
            result: tokio::time::timeout(
                std::time::Duration::from_secs(15),
                endpoint.file_save(&session, self.request),
            )
            .await
            .unwrap_or(Err(WorkspaceError::Unknown)),
        }
    }
}
impl StatusPlan {
    pub async fn run(self, endpoint: Endpoint, session: String) -> SaveResult {
        SaveResult {
            generation: self.generation,
            result: tokio::time::timeout(
                std::time::Duration::from_secs(15),
                endpoint.file_status(&session, self.request),
            )
            .await
            .unwrap_or(Err(WorkspaceError::Unknown)),
        }
    }
}
impl FileController {
    fn next(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }
    pub fn busy(&self) -> bool {
        self.active.is_some()
    }
    pub fn begin_read(
        &mut self,
        owner: &WorkspaceOwner,
        project: String,
        kind: ReadKind,
    ) -> Option<ReadPlan> {
        if self.busy()
            || owner.project.as_deref() != Some(project.as_str())
            || owner.realm.is_some()
        {
            return None;
        }
        let generation = self.next();
        self.active = Some(Active::Read(generation));
        Some(ReadPlan {
            generation,
            owner: owner.clone(),
            project,
            kind,
        })
    }
    pub fn cancel_read(&mut self) -> bool {
        if !matches!(self.active, Some(Active::Read(_))) {
            return false;
        }
        self.active = None;
        self.next();
        true
    }
    /// Retire read generations even when the completed read was already taken.
    /// An independently pending mutation remains active and observable.
    pub fn retire_read(&mut self) {
        if matches!(self.active, Some(Active::Read(_))) {
            self.active = None;
        }
        self.next();
    }
    pub fn finish_read(
        &mut self,
        done: ReadCompletion,
        current: Option<&WorkspaceOwner>,
        now_ms: u64,
    ) -> Result<Option<ReadReady>, WorkspaceError> {
        let Some(Active::Read(generation)) = self.active else {
            return Ok(None);
        };
        if done.generation != generation {
            return Ok(None);
        }
        self.active = None;
        if current != Some(&done.owner) {
            return Ok(None);
        }
        let ready = done.result?;
        if ready.generation != generation
            || current != Some(&ready.owner)
            || now_ms >= ready.scope.expires_at().milliseconds()
        {
            return Ok(None);
        }
        Ok(Some(ready))
    }
    pub fn begin_save(
        &mut self,
        persistent: &mut WorkspacePersistent,
        current: &WorkspaceOwner,
        now_ms: u64,
    ) -> Option<SavePlan> {
        if self.busy() || persistent.save.as_ref().is_some_and(SaveRecord::unresolved) {
            return None;
        }
        let draft = persistent.draft.as_mut()?;
        if current.auth != persistent.auth
            || current.realm.is_some()
            || current.scope.is_none()
            || &draft.owner != current
            || !draft.can_save(now_ms)
        {
            return None;
        }
        let text = f::Text::parse(draft.editor.text()).ok()?;
        let request = f::SaveRequest::new(draft.document, text).ok()?;
        let version = f::Version::of(draft.editor.text().as_bytes());
        draft.attempted = true;
        let record = SaveRecord {
            owner: draft.owner.clone(),
            document: draft.document,
            path: draft.path.clone(),
            revision: draft.revision,
            version,
            receipt: None,
            unknown: false,
            in_flight: true,
        };
        let generation = self.next();
        self.active = Some(Active::Save(generation));
        persistent.save = Some(record);
        Some(SavePlan {
            generation,
            request,
        })
    }
    pub fn begin_status(
        &mut self,
        persistent: &mut WorkspacePersistent,
        current: &WorkspaceOwner,
    ) -> Option<StatusPlan> {
        if self.busy() {
            return None;
        }
        let record = persistent.save.as_mut()?;
        if record.in_flight
            || current.auth != persistent.auth
            || current.auth != record.owner.auth
            || current.realm != record.owner.realm
        {
            return None;
        }
        let request = f::StatusRequest::new(record.document).ok()?;
        record.in_flight = true;
        let generation = self.next();
        self.active = Some(Active::Status(generation));
        Some(StatusPlan {
            generation,
            request,
        })
    }
    /// Even an expired owner may update its own record, but never a new draft.
    pub fn finish_save(
        &mut self,
        persistent: &mut WorkspacePersistent,
        done: SaveResult,
        current: Option<&WorkspaceOwner>,
        now_ms: u64,
    ) -> SaveFinish {
        let is_save = match self.active {
            Some(Active::Save(g)) if g == done.generation => true,
            Some(Active::Status(g)) if g == done.generation => false,
            _ => return SaveFinish::Ignored,
        };
        self.active = None;
        let Some(record) = persistent.save.as_mut() else {
            return SaveFinish::Ignored;
        };
        match done.result {
            Ok(receipt) => {
                let saved = *receipt.state() == f::State::Saved;
                let draft = if current == Some(&record.owner) {
                    persistent.draft.as_mut()
                } else {
                    None
                };
                if !record.accept(receipt, draft, now_ms) {
                    record.in_flight = false;
                    record.unknown = true;
                    return SaveFinish::Unknown;
                }
                if saved && current == Some(&record.owner) {
                    if let Some(draft) = persistent.draft.as_mut().filter(|d| {
                        d.authority
                            && now_ms < d.expires_at_ms
                            && d.owner == record.owner
                            && d.document == record.document
                            && d.revision == record.revision
                            && f::Version::of(d.editor.text().as_bytes()) == record.version
                    }) {
                        draft.original = draft.editor.text().to_owned();
                    }
                }
                SaveFinish::Observed
            }
            Err(WorkspaceError::NotSent) if is_save => {
                record.in_flight = false;
                if let Some(draft) = persistent
                    .draft
                    .as_mut()
                    .filter(|d| d.document == record.document && d.owner == record.owner)
                {
                    draft.attempted = false;
                }
                persistent.save = None;
                SaveFinish::NotSent
            }
            Err(WorkspaceError::NotSent) => {
                record.in_flight = false;
                SaveFinish::NotSent
            }
            Err(WorkspaceError::Rejected(code)) => {
                record.in_flight = false;
                if is_save {
                    record.unknown = false;
                }
                SaveFinish::Rejected(code)
            }
            Err(WorkspaceError::Unknown | WorkspaceError::TargetChanged) => {
                record.in_flight = false;
                record.unknown = true;
                SaveFinish::Unknown
            }
        }
    }
    /// The HTTP future can be dropped, but its known document remains observable.
    pub fn abandon_mutation(&mut self, persistent: &mut WorkspacePersistent) -> bool {
        if !matches!(self.active, Some(Active::Save(_) | Active::Status(_))) {
            return false;
        }
        self.active = None;
        self.next();
        if let Some(record) = persistent.save.as_mut() {
            record.in_flight = false;
            record.unknown = true;
        }
        true
    }
    pub fn forget(&mut self, persistent: &mut WorkspacePersistent) -> bool {
        if self.busy() || persistent.save.as_ref().is_some_and(|r| r.in_flight) {
            return false;
        }
        persistent.save.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use uuid::Uuid;
    fn id(n: u128) -> f::Id {
        f::Id::parse(&Uuid::from_u128(n).to_string()).unwrap()
    }
    fn owner() -> WorkspaceOwner {
        WorkspaceOwner {
            workspace: Uuid::from_u128(1),
            tab: Uuid::from_u128(2),
            pane: Uuid::from_u128(3),
            run: Some(Uuid::from_u128(4)),
            connection_epoch: Uuid::from_u128(5),
            project_generation: 1,
            auth: Uuid::from_u128(8),
            realm: None,
            connection_id: Uuid::from_u128(9),
            project: Some("/tmp".into()),
            scope: Some(id(6)),
        }
    }
    fn persistent() -> WorkspacePersistent {
        WorkspacePersistent {
            auth: Uuid::from_u128(8),
            draft: Some(Draft {
                original: "old".into(),
                owner: owner(),
                document: id(7),
                path: f::FilePath::parse("a").unwrap(),
                editor: Editor::new("new".into()).unwrap(),
                baseline: f::Version::of(b"old"),
                revision: 1,
                writable: true,
                attempted: false,
                authority: true,
                expires_at_ms: 100,
            }),
            save: None,
            config: None,
        }
    }
    fn saved() -> f::WriteStatus {
        f::WriteStatus::from_value(json!({"document_id":id(7),"path":"a","state":"saved","effect":"replaced","cleanup_incomplete":false,"error":null,"version":f::Version::of(b"new")})).unwrap()
    }
    #[test]
    fn observed_run_loss_is_distinct_from_transport_failure() {
        assert!(classify_run(Ok(true)).is_ok());
        assert!(matches!(
            classify_run(Ok(false)),
            Err(WorkspaceError::TargetChanged)
        ));
        assert!(matches!(
            classify_run(Err(crate::connection::Error::Transport)),
            Err(WorkspaceError::Unknown)
        ));
        let mut controller = FileController::default();
        let path = f::RelativePath::parse("").unwrap();
        let plan = controller
            .begin_read(&owner(), "/tmp".into(), ReadKind::List(path))
            .unwrap();
        let done = ReadCompletion {
            generation: plan.generation,
            owner: owner(),
            result: Err(WorkspaceError::TargetChanged),
        };
        assert!(matches!(
            controller.finish_read(done, Some(&owner()), 1),
            Err(WorkspaceError::TargetChanged)
        ));
        assert!(!controller.busy());
    }
    #[test]
    fn retiring_reads_keeps_pending_save_record_observable() {
        let mut controller = FileController::default();
        let mut persistent = persistent();
        let plan = controller.begin_save(&mut persistent, &owner(), 1).unwrap();
        controller.retire_read();
        assert!(matches!(
            controller.finish_save(
                &mut persistent,
                SaveResult {
                    generation: plan.generation,
                    result: Ok(saved())
                },
                Some(&owner()),
                1
            ),
            SaveFinish::Observed
        ));
        assert!(persistent.save.as_ref().unwrap().receipt.is_some());
    }
    #[test]
    fn stale_read_error_cannot_retire_new_read() {
        let mut c = FileController::default();
        let path = f::RelativePath::parse("").unwrap();
        let old = c
            .begin_read(&owner(), "/tmp".into(), ReadKind::List(path.clone()))
            .unwrap();
        assert!(c.cancel_read());
        let _new = c
            .begin_read(&owner(), "/tmp".into(), ReadKind::List(path))
            .unwrap();
        let done = ReadCompletion {
            generation: old.generation,
            owner: owner(),
            result: Err(WorkspaceError::Unknown),
        };
        assert!(matches!(c.finish_read(done, Some(&owner()), 1), Ok(None)));
        assert!(c.busy());
    }
    #[test]
    fn unknown_save_requires_status_or_forget_and_never_reuses_document() {
        let mut c = FileController::default();
        let mut p = persistent();
        let plan = c.begin_save(&mut p, &owner(), 1).unwrap();
        assert!(c.abandon_mutation(&mut p));
        assert!(p.save.as_ref().unwrap().unknown);
        assert!(c.begin_save(&mut p, &owner(), 1).is_none());
        let status = c.begin_status(&mut p, &owner()).unwrap();
        assert_eq!(*status.request.document_id(), id(7));
        assert!(matches!(
            c.finish_save(
                &mut p,
                SaveResult {
                    generation: plan.generation,
                    result: Ok(saved())
                },
                Some(&owner()),
                1
            ),
            SaveFinish::Ignored
        ));
        assert!(matches!(
            c.finish_save(
                &mut p,
                SaveResult {
                    generation: status.generation,
                    result: Ok(saved())
                },
                Some(&owner()),
                1
            ),
            SaveFinish::Observed
        ));
        assert!(!p.draft.as_ref().unwrap().dirty());
        assert!(c.forget(&mut p));
        assert!(p.draft.as_ref().unwrap().attempted);
        assert!(c.begin_save(&mut p, &owner(), 1).is_none());
    }
    #[test]
    fn late_saved_updates_record_but_not_retired_or_changed_draft() {
        for invalidate in [true, false] {
            let mut c = FileController::default();
            let mut p = persistent();
            let plan = c.begin_save(&mut p, &owner(), 1).unwrap();
            if !invalidate {
                p.draft.as_mut().unwrap().revision += 1;
            }
            let mut new_owner = owner();
            new_owner.project_generation += 1;
            let old_owner = owner();
            let current = if invalidate { &new_owner } else { &old_owner };
            assert!(matches!(
                c.finish_save(
                    &mut p,
                    SaveResult {
                        generation: plan.generation,
                        result: Ok(saved())
                    },
                    Some(current),
                    1
                ),
                SaveFinish::Observed
            ));
            assert!(p.draft.as_ref().unwrap().dirty());
            assert!(p.save.as_ref().unwrap().receipt.is_some());
        }
    }
    #[test]
    fn definitely_not_sent_allows_same_draft_but_unknown_does_not() {
        let mut c = FileController::default();
        let mut p = persistent();
        let plan = c.begin_save(&mut p, &owner(), 1).unwrap();
        assert!(matches!(
            c.finish_save(
                &mut p,
                SaveResult {
                    generation: plan.generation,
                    result: Err(WorkspaceError::NotSent)
                },
                Some(&owner()),
                1
            ),
            SaveFinish::NotSent
        ));
        assert!(!p.draft.as_ref().unwrap().attempted);
        assert!(c.begin_save(&mut p, &owner(), 1).is_some());
    }
    #[test]
    fn rejected_save_is_distinct_from_unknown_and_preserves_attempt() {
        let mut c = FileController::default();
        let mut p = persistent();
        let plan = c.begin_save(&mut p, &owner(), 1).unwrap();
        assert!(
            matches!(c.finish_save(&mut p, SaveResult { generation: plan.generation, result: Err(WorkspaceError::Rejected("file_changed".into())) }, Some(&owner()), 1), SaveFinish::Rejected(code) if code == "file_changed")
        );
        assert!(!p.save.as_ref().unwrap().unknown);
        assert!(p.draft.as_ref().unwrap().attempted);
        assert!(c.forget(&mut p));
        assert!(c.begin_save(&mut p, &owner(), 1).is_none());
    }
    #[test]
    fn fresh_read_keeps_original_and_uses_shorter_lease() {
        let scope = f::ScopeReply::from_value(
            json!({"scope_id":id(10),"workspace_id":id(1),"project_dir":"/tmp","expires_at":40}),
        )
        .unwrap();
        let reply = f::ReadReply::from_value(json!({"document_id":id(11),"path":"a","text":"a\r\nb","version":f::Version::of(b"a\r\nb"),"writable":true,"expires_at":80})).unwrap();
        let ready = ReadReady {
            generation: 1,
            owner: owner(),
            scope,
            result: ReadResult::Read(reply),
        };
        let draft = ready.into_draft(None, 10).unwrap();
        assert_eq!(draft.original, "a\r\nb");
        assert_eq!(draft.owner.scope, Some(id(10)));
        assert_eq!(draft.expires_at_ms, 40);
    }

    #[test]
    fn observed_status_never_moves_backwards_or_changes_document() {
        let mut c = FileController::default();
        let mut p = persistent();
        let plan = c.begin_save(&mut p, &owner(), 1).unwrap();
        let receipt = |state: &str, document: f::Id| {
            f::WriteStatus::from_value(json!({"document_id":document,"path":"a","state":state,"effect":"none","cleanup_incomplete":false,"error":null,"version":null})).unwrap()
        };
        assert!(matches!(
            c.finish_save(
                &mut p,
                SaveResult {
                    generation: plan.generation,
                    result: Ok(receipt("committed", id(7)))
                },
                Some(&owner()),
                1
            ),
            SaveFinish::Observed
        ));
        let status = c.begin_status(&mut p, &owner()).unwrap();
        assert!(matches!(
            c.finish_save(
                &mut p,
                SaveResult {
                    generation: status.generation,
                    result: Ok(receipt("writing", id(7)))
                },
                Some(&owner()),
                1
            ),
            SaveFinish::Unknown
        ));
        assert_eq!(
            *p.save.as_ref().unwrap().receipt.as_ref().unwrap().state(),
            f::State::Committed
        );
        let status = c.begin_status(&mut p, &owner()).unwrap();
        assert!(matches!(
            c.finish_save(
                &mut p,
                SaveResult {
                    generation: status.generation,
                    result: Ok(receipt("committed", id(12)))
                },
                Some(&owner()),
                1
            ),
            SaveFinish::Unknown
        ));
        assert_eq!(
            *p.save.as_ref().unwrap().receipt.as_ref().unwrap().state(),
            f::State::Committed
        );
    }

    #[tokio::test]
    async fn changed_run_is_rejected_before_scope_between_requests_and_after_reply() {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        for changed_at in [0usize, 1, 2, 3] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint =
                Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
            let original = owner();
            let server_owner = original.clone();
            let mut controller = FileController::default();
            let plan = controller
                .begin_read(
                    &original,
                    "/tmp".into(),
                    ReadKind::List(f::RelativePath::parse("").unwrap()),
                )
                .unwrap();
            let server = tokio::spawn(async move {
                let paths: &[&str] = match changed_at {
                    1 => &["status"],
                    2 => &["status", "scope", "status"],
                    _ => &["status", "scope", "status", "list", "status"],
                };
                let mut seen_status = 0;
                for route in paths {
                    let (mut socket, _) = listener.accept().await.unwrap();
                    let mut request = Vec::new();
                    let mut chunk = [0u8; 4096];
                    loop {
                        let n = socket.read(&mut chunk).await.unwrap();
                        if n == 0 {
                            break;
                        }
                        request.extend_from_slice(&chunk[..n]);
                        if let Some(end) = request.windows(4).position(|b| b == b"\r\n\r\n") {
                            let headers = String::from_utf8_lossy(&request[..end]);
                            let length = headers
                                .lines()
                                .find_map(|line| {
                                    let (key, value) = line.split_once(':')?;
                                    key.eq_ignore_ascii_case("content-length")
                                        .then(|| value.trim().parse::<usize>().ok())
                                        .flatten()
                                })
                                .unwrap_or(0);
                            if request.len() >= end + 4 + length {
                                break;
                            }
                        }
                    }
                    let head = String::from_utf8_lossy(&request);
                    assert!(head.lines().next().unwrap().contains(&format!("/{route}")));
                    let body = match *route {
                        "status" => {
                            seen_status += 1;
                            let run = if changed_at == seen_status { Uuid::from_u128(99) } else { server_owner.run.unwrap() };
                            json!({"pane_id":server_owner.pane,"run_id":run,"status":"running","pid":123,"exit":null,"terminal":null,"error":null})
                        }
                        "scope" => json!({"scope_id":id(10),"workspace_id":id(1),"project_dir":"/tmp","expires_at":100}),
                        "list" => json!({"path":"","entries":[],"limited":false,"skipped":0}),
                        _ => unreachable!(),
                    }.to_string();
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    socket.write_all(response.as_bytes()).await.unwrap();
                }
            });
            let completion = tokio::time::timeout(
                std::time::Duration::from_secs(3),
                plan.run(endpoint, "fixture".into()),
            )
            .await
            .unwrap();
            assert_eq!(completion.result.is_ok(), changed_at == 0);
            server.await.unwrap();
        }
    }
}
