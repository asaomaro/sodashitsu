//! State retained for local workspace work across viewer replacement.
pub(super) mod editor;
mod files;
mod project;
pub(super) mod render;
mod ui;
use editor::Editor;
use sodashitsu_workspace_files::{FilePath, Id, State, Version, WriteStatus};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WorkspaceOwner {
    pub auth: Uuid,
    pub realm: Option<crate::connection::machine::MachineRealm>,
    pub connection_id: Uuid,
    pub project: Option<String>,
    pub workspace: Uuid,
    pub tab: Uuid,
    pub pane: Uuid,
    pub run: Option<Uuid>,
    pub connection_epoch: Uuid,
    pub project_generation: u64,
    pub scope: Option<Id>,
}

pub(super) struct Draft {
    pub owner: WorkspaceOwner,
    pub document: Id,
    pub path: FilePath,
    pub editor: Editor,
    pub original: String,
    pub baseline: Version,
    pub revision: u64,
    pub writable: bool,
    pub attempted: bool,
    pub authority: bool,
    pub expires_at_ms: u64,
}
impl Draft {
    pub fn dirty(&self) -> bool {
        Version::of(self.editor.text().as_bytes()) != self.baseline
    }
    pub fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn can_save(&self, now_ms: u64) -> bool {
        self.authority
            && now_ms < self.expires_at_ms
            && self.writable
            && !self.attempted
            && self.dirty()
    }
}

pub(super) struct SaveRecord {
    pub owner: WorkspaceOwner,
    pub document: Id,
    pub path: FilePath,
    pub revision: u64,
    pub version: Version,
    pub receipt: Option<WriteStatus>,
    pub unknown: bool,
    pub in_flight: bool,
}
impl SaveRecord {
    pub fn unresolved(&self) -> bool {
        self.in_flight
            || self.unknown
            || self.receipt.as_ref().is_none_or(|v| {
                matches!(
                    v.state(),
                    State::Idle
                        | State::Queued
                        | State::Writing
                        | State::Committed
                        | State::Unknown
                )
            })
    }
    pub fn accept(&mut self, receipt: WriteStatus, draft: Option<&mut Draft>, now_ms: u64) -> bool {
        if receipt.document_id() != &self.document
            || receipt.path() != &self.path
            || receipt
                .version()
                .as_ref()
                .is_some_and(|v| v != &self.version)
        {
            return false;
        }
        if let Some(old) = &self.receipt {
            let rank = |s: State| match s {
                State::Idle => 0,
                State::Queued => 1,
                State::Writing => 2,
                State::Committed => 3,
                State::Saved | State::Failed | State::Cancelled | State::Unknown => 4,
            };
            if rank(*receipt.state()) < rank(*old.state())
                || (rank(*old.state()) == 4 && old.encode().ok() != receipt.encode().ok())
            {
                return false;
            }
        }
        self.in_flight = false;
        self.unknown = *receipt.state() == State::Unknown;
        if *receipt.state() == State::Saved {
            if let Some(draft) = draft.filter(|d| {
                d.authority
                    && now_ms < d.expires_at_ms
                    && d.owner == self.owner
                    && d.document == self.document
                    && d.revision == self.revision
                    && Version::of(d.editor.text().as_bytes()) == self.version
            }) {
                draft.baseline = self.version.clone();
            }
        }
        self.receipt = Some(receipt);
        true
    }
}

pub(super) struct WorkspacePersistent {
    pub auth: Uuid,
    pub draft: Option<Draft>,
    pub save: Option<SaveRecord>,
    pub config: Option<project::ProjectRecord>,
}
impl Default for WorkspacePersistent {
    fn default() -> Self {
        Self {
            auth: Uuid::new_v4(),
            draft: None,
            save: None,
            config: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adoption_attempt_is_per_operation_and_rejects_old_completion() {
        let first = AdoptionKey {
            operation: sodashitsu_apps::Id::new().unwrap(),
            generation: 1,
        };
        let second = AdoptionKey {
            operation: sodashitsu_apps::Id::new().unwrap(),
            generation: 2,
        };
        let mut tracker = AdoptionTracker::default();
        assert!(tracker.begin(first));
        assert!(!tracker.begin(first));
        assert!(tracker.accepts(first, Some(first)));
        assert!(tracker.begin(second));
        assert!(!tracker.accepts(first, Some(second)));
        assert!(tracker.accepts(second, Some(second)));
        assert!(!tracker.accepts(second, None));
        let revised = AdoptionKey {
            generation: 3,
            ..second
        };
        assert!(!tracker.accepts(second, Some(revised)));
        assert!(tracker.begin(revised));
    }
    #[test]
    fn confirmed_run_loss_retires_screen_and_authority_but_keeps_records() {
        use serde_json::json;
        let uuid = |n| Uuid::from_u128(n);
        let document = Id::parse(&uuid(9).to_string()).unwrap();
        let owner = WorkspaceOwner {
            auth: uuid(1),
            realm: None,
            connection_id: uuid(2),
            project: Some("/old".into()),
            workspace: uuid(3),
            tab: uuid(4),
            pane: uuid(5),
            run: Some(uuid(6)),
            connection_epoch: uuid(7),
            project_generation: 1,
            scope: Some(document),
        };
        let project_owner = project::ProjectOwner {
            auth: owner.auth,
            realm: owner.realm,
            connection_id: owner.connection_id,
            project: owner.project.clone(),
            workspace: owner.workspace,
            tab: owner.tab,
            pane: owner.pane,
            run: owner.run,
            connection_epoch: owner.connection_epoch,
            project_generation: owner.project_generation,
        };
        let workspace_id = owner.workspace;
        let app_workspace = sodashitsu_apps::Id::from_uuid(workspace_id).unwrap();
        let catalog = |revision| {
            sodashitsu_apps::ProjectCatalog::parse(&serde_json::to_vec(&json!({"epoch":uuid(8),"workspace_id":workspace_id,"source_revision":revision,"candidates":[],"instances":[]})).unwrap(), app_workspace).unwrap()
        };
        let operation = sodashitsu_apps::Id::new().unwrap();
        let now = tokio::time::Instant::now();
        let mut config = project::ProjectRecord::new(
            1,
            operation,
            project_owner.clone(),
            Some("/new".into()),
            &catalog(1),
            now,
        )
        .unwrap();
        assert!(config.mark_sent());
        let mut desired = project_owner.clone();
        desired.project = Some("/new".into());
        desired.project_generation = 2;
        config.observe_owner(Some(&desired));
        let result =
            json!({"outcome":{"updated":true},"published":true,"source_revision":2}).to_string();
        let journal = json!({"operation_id":operation,"domain":"config","status":"succeeded","effect":"applied","delivery":"unknown","cleanup_incomplete":false,"error":null,"result_json":result,"author_error":null});
        let journal = sodashitsu_apps::ConfigOperation::parse(
            &serde_json::to_vec(&journal).unwrap(),
            operation,
        )
        .unwrap();
        assert!(config.accept(1, journal, now));
        assert!(config.may_adopt(&desired, &catalog(2)));
        let path = FilePath::parse("old-only.txt").unwrap();
        let draft = Draft {
            owner: owner.clone(),
            document,
            path: path.clone(),
            editor: Editor::new("new".into()).unwrap(),
            original: "old".into(),
            baseline: Version::of(b"old"),
            revision: 1,
            writable: true,
            attempted: true,
            authority: true,
            expires_at_ms: u64::MAX,
        };
        let save = SaveRecord {
            owner,
            document,
            path,
            revision: 1,
            version: Version::of(b"new"),
            receipt: None,
            unknown: true,
            in_flight: false,
        };
        let mut persistent = WorkspacePersistent {
            auth: uuid(1),
            draft: Some(draft),
            save: Some(save),
            config: Some(config),
        };
        let list = sodashitsu_workspace_files::ListReply::from_value(json!({"path":"","entries":[{"name":"old-only.txt","kind":"file"}],"limited":false,"skipped":0})).unwrap();
        let mut ui = ui::Ui::new(Some("/old".into()));
        ui.set_list(&list);
        assert_eq!(ui.rows(), vec!["old-only.txt"]);
        retire_workspace_target(&mut persistent, &mut ui, Some(&desired));
        assert!(
            persistent
                .config
                .as_ref()
                .unwrap()
                .may_adopt(&desired, &catalog(2))
        );
        let mut later = desired.clone();
        later.project_generation += 1;
        retire_workspace_target(&mut persistent, &mut ui, Some(&later));
        assert!(
            !persistent
                .config
                .as_ref()
                .unwrap()
                .may_adopt(&desired, &catalog(2))
        );
        retire_workspace_target(&mut persistent, &mut ui, None);
        assert_eq!(ui.page, ui::Page::Invalid);
        assert!(ui.rows().is_empty());
        assert!(!persistent.draft.as_ref().unwrap().authority);
        assert!(persistent.draft.as_ref().unwrap().dirty());
        assert_eq!(persistent.save.as_ref().unwrap().document, document);
        let config = persistent.config.as_ref().unwrap();
        assert_eq!(config.operation, operation);
        assert!(!config.may_adopt(&desired, &catalog(2)));
    }
    #[test]
    fn late_saved_does_not_clear_other_owner_or_edited_draft() {
        let id = Id::parse("11111111-1111-4111-8111-111111111111").unwrap();
        let owner = WorkspaceOwner {
            auth: Uuid::new_v4(),
            realm: None,
            connection_id: Uuid::new_v4(),
            project: Some("/tmp".into()),
            workspace: Uuid::new_v4(),
            tab: Uuid::new_v4(),
            pane: Uuid::new_v4(),
            run: Some(Uuid::new_v4()),
            connection_epoch: Uuid::new_v4(),
            project_generation: 0,
            scope: Some(id),
        };
        let path = FilePath::parse("a.txt").unwrap();
        let baseline = Version::of(b"old");
        let saved = Version::of(b"new");
        let mut draft = Draft {
            owner: owner.clone(),
            document: id,
            path: path.clone(),
            editor: Editor::new("new".into()).unwrap(),
            original: "old".into(),
            baseline: baseline.clone(),
            revision: 1,
            writable: true,
            attempted: true,
            authority: true,
            expires_at_ms: 100,
        };
        let receipt = || {
            WriteStatus::from_value(serde_json::json!({"document_id":id,"path":"a.txt","state":"saved","effect":"replaced","cleanup_incomplete":false,"error":null,"version":saved})).unwrap()
        };
        let mut record = SaveRecord {
            owner: owner.clone(),
            document: id,
            path: path.clone(),
            revision: 1,
            version: saved.clone(),
            receipt: None,
            unknown: false,
            in_flight: true,
        };
        draft.owner.connection_epoch = Uuid::new_v4();
        assert!(record.accept(receipt(), Some(&mut draft), 1));
        assert_eq!(draft.baseline, baseline);
        let mut record = SaveRecord {
            owner: owner.clone(),
            document: id,
            path,
            revision: 1,
            version: saved.clone(),
            receipt: None,
            unknown: false,
            in_flight: true,
        };
        draft.owner = owner;
        draft.revision += 1;
        assert!(record.accept(receipt(), Some(&mut draft), 1));
        assert_eq!(draft.baseline, baseline);
    }
}

impl super::Viewer<'_> {
    fn local_workspace_owner(&self, scope: Option<Id>) -> WorkspaceOwner {
        let p = self.local_workspace_project_owner();
        WorkspaceOwner {
            auth: p.auth,
            realm: p.realm,
            connection_id: p.connection_id,
            project: p.project,
            workspace: p.workspace,
            tab: p.tab,
            pane: p.pane,
            run: p.run,
            connection_epoch: p.connection_epoch,
            project_generation: p.project_generation,
            scope,
        }
    }
    fn local_workspace_project_owner(&self) -> project::ProjectOwner {
        let scope = self.connection.selection.scope;
        let pane = self.active.unwrap_or(self.connection.initial_focus);
        let run = self.panes.get(&pane).map(|entry| entry.target.run_id);
        project::ProjectOwner {
            auth: self.signals.workspace_persistent.auth,
            realm: self.signals.machine_realm,
            connection_epoch: self.connection_epoch,
            connection_id: self.connection.management_connection_id(),
            workspace: scope.workspace,
            tab: scope.tab,
            pane,
            run,
            project: self.connection.project_dir.clone(),
            project_generation: self.connection.project_generation,
        }
    }
}

impl super::Signals {
    fn update_workspace_report(&mut self) {
        let p = &self.workspace_persistent;
        let draft = p.draft.as_ref();
        let save = p.save.as_ref();
        let config = p.config.as_ref();
        let location = draft
            .map(|d| (d.owner.workspace, d.owner.tab, d.owner.pane))
            .or_else(|| save.map(|s| (s.owner.workspace, s.owner.tab, s.owner.pane)))
            .or_else(|| config.map(|c| (c.old.workspace, c.old.tab, c.old.pane)));
        let report = location.and_then(|(workspace, tab, pane)| {
            let dirty = draft.is_some_and(Draft::dirty);
            let document = save.map(|s| s.document.as_uuid());
            let operation = config.map(|c| c.operation.as_uuid());
            (dirty || document.is_some() || operation.is_some()).then_some(
                crate::view::WorkspaceExitReport {
                    workspace,
                    tab,
                    pane,
                    document,
                    operation,
                    dirty,
                },
            )
        });
        *self.workspace_report.lock().expect("workspace report lock") = report;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AdoptionKey {
    operation: sodashitsu_apps::Id,
    generation: u64,
}
impl AdoptionKey {
    fn of(record: &project::ProjectRecord) -> Self {
        Self {
            operation: record.operation,
            generation: record.generation,
        }
    }
}
#[derive(Default)]
struct AdoptionTracker {
    tried: Option<AdoptionKey>,
}
impl AdoptionTracker {
    fn begin(&mut self, key: AdoptionKey) -> bool {
        if self.tried == Some(key) {
            return false;
        }
        self.tried = Some(key);
        true
    }
    fn accepts(&self, completed: AdoptionKey, current: Option<AdoptionKey>) -> bool {
        self.tried == Some(completed) && current == Some(completed)
    }
}

struct CancellableRead<T>(tokio::task::JoinHandle<T>);
impl<T> std::ops::Deref for CancellableRead<T> {
    type Target = tokio::task::JoinHandle<T>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<T> std::ops::DerefMut for CancellableRead<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl<T> Drop for CancellableRead<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Mutation futures survive closing an overlay and are polled by both views.
#[derive(Default)]
pub(super) struct FileBackground {
    controller: files::FileController,
    pending: Option<tokio::task::JoinHandle<files::SaveResult>>,
}
pub(super) struct FileCompletion(Result<files::SaveResult, tokio::task::JoinError>);
impl FileBackground {
    pub(super) async fn poll(&mut self) -> FileCompletion {
        FileCompletion(match self.pending.as_mut() {
            Some(task) => task.await,
            None => std::future::pending().await,
        })
    }
    fn finish(
        &mut self,
        persistent: &mut WorkspacePersistent,
        completion: FileCompletion,
        owner: Option<&WorkspaceOwner>,
        now_ms: u64,
    ) {
        self.pending = None;
        match completion.0 {
            Ok(result) => {
                self.controller
                    .finish_save(persistent, result, owner, now_ms);
            }
            Err(_) => {
                self.controller.abandon_mutation(persistent);
            }
        }
    }
}
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .unwrap_or(u64::MAX)
}
impl super::Viewer<'_> {
    pub(super) fn accept_workspace_file_result(&mut self, result: FileCompletion) {
        let scope = self
            .signals
            .workspace_persistent
            .save
            .as_ref()
            .and_then(|s| s.owner.scope);
        let owner = self.local_workspace_owner(scope);
        self.signals.workspace_file.finish(
            &mut self.signals.workspace_persistent,
            result,
            Some(&owner),
            now_ms(),
        );
        self.signals.update_workspace_report();
    }
}

#[derive(Default)]
pub(super) struct ProjectBackground {
    pending: Option<
        tokio::task::JoinHandle<
            Result<
                sodashitsu_apps::ConfigOperation,
                crate::connection::local_workspace::WorkspaceError,
            >,
        >,
    >,
    generation: u64,
    submission: bool,
}
pub(super) struct ProjectResult(
    Result<
        Result<
            sodashitsu_apps::ConfigOperation,
            crate::connection::local_workspace::WorkspaceError,
        >,
        tokio::task::JoinError,
    >,
);
impl ProjectBackground {
    pub(super) async fn poll(&mut self) -> ProjectResult {
        ProjectResult(match self.pending.as_mut() {
            Some(task) => task.await,
            None => std::future::pending().await,
        })
    }
}
impl super::Viewer<'_> {
    pub(super) fn accept_workspace_project_result(&mut self, result: ProjectResult) {
        self.signals.workspace_project.pending = None;
        let owner = self.local_workspace_project_owner();
        let generation = self.signals.workspace_project.generation;
        if let Some(record) = self.signals.workspace_persistent.config.as_mut() {
            record.observe_owner(Some(&owner));
            match result.0 {
                Ok(Ok(journal)) => {
                    record.accept(generation, journal, tokio::time::Instant::now());
                }
                Ok(Err(crate::connection::local_workspace::WorkspaceError::NotSent))
                    if self.signals.workspace_project.submission =>
                {
                    record.phase = project::ProjectPhase::NotSent
                }
                Ok(Err(crate::connection::local_workspace::WorkspaceError::Rejected(code)))
                    if self.signals.workspace_project.submission =>
                {
                    record.phase = project::ProjectPhase::Known;
                    record.rejection = Some(code);
                }
                _ => record.mark_unknown(),
            }
        }
        self.signals.update_workspace_report();
    }
}
impl super::Viewer<'_> {
    pub(super) fn observe_workspace_owner(&mut self) {
        self.observe_local_work_owner();
        let owner = self.local_workspace_project_owner();
        if let Some(record) = self.signals.workspace_persistent.config.as_mut() {
            record.observe_owner(Some(&owner));
        }
        let scope = self
            .signals
            .workspace_persistent
            .draft
            .as_ref()
            .and_then(|d| d.owner.scope);
        let file_owner = self.local_workspace_owner(scope);
        if let Some(draft) = self.signals.workspace_persistent.draft.as_mut() {
            if draft.owner != file_owner {
                draft.authority = false;
            }
        }
        self.signals.update_workspace_report();
    }
}

fn retire_workspace_target(
    persistent: &mut WorkspacePersistent,
    ui: &mut ui::Ui,
    observed: Option<&project::ProjectOwner>,
) {
    if let Some(draft) = persistent.draft.as_mut() {
        draft.authority = false;
    }
    if let Some(record) = persistent.config.as_mut() {
        record.observe_owner(observed);
    }
    ui.invalidate();
}

impl super::Viewer<'_> {
    fn invalidate_local_workspace(
        &mut self,
        ui: &mut ui::Ui,
        read: &mut Option<CancellableRead<files::ReadCompletion>>,
        adoption: &mut Option<(
            AdoptionKey,
            CancellableRead<Option<sodashitsu_apps::ProjectCatalog>>,
        )>,
        invalid: &mut bool,
        boundary: &mut bool,
        observed: Option<&project::ProjectOwner>,
    ) {
        *invalid = true;
        *read = None;
        if observed.is_none() {
            *adoption = None;
        }
        self.signals.workspace_file.controller.retire_read();
        retire_workspace_target(&mut self.signals.workspace_persistent, ui, observed);
        self.signals.local_workspace_keys.clear();
        if let Some(input) = self.signals.input.as_mut() {
            input.quarantine_batch_tail();
            input.suspend_input();
        }
        self.signals.update_workspace_report();
        *boundary = true;
    }
}

impl super::Viewer<'_> {
    pub(super) async fn local_workspace_restore(
        &mut self,
        original: Option<sodashitsu_protocol::pane_invocation::Target>,
        tab: Uuid,
        heartbeat: &mut tokio::time::Interval,
    ) -> Result<Option<super::Exit>, super::Error> {
        if let Some(input) = self.signals.input.as_mut() {
            input.suspend_input();
        }
        let endpoint = self.endpoint;
        let session = self.session;
        let future =
            tokio::time::timeout(super::RECONNECT_TIME, endpoint.connect_tab(tab, session));
        tokio::pin!(future);
        let mut next = loop {
            tokio::select! {
                biased;
                event = self.paused_overlay_event(heartbeat) => if let super::OverlayEvent::Exit(exit) = event? { return Ok(Some(exit)); },
                result = &mut future => break result.map_err(|_| super::Error::ReconnectTimeout)??,
            }
        };
        let same = original.is_some_and(|target| next.targets().any(|current| current == target));
        if same {
            next.initial_focus = original.unwrap().pane_id;
        }
        self.signals.local_workspace_keys.clear();
        self.display_tab(next, false, !same).await
    }
}
impl super::Viewer<'_> {
    pub(super) async fn local_workspace_recover(
        &mut self,
        original: Option<sodashitsu_protocol::pane_invocation::Target>,
        tab: Uuid,
    ) -> Result<Option<super::Exit>, super::Error> {
        if let Some(draft) = self.signals.workspace_persistent.draft.as_mut() {
            draft.authority = false;
        }
        if let Some(record) = self.signals.workspace_persistent.config.as_mut() {
            record.observe_owner(None);
            record.mark_unknown();
        }
        self.signals.update_workspace_report();
        if let Some(input) = self.signals.input.as_mut() {
            input.begin_switch();
        }
        self.signals.local_workspace_keys.clear();
        self.overlay_restore_by = None;
        let endpoint = self.endpoint;
        let session = self.session;
        let mut replacement = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                replacement = Some(
                    tokio::time::timeout(
                        super::RECONNECT_TIME,
                        super::retry_transport(async || endpoint.connect_tab(tab, session).await),
                    )
                    .await
                    .map_err(|_| super::Error::ReconnectTimeout)??,
                );
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let mut next = replacement.ok_or(crate::connection::Error::Protocol)?;
        let same = original.is_some_and(|target| next.targets().any(|current| current == target));
        if same {
            next.initial_focus = original.unwrap().pane_id;
        }
        self.display_tab(next, false, !same).await
    }
}
impl super::Viewer<'_> {
    pub(super) async fn show_local_workspace(
        &mut self,
    ) -> Result<Option<super::Exit>, super::Error> {
        use crate::input::{LocalWorkspaceKey, Overlay};
        use ui::Intent;
        let original = self
            .active
            .and_then(|id| self.panes.get(&id))
            .map(|p| p.target);
        let mut initial = self.local_workspace_project_owner();
        let tab = initial.tab;
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        let mut heartbeat = super::overlay_heartbeat();
        let mut ui = ui::Ui::new(initial.project.clone());
        let mut read: Option<CancellableRead<files::ReadCompletion>> = None;
        let mut read_line = None;
        let mut adoption: Option<(
            AdoptionKey,
            CancellableRead<Option<sodashitsu_apps::ProjectCatalog>>,
        )> = None;
        let mut adoption_tracker = AdoptionTracker::default();
        let mut first = true;
        let mut boundary = true;
        let mut invalid = false;
        let mut initial_list = initial.project.is_some();
        loop {
            let current = self.local_workspace_project_owner();
            if !invalid && current != initial {
                self.invalidate_local_workspace(
                    &mut ui,
                    &mut read,
                    &mut adoption,
                    &mut invalid,
                    &mut boundary,
                    Some(&current),
                );
            }
            if self.signals.workspace_project.pending.is_none() {
                if let Some(record) = self.signals.workspace_persistent.config.as_mut() {
                    let now = tokio::time::Instant::now();
                    if record.poll_due(now)
                        && record.old.auth == current.auth
                        && record.old.realm == current.realm
                        && record.old.connection_id == current.connection_id
                        && record.old.connection_epoch == current.connection_epoch
                    {
                        record.record_poll(now);
                        let endpoint = self.endpoint;
                        let session = self.session.to_owned();
                        let id = record.operation;
                        let deadline = record.deadline();
                        let connection = current.connection_id;
                        self.signals.workspace_project.generation = record.generation;
                        self.signals.workspace_project.submission = false;
                        self.signals.workspace_project.pending = Some(tokio::spawn(async move {
                            tokio::time::timeout_at(
                                deadline,
                                endpoint.workspace_operation(&session, connection, id),
                            )
                            .await
                            .unwrap_or(Err(
                                crate::connection::local_workspace::WorkspaceError::Unknown,
                            ))
                        }));
                    }
                }
            }
            let record_key = self
                .signals
                .workspace_persistent
                .config
                .as_ref()
                .map(AdoptionKey::of);
            if adoption
                .as_ref()
                .is_some_and(|(key, _)| Some(*key) != record_key)
            {
                adoption = None;
            }
            if invalid && adoption.is_none() {
                if let Some(record) = self.signals.workspace_persistent.config.as_ref() {
                    if record
                        .journal
                        .as_ref()
                        .and_then(sodashitsu_apps::ConfigOperation::project_completion)
                        .is_some()
                        && current.project == record.desired
                        && record.old.auth == current.auth
                        && record.old.realm == current.realm
                        && record.old.connection_epoch == current.connection_epoch
                        && record.old.connection_id == current.connection_id
                        && adoption_tracker.tried != Some(AdoptionKey::of(record))
                    {
                        let key = AdoptionKey::of(record);
                        adoption_tracker.begin(key);
                        let endpoint = self.endpoint;
                        let session = self.session.to_owned();
                        let workspace = current.workspace;
                        let connection = current.connection_id;
                        let desired = record.desired.clone();
                        adoption = Some((
                            key,
                            CancellableRead(tokio::spawn(async move {
                                tokio::time::timeout(std::time::Duration::from_secs(15), async {
                                    let actual =
                                        endpoint.git_project(&session, workspace).await.ok()?;
                                    if actual != desired {
                                        return None;
                                    }
                                    let id = sodashitsu_apps::Id::from_uuid(workspace).ok()?;
                                    endpoint
                                        .workspace_catalog(&session, connection, id)
                                        .await
                                        .ok()
                                })
                                .await
                                .ok()
                                .flatten()
                            })),
                        ));
                    }
                }
            }
            if initial_list && !invalid {
                initial_list = false;
                let owner = self.local_workspace_owner(None);
                if let (Some(project), Some(plan)) = (
                    current.project.clone(),
                    self.signals.workspace_file.controller.begin_read(
                        &owner,
                        current.project.clone().unwrap_or_default(),
                        files::ReadKind::List(
                            sodashitsu_workspace_files::RelativePath::parse("").unwrap(),
                        ),
                    ),
                ) {
                    let endpoint = self.endpoint;
                    let session = self.session.to_owned();
                    let _ = project;
                    ui.loading = true;
                    read = Some(CancellableRead(tokio::spawn(plan.run(endpoint, session))));
                }
            }
            let p = &self.signals.workspace_persistent;
            let mut record_rows = Vec::new();
            if let Some(save) = &p.save {
                let state = save
                    .receipt
                    .as_ref()
                    .map(|r| {
                        format!(
                            "{:?} effect={:?} cleanup={} error={:?}",
                            r.state(),
                            r.effect(),
                            r.cleanup_incomplete(),
                            r.error()
                        )
                    })
                    .unwrap_or_else(|| {
                        if save.unknown {
                            "unknown".into()
                        } else {
                            "submitting".into()
                        }
                    });
                record_rows.push(format!("Save {} {}", save.document, state));
            }
            if let Some(config) = &p.config {
                record_rows.push(format!(
                    "Project {} {:?} {}",
                    config.operation,
                    config.phase,
                    config.rejection.as_deref().unwrap_or("")
                ));
            }
            ui.set_record_rows(record_rows);
            if ui.page == ui::Page::Records {
                if let Some(draft) = p.draft.as_ref() {
                    ui.notice = format!(
                        "Draft workspace {} / {}{}",
                        draft.owner.workspace,
                        draft.path.as_str(),
                        if draft.dirty() { " (unsaved)" } else { "" }
                    );
                }
            }
            let size = self.terminal.size().map_err(|_| super::Error::TerminalIo)?;
            let frame = render::frame(
                size,
                self.cursor_mode,
                &ui.heading(&self.connection.workspace_label, current.workspace),
                ui.help(),
                &ui.notice,
                &ui.rows(),
                ui.selected(),
                if ui.editor_visible() {
                    self.signals
                        .workspace_persistent
                        .draft
                        .as_ref()
                        .map(|d| &d.editor)
                } else {
                    None
                },
                &mut ui.scroll,
            );
            let exit = if first || boundary {
                first = false;
                boundary = false;
                self.write_overlay(&frame, Overlay::LocalWorkspace).await?
            } else {
                self.write(&frame, None).await?
            };
            if exit.is_some() {
                if let Some(task) = read.take() {
                    task.abort();
                }
                self.signals.workspace_file.controller.cancel_read();
                return Ok(exit);
            }
            let keys = std::mem::take(&mut self.signals.local_workspace_keys);
            if !keys.is_empty() {
                for key in keys {
                    if size.columns < 12 || size.rows < 5 {
                        if !matches!(&key, LocalWorkspaceKey::Cancel)
                            && !matches!(&key, LocalWorkspaceKey::Key(v) if v == b"\x12")
                        {
                            continue;
                        }
                    }
                    let locked = invalid
                        || self
                            .signals
                            .workspace_persistent
                            .save
                            .as_ref()
                            .is_some_and(SaveRecord::unresolved);
                    let busy = self.signals.workspace_file.pending.is_some()
                        || self.signals.workspace_project.pending.is_some();
                    let step = ui.key(
                        key,
                        self.signals.workspace_persistent.draft.as_mut(),
                        locked,
                        busy,
                        size.rows.saturating_sub(4),
                    );
                    self.signals.update_workspace_report();
                    if step.boundary {
                        if let Some(task) = read.take() {
                            task.abort();
                            self.signals.workspace_file.controller.cancel_read();
                            ui.loading = false;
                        }
                        if let Some(input) = self.signals.input.as_mut() {
                            input.quarantine_batch_tail();
                        }
                        boundary = true;
                    }
                    match step.intent {
                        Some(Intent::Close) => {
                            if let Some(task) = read.take() {
                                task.abort();
                            }
                            self.signals.workspace_file.controller.cancel_read();
                            return self
                                .local_workspace_restore(original, tab, &mut heartbeat)
                                .await;
                        }
                        Some(Intent::Quit) => {
                            if let Some(task) = read.take() {
                                task.abort();
                            }
                            self.signals.workspace_file.controller.cancel_read();
                            return Ok(Some(super::Exit::Quit));
                        }
                        Some(Intent::Discard) => {
                            if let Some(d) = self.signals.workspace_persistent.draft.as_mut() {
                                if let Some(e) = Editor::new(d.original.clone()) {
                                    d.editor = e;
                                    d.changed();
                                }
                            }
                            self.signals.update_workspace_report();
                        }
                        Some(Intent::DiscardRecord) => {
                            self.signals.workspace_persistent.draft = None;
                            self.signals.update_workspace_report();
                        }
                        Some(Intent::CancelRead) => {
                            if let Some(task) = read.take() {
                                task.abort();
                            }
                            self.signals.workspace_file.controller.cancel_read();
                            ui.loading = false;
                        }
                        Some(Intent::Records) | None => {}
                        Some(Intent::Save) => {
                            let (verified, exit) = self
                                .local_workspace_verify_run(&current, &mut heartbeat)
                                .await?;
                            if exit.is_some() {
                                return Ok(exit);
                            }
                            if let Err(error) = verified {
                                if matches!(error, crate::connection::local_workspace::WorkspaceError::TargetChanged) {
                                    self.invalidate_local_workspace(&mut ui, &mut read, &mut adoption, &mut invalid, &mut boundary, None);
                                } else { ui.notice = "Cannot verify target; save not sent".into(); }
                                continue;
                            }
                            let scope = self
                                .signals
                                .workspace_persistent
                                .draft
                                .as_ref()
                                .and_then(|d| d.owner.scope);
                            let owner = self.local_workspace_owner(scope);
                            if let Some(plan) = self.signals.workspace_file.controller.begin_save(
                                &mut self.signals.workspace_persistent,
                                &owner,
                                now_ms(),
                            ) {
                                let endpoint = self.endpoint;
                                let session = self.session.to_owned();
                                self.signals.workspace_file.pending =
                                    Some(tokio::spawn(plan.run(endpoint, session)));
                                self.signals.update_workspace_report();
                            } else {
                                ui.notice = "Save unavailable".into();
                            }
                        }
                        Some(Intent::Status(index))
                            if index == 0 && self.signals.workspace_persistent.save.is_some() =>
                        {
                            let owner = self.local_workspace_owner(None);
                            if let Some(plan) = self
                                .signals
                                .workspace_file
                                .controller
                                .begin_status(&mut self.signals.workspace_persistent, &owner)
                            {
                                let endpoint = self.endpoint;
                                let session = self.session.to_owned();
                                self.signals.workspace_file.pending =
                                    Some(tokio::spawn(plan.run(endpoint, session)));
                            }
                        }
                        Some(Intent::Forget(index))
                            if index == 0 && self.signals.workspace_persistent.save.is_some() =>
                        {
                            self.signals
                                .workspace_file
                                .controller
                                .forget(&mut self.signals.workspace_persistent);
                            self.signals.update_workspace_report();
                        }
                        Some(Intent::List(path)) => {
                            if let Some(project) = current.project.clone() {
                                let owner = self.local_workspace_owner(None);
                                if let Some(plan) = self
                                    .signals
                                    .workspace_file
                                    .controller
                                    .begin_read(&owner, project, files::ReadKind::List(path))
                                {
                                    let endpoint = self.endpoint;
                                    let session = self.session.to_owned();
                                    ui.loading = true;
                                    read = Some(CancellableRead(tokio::spawn(
                                        plan.run(endpoint, session),
                                    )));
                                }
                            }
                        }
                        Some(Intent::Search(path, query, mode, case_sensitive)) => {
                            if let Some(project) = current.project.clone() {
                                let owner = self.local_workspace_owner(None);
                                if let Some(plan) =
                                    self.signals.workspace_file.controller.begin_read(
                                        &owner,
                                        project,
                                        files::ReadKind::Search {
                                            path,
                                            query,
                                            mode,
                                            case_sensitive,
                                        },
                                    )
                                {
                                    let endpoint = self.endpoint;
                                    let session = self.session.to_owned();
                                    ui.loading = true;
                                    read = Some(CancellableRead(tokio::spawn(
                                        plan.run(endpoint, session),
                                    )));
                                }
                            }
                        }
                        Some(Intent::Read(path, line)) => {
                            if let Some(project) = current.project.clone() {
                                let owner = self.local_workspace_owner(None);
                                if let Some(plan) = self
                                    .signals
                                    .workspace_file
                                    .controller
                                    .begin_read(&owner, project, files::ReadKind::Read(path))
                                {
                                    let endpoint = self.endpoint;
                                    let session = self.session.to_owned();
                                    ui.loading = true;
                                    read_line = line;
                                    read = Some(CancellableRead(tokio::spawn(
                                        plan.run(endpoint, session),
                                    )));
                                }
                            }
                        }
                        Some(Intent::ProjectSet(desired)) => {
                            if self
                                .signals
                                .workspace_persistent
                                .config
                                .as_ref()
                                .is_some_and(project::ProjectRecord::unresolved)
                                || self.signals.workspace_project.pending.is_some()
                            {
                                ui.notice = "Check or forget the existing project operation".into();
                                continue;
                            }
                            if current.project == desired {
                                ui.notice = "Project already matches".into();
                                continue;
                            }
                            let started = tokio::time::Instant::now();
                            let deadline = started + project::OPERATION_TIMEOUT;
                            let workspace = sodashitsu_apps::Id::from_uuid(current.workspace)
                                .map_err(|_| crate::connection::Error::Protocol)?;
                            let operation = sodashitsu_apps::Id::new()
                                .map_err(|_| crate::connection::Error::Protocol)?;
                            let endpoint = self.endpoint;
                            let session = self.session;
                            let catalog = endpoint.workspace_catalog(
                                session,
                                current.connection_id,
                                workspace,
                            );
                            tokio::pin!(catalog);
                            let catalog = loop {
                                tokio::select! { biased;
                                    event = self.paused_overlay_event(&mut heartbeat) => {
                                        if let super::OverlayEvent::Exit(exit) = event? { return Ok(Some(exit)); }
                                        if self.local_workspace_project_owner() != current { break None; }
                                    }
                                    _ = tokio::time::sleep_until(deadline) => break None,
                                    result = &mut catalog => break result.ok(),
                                }
                            };
                            let Some(catalog) = catalog else {
                                ui.notice = "Cannot verify project catalog".into();
                                continue;
                            };
                            let Some(mut record) = project::ProjectRecord::new(
                                self.signals.workspace_project.generation.wrapping_add(1),
                                operation,
                                current.clone(),
                                desired.clone(),
                                &catalog,
                                started,
                            ) else {
                                ui.notice = "Project unchanged or target invalid".into();
                                continue;
                            };
                            let (verified, exit) = self
                                .local_workspace_verify_run(&current, &mut heartbeat)
                                .await?;
                            if exit.is_some() {
                                return Ok(exit);
                            }
                            if let Err(error) = verified {
                                if matches!(error, crate::connection::local_workspace::WorkspaceError::TargetChanged) {
                                    self.invalidate_local_workspace(&mut ui, &mut read, &mut adoption, &mut invalid, &mut boundary, None);
                                } else { ui.notice = "Cannot verify target; project not sent".into(); }
                                continue;
                            }
                            if !record.preflight(
                                &self.local_workspace_project_owner(),
                                tokio::time::Instant::now(),
                            ) {
                                ui.notice =
                                    "Target changed or deadline expired; project not sent".into();
                                continue;
                            }
                            let body = serde_json::json!({"operation_id":operation,"expected_revision":catalog.source_revision().get(),"change":{"kind":"set_project","workspace_id":workspace,"project_dir":desired}});
                            if !record.mark_sent() {
                                continue;
                            }
                            let generation = record.generation;
                            self.signals.workspace_persistent.config = Some(record);
                            self.signals.workspace_project.generation = generation;
                            self.signals.workspace_project.submission = true;
                            let session = self.session.to_owned();
                            let connection = current.connection_id;
                            self.signals.workspace_project.pending =
                                Some(tokio::spawn(async move {
                                    tokio::time::timeout_at(
                                        deadline,
                                        endpoint.workspace_config(
                                            &session, connection, operation, body,
                                        ),
                                    )
                                    .await
                                    .unwrap_or(Err(
                                        crate::connection::local_workspace::WorkspaceError::Unknown,
                                    ))
                                }));
                            self.signals.update_workspace_report();
                            ui.notice = "Project change submitted; check records".into();
                        }
                        Some(Intent::Status(index)) => {
                            let offset =
                                usize::from(self.signals.workspace_persistent.save.is_some());
                            if index == offset && self.signals.workspace_project.pending.is_none() {
                                if let Some(record) = self
                                    .signals
                                    .workspace_persistent
                                    .config
                                    .as_ref()
                                    .filter(|r| {
                                        r.old.auth == current.auth && r.old.realm == current.realm
                                    })
                                {
                                    let endpoint = self.endpoint;
                                    let session = self.session.to_owned();
                                    let operation = record.operation;
                                    self.signals.workspace_project.generation = record.generation;
                                    self.signals.workspace_project.submission = false;
                                    let connection = current.connection_id;
                                    self.signals.workspace_project.pending = Some(tokio::spawn(
                                        async move {
                                            tokio::time::timeout(std::time::Duration::from_secs(15), endpoint.workspace_operation(&session, connection, operation)).await.unwrap_or(Err(crate::connection::local_workspace::WorkspaceError::Unknown))
                                        },
                                    ));
                                }
                            }
                        }
                        Some(Intent::Forget(index)) => {
                            let offset =
                                usize::from(self.signals.workspace_persistent.save.is_some());
                            if index == offset && self.signals.workspace_project.pending.is_none() {
                                self.signals.workspace_persistent.config = None;
                                self.signals.update_workspace_report();
                            }
                        }
                    }
                    if step.boundary {
                        break;
                    }
                }
                continue;
            }
            let poll_project = self.signals.workspace_project.pending.is_none()
                && self
                    .signals
                    .workspace_persistent
                    .config
                    .as_ref()
                    .is_some_and(|r| r.unresolved() && tokio::time::Instant::now() < r.deadline());
            tokio::select! {
                biased;
                event = self.paused_overlay_event(&mut heartbeat) => match event {
                    Ok(super::OverlayEvent::Exit(exit)) => { if let Some(task) = read.take() { task.abort(); } self.signals.workspace_file.controller.cancel_read(); return Ok(Some(exit)); },
                    Ok(_) => {},
                    Err(super::Error::Connection(crate::connection::Error::Transport)) => { if let Some(task) = read.take() { task.abort(); } self.signals.workspace_file.controller.cancel_read(); return self.local_workspace_recover(original, tab).await; },
                    Err(error) => return Err(error),
                },
                _ = tokio::time::sleep(std::time::Duration::from_millis(200)), if poll_project => {},
                result = async { match adoption.as_mut() { Some((_, task)) => Some((&mut task.0).await), None => std::future::pending().await } } => {
                    let completed = adoption.take().map(|(key, _)| key);
                    let current = self.local_workspace_project_owner();
                    if let (Some(completed), Some(Ok(Some(catalog)))) = (completed, result) {
                        if self.signals.workspace_persistent.config.as_ref().is_some_and(|record| adoption_tracker.accepts(completed, Some(AdoptionKey::of(record))) && record.may_adopt(&current, &catalog)) {
                            initial = current.clone(); invalid = false; ui.set_project(current.project.clone());
                            initial_list = current.project.is_some(); boundary = true;
                            ui.notice = "Project confirmed".into();
                        } else { ui.notice = "Project result recorded; confirm current target".into(); }
                    } else { ui.notice = "Project result recorded; confirm current target".into(); }
                }
                result = async { match read.as_mut() { Some(task) => Some((&mut task.0).await), None => std::future::pending().await } } => {
                    read = None; ui.loading = false;
                    if let Some(Ok(result)) = result {
                        let owner = self.local_workspace_owner(None);
                        match self.signals.workspace_file.controller.finish_read(result, Some(&owner), now_ms()) {
                            Ok(Some(ready)) => match &ready.result {
                                files::ReadResult::List(reply) => ui.set_list(reply),
                                files::ReadResult::Search(reply) => ui.set_search(reply),
                                files::ReadResult::Read(_) => {
                                    if let Some(mut draft) = ready.into_draft(self.signals.workspace_persistent.draft.as_ref(), now_ms()) { ui.set_viewer(read_line.take(), &mut draft); self.signals.workspace_persistent.draft = Some(draft); self.signals.update_workspace_report(); }
                                }
                            },
                            Ok(None) => {},
                            Err(crate::connection::local_workspace::WorkspaceError::TargetChanged) => self.invalidate_local_workspace(&mut ui, &mut read, &mut adoption, &mut invalid, &mut boundary, None),
                            Err(_) => ui.notice = "Read failed".into(),
                        }
                    } else { ui.notice = "Read cancelled".into(); }
                }
            }
        }
    }
}
impl super::Viewer<'_> {
    async fn local_workspace_verify_run(
        &mut self,
        expected: &project::ProjectOwner,
        heartbeat: &mut tokio::time::Interval,
    ) -> Result<
        (
            Result<(), crate::connection::local_workspace::WorkspaceError>,
            Option<super::Exit>,
        ),
        super::Error,
    > {
        let endpoint = self.endpoint;
        let session = self.session;
        let target = expected
            .run
            .map(|run_id| sodashitsu_protocol::pane_invocation::Target {
                pane_id: expected.pane,
                run_id,
            });
        let future = endpoint.verify_git_run(session, expected.pane, target);
        tokio::pin!(future);
        loop {
            tokio::select! {
                biased;
                event = self.paused_overlay_event(heartbeat) => {
                    if let super::OverlayEvent::Exit(exit) = event? { return Ok((Err(crate::connection::local_workspace::WorkspaceError::Unknown), Some(exit))); }
                    if self.local_workspace_project_owner() != *expected { return Ok((Err(crate::connection::local_workspace::WorkspaceError::TargetChanged), None)); }
                }
                result = &mut future => {
                    let verified = if self.local_workspace_project_owner() != *expected {
                        Err(crate::connection::local_workspace::WorkspaceError::TargetChanged)
                    } else { files::classify_run(result) };
                    return Ok((verified, None));
                },
            }
        }
    }
}
