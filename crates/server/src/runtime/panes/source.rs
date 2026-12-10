use crate::runtime::{
    Error, Result,
    lifecycle::{Clients, Status},
};
use serde_json::json;
use sodashitsu_domain::SessionDocument;
use sodashitsu_extension_host::controller::{
    ControllerLink,
    model::{Pane, SessionSnapshot, Workspace},
};
use std::sync::{
    Arc, Mutex, RwLock,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::watch;

const MAX_SOURCE_REVISION: u64 = sodashitsu_apps::limits::SOURCE_REVISION_MAX;
mod instances;
mod workspaces;
struct DocumentState {
    document: Arc<SessionDocument>,
    revision: u64,
    instances: instances::Versions,
    workspaces: workspaces::Versions,
}
struct Inner {
    current: RwLock<DocumentState>,
    publisher: Mutex<Option<ControllerLink>>,
    changed: watch::Sender<Arc<SessionDocument>>,
    publishing: AtomicBool,
}
struct Publishing<'a>(&'a AtomicBool);
impl<'a> Publishing<'a> {
    fn begin(flag: &'a AtomicBool) -> Self {
        flag.store(true, Ordering::Release);
        Self(flag)
    }
}
impl Drop for Publishing<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
/// Hubだけが現在documentを更新する。拡張の同期scope公開を先に完了する。
#[derive(Clone)]
pub(in crate::runtime) struct Source(Arc<Inner>);
impl Source {
    pub(in crate::runtime) fn new(document: Arc<SessionDocument>) -> Self {
        let instances = instances::next(&document, &Default::default(), 1);
        let workspaces = workspaces::next(&document, &Default::default(), 1);
        let (changed, _) = watch::channel(document.clone());
        Self(Arc::new(Inner {
            current: RwLock::new(DocumentState {
                document,
                revision: 1,
                instances,
                workspaces,
            }),
            publisher: Mutex::new(None),
            changed,
            publishing: AtomicBool::new(false),
        }))
    }
    pub(in crate::runtime) fn current(&self) -> Result<Arc<SessionDocument>> {
        self.current_with_revision().map(|(document, _)| document)
    }
    /// Both values come from one read. A revision is not a connection grant.
    pub(in crate::runtime) fn current_with_revision(&self) -> Result<(Arc<SessionDocument>, u64)> {
        self.0
            .current
            .read()
            .map(|state| (state.document.clone(), state.revision))
            .map_err(|_| Error::Internal)
    }
    /// Make a nonblocking effect against the currently published native pane
    /// document. Callers must not consult the separate extension registry here.
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn with_current_document<T>(
        &self,
        operation: impl FnOnce(&SessionDocument) -> T,
    ) -> Result<T> {
        let current = self.0.current.read().map_err(|_| Error::Internal)?;
        Ok(operation(&current.document))
    }

    pub(in crate::runtime) fn changed(&self) -> watch::Receiver<Arc<SessionDocument>> {
        self.0.changed.subscribe()
    }
    /// Same-read snapshot plus the last ownership change for this instance.
    /// Unrelated focus/layout publications do not advance this version.
    pub(in crate::runtime) fn instance_version(
        &self,
        instance: uuid::Uuid,
    ) -> Result<(Arc<SessionDocument>, u64)> {
        let current = self.0.current.read().map_err(|_| Error::Internal)?;
        let epoch = current
            .instances
            .get(&instance)
            .ok_or(Error::NotFound)?
            .epoch;
        Ok((current.document.clone(), epoch))
    }
    /// Same-read project-only epoch; unrelated focus/layout cannot expire it.
    pub(in crate::runtime) fn workspace_version(
        &self,
        workspace: uuid::Uuid,
    ) -> Result<(Arc<SessionDocument>, u64)> {
        let current = self.0.current.read().map_err(|_| Error::Internal)?;
        let epoch = current
            .workspaces
            .get(&workspace)
            .ok_or(Error::NotFound)?
            .epoch;
        Ok((current.document.clone(), epoch))
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn command_location(
        &self,
        workspace: uuid::Uuid,
    ) -> Result<(std::path::PathBuf, u64)> {
        let current = self.0.current.read().map_err(|_| Error::Internal)?;
        let version = current.workspaces.get(&workspace).ok_or(Error::NotFound)?;
        Ok((version.command_path().into(), version.command_epoch))
    }

    /// Keep the selected command cwd current through spawn. This lock covers
    /// only the synchronous action, never persistence, collection or a reply.
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn with_command_location<T>(
        &self,
        workspace: uuid::Uuid,
        epoch: u64,
        action: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let current = self.0.current.try_read().map_err(|error| match error {
            std::sync::TryLockError::WouldBlock => Error::Busy,
            std::sync::TryLockError::Poisoned(_) => Error::Internal,
        })?;
        if current
            .workspaces
            .get(&workspace)
            .is_none_or(|version| version.command_epoch != epoch)
        {
            return Err(Error::Conflict);
        }
        action()
    }
    /// Project-scoped adoption for two workspace IDs under one Source guard.
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn with_workspace_epochs<T>(
        &self,
        scopes: &[(uuid::Uuid, u64)],
        operation: impl FnOnce(&SessionDocument) -> T,
    ) -> Result<T> {
        self.guard_workspace_epochs(scopes, Error::Conflict, operation)
    }

    // Readonly schedule observations can begin again after a publication.
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn observe_workspace<T>(
        &self,
        workspace: uuid::Uuid,
        epoch: u64,
        operation: impl FnOnce(&SessionDocument) -> T,
    ) -> Result<T> {
        self.guard_workspace_epochs(&[(workspace, epoch)], Error::Busy, operation)
    }

    #[cfg(target_os = "linux")]
    fn guard_workspace_epochs<T>(
        &self,
        scopes: &[(uuid::Uuid, u64)],
        publishing: Error,
        operation: impl FnOnce(&SessionDocument) -> T,
    ) -> Result<T> {
        let current = self.0.current.read().map_err(|_| Error::Internal)?;
        if scopes.iter().any(|(id, epoch)| {
            current
                .workspaces
                .get(id)
                .is_none_or(|version| version.epoch != *epoch)
        }) {
            return Err(Error::Conflict);
        }
        if self.0.publishing.load(Ordering::Acquire) {
            return Err(publishing);
        }
        Ok(operation(&current.document))
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn block_publication_for_test(&self) -> impl Drop + '_ {
        Publishing::begin(&self.0.publishing)
    }
    /// 呼出側はRegistry guardを先に取得する。callback内では再入/await/通知をしない。
    pub(in crate::runtime) fn with_current<T>(
        &self,
        expected: &Arc<SessionDocument>,
        operation: impl FnOnce() -> T,
    ) -> Result<T> {
        let (_, revision) = self.current_with_revision()?;
        self.with_version(expected, revision, operation)
    }
    pub(in crate::runtime) fn with_version<T>(
        &self,
        expected: &Arc<SessionDocument>,
        revision: u64,
        operation: impl FnOnce() -> T,
    ) -> Result<T> {
        let current = self.0.current.read().map_err(|_| Error::Internal)?;
        if self.0.publishing.load(Ordering::Acquire)
            || current.revision != revision
            || !Arc::ptr_eq(&current.document, expected)
        {
            return Err(Error::Conflict);
        }
        Ok(operation())
    }
    fn next_revision(&self, expected: &Arc<SessionDocument>) -> Result<u64> {
        let (_, revision) = self.current_with_revision()?;
        self.with_version(expected, revision, || {
            revision
                .checked_add(1)
                .filter(|next| *next <= MAX_SOURCE_REVISION)
                .ok_or(Error::Conflict)
        })?
    }
    /// listenerを受け付ける前に一度だけ実Controllerへ結ぶ。
    pub(in crate::runtime) fn bind_scope(&self, link: ControllerLink) -> Result<()> {
        let mut publisher = self.0.publisher.lock().map_err(|_| Error::Internal)?;
        if publisher.is_some() {
            return Err(Error::Conflict);
        }
        let current = self.current()?;
        let _publishing = Publishing::begin(&self.0.publishing);
        // document read lockを保持したままRegistryへ入らない。
        link.publish_snapshot(scope_snapshot(&current))
            .map_err(|_| Error::Unavailable)?;
        *publisher = Some(link);
        Ok(())
    }
    /// Single-owner model fixtures without a Hub. Not a product mutation route.
    #[cfg(test)]
    pub(in crate::runtime) fn publish_fixture(
        &self,
        expected: &Arc<SessionDocument>,
        document: Arc<SessionDocument>,
        clients: &Clients,
    ) -> Result<()> {
        self.publish(expected, document, clients)
    }
    pub(super) fn prepare_publish(&self, expected: &Arc<SessionDocument>) -> Result<()> {
        let publisher = self.0.publisher.lock().map_err(|_| Error::Internal)?;
        if publisher.is_none() {
            return Err(Error::Unavailable);
        }
        self.next_revision(expected).map(|_| ())
    }
    /// 呼出元は一つのHub workerだけ。保存後に同期公開し、通知はguardを抜けてから行う。
    pub(super) fn publish(
        &self,
        expected: &Arc<SessionDocument>,
        document: Arc<SessionDocument>,
        clients: &Clients,
    ) -> Result<()> {
        let publisher = self.0.publisher.lock().map_err(|_| Error::Internal)?;
        let revision = self.next_revision(expected)?;
        let (instances, workspaces) = {
            let current = self.0.current.read().map_err(|_| Error::Internal)?;
            (
                instances::next(&document, &current.instances, revision),
                workspaces::next(&document, &current.workspaces, revision),
            )
        };
        let link = publisher.as_ref().ok_or(Error::Unavailable)?;
        let publishing = Publishing::begin(&self.0.publishing);
        if link.publish_snapshot(scope_snapshot(&document)).is_err()
            && clients.status() != Status::Stopping
        {
            return Err(Error::Unavailable);
        }
        // 停止中は全grantが閉じている。受理済み保存の完了だけを現在documentへ反映する。
        {
            let mut current = self.0.current.write().map_err(|_| Error::Internal)?;
            if !Arc::ptr_eq(&current.document, expected)
                || current.revision.checked_add(1) != Some(revision)
            {
                return Err(Error::Conflict);
            }
            *current = DocumentState {
                document: document.clone(),
                revision,
                instances,
                workspaces,
            };
        }
        // Invalidate resize ownership for every topology publication, even if
        // an owner only observes the latest of several coalesced watch updates.
        let pane_tabs = document
            .snapshot()
            .workspaces
            .iter()
            .flat_map(|workspace| &workspace.tabs)
            .flat_map(|tab| tab.panes.iter().map(move |pane| (pane.id, tab.id)))
            .collect();
        clients.themes.reconcile_tabs(&pane_tabs);
        drop(publishing);
        drop(publisher);
        self.0.changed.send_replace(document);
        Ok(())
    }
}
pub(in crate::runtime) fn scope_snapshot(document: &SessionDocument) -> SessionSnapshot {
    let mut result = SessionSnapshot::default();
    for workspace in &document.snapshot().workspaces {
        result.workspaces.push(Workspace {
            id: workspace.id.to_string(),
            cwd: workspace.cwd.clone(),
            project_dir: workspace.project_dir.clone(),
        });
        for tab in &workspace.tabs {
            for pane in &tab.panes {
                let views: Vec<_> = tab
                    .views
                    .iter()
                    .filter(|view| view.pane_id == pane.id)
                    .collect();
                result.panes.push(Pane {
                    id: pane.id.to_string(),
                    workspace_id: workspace.id.to_string(),
                    value: json!({"id":pane.id,"workspaceId":workspace.id,"tabId":tab.id,
                        "label":pane.label,"content":pane.content,"project_dir":workspace.project_dir,"views":views}),
                });
            }
        }
    }
    result
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use sodashitsu_domain::{Snapshot, Workspace as DomainWorkspace};
    use sodashitsu_extension_host::controller::{
        Controller, Options,
        ports::{BusinessError, Features, HandlerFuture, NoServices, Ports, RunContext},
    };
    use std::{os::unix::fs::PermissionsExt, time::Duration};
    struct Capture {
        base: NoServices,
        ready: Mutex<Option<tokio::sync::oneshot::Sender<RunContext>>>,
    }
    impl Ports for Capture {
        fn features(&self, context: &RunContext) -> std::result::Result<Features, BusinessError> {
            if let Some(ready) = self.ready.lock().unwrap().take() {
                let _ = ready.send(context.clone());
            }
            self.base.features(context)
        }
        fn handle<'a>(
            &'a self,
            context: &'a RunContext,
            request: &'a sodashitsu_extension_host::request::Request,
        ) -> HandlerFuture<'a> {
            self.base.handle(context, request)
        }
    }
    fn controller(directory: &std::path::Path) -> Controller {
        Controller::new(Options::new(
            directory.to_owned(),
            directory.to_owned(),
            directory.to_owned(),
        ))
        .unwrap()
    }
    #[test]
    fn source_document_and_revision_advance_together_and_reject_old_or_fabricated_versions() {
        let initial = Arc::new(SessionDocument::empty(0));
        let source = Source::new(initial.clone());
        let path = std::env::temp_dir().join(format!(
            "soda-source-version-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let c = controller(&path);
        source.bind_scope(c.link()).unwrap();
        let (first, revision) = source.current_with_revision().unwrap();
        assert!(Arc::ptr_eq(&first, &initial));
        assert_eq!(revision, 1);
        let mut changed = source.changed();
        let next = Arc::new(SessionDocument::empty(1));
        source
            .publish(&initial, next.clone(), &Clients::new())
            .unwrap();
        let (current, now) = source.current_with_revision().unwrap();
        assert!(Arc::ptr_eq(&current, &next));
        assert_eq!(now, 2);
        assert!(changed.has_changed().unwrap());
        assert!(Arc::ptr_eq(&changed.borrow_and_update(), &current));
        assert_eq!(
            source.with_version(&initial, 1, || 42),
            Err(Error::Conflict)
        );
        assert_eq!(
            source.with_version(&current, 1, || 42),
            Err(Error::Conflict)
        );
        assert_eq!(
            source.with_version(&Arc::new(SessionDocument::empty(1)), now, || 42),
            Err(Error::Conflict)
        );
        assert_eq!(source.with_version(&current, now, || 42), Ok(42));
        let fence = Publishing::begin(&source.0.publishing);
        assert_eq!(
            source.with_version(&current, now, || 42),
            Err(Error::Conflict)
        );
        drop(fence);
        assert_eq!(source.with_version(&current, now, || 42), Ok(42));
        c.stop_now();
    }
    #[test]
    fn exhausted_source_revision_is_rejected_before_save_or_scope_publication() {
        let initial = Arc::new(SessionDocument::empty(0));
        let source = Source::new(initial.clone());
        let path = std::env::temp_dir().join(format!(
            "soda-source-version-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let c = controller(&path);
        source.bind_scope(c.link()).unwrap();
        source.0.current.write().unwrap().revision = MAX_SOURCE_REVISION;
        let changed = source.changed();
        assert_eq!(source.prepare_publish(&initial), Err(Error::Conflict));
        assert_eq!(
            source.publish(
                &initial,
                Arc::new(SessionDocument::empty(1)),
                &Clients::new()
            ),
            Err(Error::Conflict)
        );
        let (current, revision) = source.current_with_revision().unwrap();
        assert!(Arc::ptr_eq(&current, &initial));
        assert_eq!(revision, MAX_SOURCE_REVISION);
        assert!(!changed.has_changed().unwrap());
        c.stop_now();
    }
    #[test]
    fn current_scope_contains_explicit_project_content_and_only_real_anchor_views() {
        use sodashitsu_domain::{AppBinding, PaneContent, ViewBinding, ViewPlacement, ViewTarget};
        let mut w = DomainWorkspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let project = std::env::temp_dir().to_str().unwrap().to_owned();
        w.project_dir = Some(project.clone());
        let pane = w.tabs[0].panes[0].id;
        let binding = AppBinding {
            id: sodashitsu_domain::new_id().unwrap(),
            extension_key: "opaque:app".into(),
        };
        w.tabs[0].panes[0].content = PaneContent::App {
            binding: binding.clone(),
        };
        let view = ViewBinding {
            id: sodashitsu_domain::new_id().unwrap(),
            extension_key: "opaque:view".into(),
            view_id: "side".into(),
            target: ViewTarget::Tab,
            pane_id: pane,
            placement: ViewPlacement::Float,
        };
        w.tabs[0].views.push(view.clone());
        let mut s = Snapshot::empty(0);
        s.workspaces.push(w);
        let doc = SessionDocument::new(s).unwrap();
        let split = doc
            .plan(
                sodashitsu_domain::Edit::SplitPane {
                    pane_id: pane,
                    direction: sodashitsu_domain::Direction::Right,
                    ratio: 0.5,
                    cwd: "/tmp".into(),
                    shell: "/bin/sh".into(),
                },
                1,
            )
            .unwrap();
        let second = split.added[0].id;
        let doc = split
            .document
            .plan_app(
                sodashitsu_domain::AppEdit::AddView {
                    tab_id: split.document.snapshot().workspaces[0].tabs[0].id,
                    pane_id: second,
                    target: ViewTarget::Pane,
                    placement: ViewPlacement::Right,
                    extension_key: "opaque:other".into(),
                    view_id: "other".into(),
                },
                2,
            )
            .unwrap()
            .document;
        let other = doc.snapshot().workspaces[0].tabs[0].views[1].clone();
        let scope = scope_snapshot(&doc);
        assert_eq!(scope.workspaces[0].project_dir, Some(project.clone()));
        let folder = scope.workspaces[0].folder();
        assert!(folder.explicit_project);
        assert_eq!(folder.path, project);
        let value = &scope.panes[0].value;
        assert_eq!(value["content"], json!({"kind":"app","binding":binding}));
        assert_eq!(value["project_dir"], project);
        assert_eq!(value["views"], json!([view]));
        assert_eq!(scope.panes[1].value["views"], json!([other]));
        assert!(value.get("cwd").is_none() && value.get("shell").is_none());
        let mut none = doc.into_snapshot();
        none.workspaces[0].project_dir = None;
        let scope = scope_snapshot(&SessionDocument::new(none).unwrap());
        assert!(!scope.workspaces[0].folder().explicit_project);
        assert_eq!(scope.workspaces[0].folder().path, "/tmp");
    }
    #[test]
    fn source_rejects_unbound_publication_and_equal_but_distinct_documents() {
        let initial = Arc::new(SessionDocument::empty(0));
        let source = Source::new(initial.clone());
        assert_eq!(source.prepare_publish(&initial), Err(Error::Unavailable));
        assert_eq!(
            source.publish(
                &initial,
                Arc::new(SessionDocument::empty(1)),
                &Clients::new()
            ),
            Err(Error::Unavailable)
        );
        assert_eq!(
            source.with_current(&Arc::new(SessionDocument::empty(0)), || panic!(
                "different Arc"
            )),
            Err(Error::Conflict)
        );
        assert!(Arc::ptr_eq(&source.current().unwrap(), &initial));
        source
            .with_current(&initial, || {
                assert!(matches!(
                    source.0.current.try_write(),
                    Err(std::sync::TryLockError::WouldBlock)
                ));
            })
            .unwrap();
        assert!(source.0.current.try_write().is_ok());
        let publishing = Publishing::begin(&source.0.publishing);
        assert_eq!(
            source.with_current(&initial, || panic!("partially published scope")),
            Err(Error::Conflict)
        );
        drop(publishing);
        assert_eq!(source.with_current(&initial, || 42), Ok(42));
    }
    #[test]
    fn scope_binding_is_once_only_and_never_keeps_controller_alive() {
        let path = std::env::temp_dir().join(format!(
            "soda-source-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let source = Source::new(Arc::new(SessionDocument::empty(0)));
        let c = controller(&path);
        source.bind_scope(c.link()).unwrap();
        assert_eq!(source.bind_scope(c.link()), Err(Error::Conflict));
        let current = source.current().unwrap();
        let mut changed = source.changed();
        drop(c);
        assert_eq!(
            source.publish(
                &current,
                Arc::new(SessionDocument::empty(1)),
                &Clients::new()
            ),
            Err(Error::Unavailable)
        );
        assert!(Arc::ptr_eq(&source.current().unwrap(), &current));
        assert!(!changed.has_changed().unwrap());
        assert!(Arc::ptr_eq(&changed.borrow_and_update(), &current));
    }
    #[test]
    fn stopping_accepts_only_document_completion_while_running_or_fault_rejects_dead_scope() {
        let path = std::env::temp_dir().join(format!(
            "soda-source-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let source = Source::new(Arc::new(SessionDocument::empty(0)));
        let c = controller(&path);
        source.bind_scope(c.link()).unwrap();
        c.stop_now();
        let current = source.current().unwrap();
        let next = Arc::new(SessionDocument::empty(1));
        let clients = Clients::new();
        assert_eq!(
            source.publish(&current, next.clone(), &clients),
            Err(Error::Unavailable)
        );
        let fault = Clients::new();
        fault.fault();
        assert_eq!(
            source.publish(&current, next.clone(), &fault),
            Err(Error::Unavailable)
        );
        clients.stop();
        source.publish(&current, next.clone(), &clients).unwrap();
        assert!(Arc::ptr_eq(&source.current().unwrap(), &next));
        assert!(c.publish_snapshot(SessionSnapshot::default()).is_err());
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn source_revokes_actual_run_scope_synchronously_before_document_watch() {
        let path = std::env::temp_dir().join(format!(
            "soda-source-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::create_dir(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let config = path.join("extensions.json");
        std::fs::write(&config,json!({"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/bin/sleep","args":["60"]}}]}).to_string()).unwrap();
        std::fs::set_permissions(config, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut workspace =
            DomainWorkspace::single(path.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
        workspace.project_dir = Some(path.to_str().unwrap().into());
        let pane = workspace.tabs[0].panes[0].id.to_string();
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(workspace);
        let initial = Arc::new(SessionDocument::new(snapshot).unwrap());
        let source = Source::new(initial.clone());
        let (ready, receive) = tokio::sync::oneshot::channel();
        let ports = Arc::new(Capture {
            base: NoServices::new().unwrap(),
            ready: Mutex::new(Some(ready)),
        });
        let c = Controller::with_ports(
            Options::new(path.clone(), path.clone(), path.clone()),
            ports,
        )
        .unwrap();
        source.bind_scope(c.link()).unwrap();
        let mut changed = source.changed();
        c.start().await.unwrap();
        let context = tokio::time::timeout(Duration::from_secs(5), receive)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(context.authority.with_pane(&pane, || 42), Ok(42));
        let expected_project = scope_snapshot(&initial).workspaces.remove(0);
        assert_eq!(
            context
                .authority
                .with_pane_binding(&pane, &expected_project, None, || 42),
            Ok(42)
        );
        let mut candidate = initial.snapshot().clone();
        candidate.workspaces[0].project_dir = None;
        let updated_project = Arc::new(SessionDocument::new(candidate).unwrap());
        source
            .publish(&initial, updated_project.clone(), &Clients::new())
            .unwrap();
        let old_project_rejected = context
            .authority
            .with_pane_binding(&pane, &expected_project, None, || 42)
            .is_err();
        let expected_current = scope_snapshot(&updated_project).workspaces.remove(0);
        let current_project_accepted =
            context
                .authority
                .with_pane_binding(&pane, &expected_current, None, || 42)
                == Ok(42);
        assert!(Arc::ptr_eq(&changed.borrow_and_update(), &updated_project));
        let initial = updated_project;
        let next = Arc::new(SessionDocument::empty(1));
        source.prepare_publish(&initial).unwrap();
        let (entered, held) = std::sync::mpsc::channel();
        let (release, gate) = std::sync::mpsc::channel();
        let authority = context.authority.clone();
        let fence = std::thread::spawn(move || {
            authority.with_run(|| {
                entered.send(()).unwrap();
                gate.recv_timeout(Duration::from_secs(5)).unwrap();
            })
        });
        held.recv_timeout(Duration::from_secs(5)).unwrap();
        let publishing_source = source.clone();
        let previous = initial.clone();
        let published = next.clone();
        let publishing = std::thread::spawn(move || {
            publishing_source.publish(&previous, published, &Clients::new())
        });
        let marked = tokio::time::timeout(Duration::from_secs(2), async {
            while !source.0.publishing.load(Ordering::Acquire) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .is_ok();
        let effect_blocked = matches!(source.with_current(&initial, || 42), Err(Error::Conflict));
        let old_document = Arc::ptr_eq(&source.current().unwrap(), &initial);
        let old_revision = source.current_with_revision().unwrap().1;
        release.send(()).unwrap();
        fence.join().unwrap().unwrap();
        publishing.join().unwrap().unwrap();
        // watchを誰も処理していなくても、実Registryは既に新しいscopeを使う。
        let scope_revoked = context.authority.with_pane(&pane, || ()).is_err();
        assert!(changed.has_changed().unwrap());
        assert!(Arc::ptr_eq(&changed.borrow_and_update(), &next));
        assert_eq!(
            source.with_current(&initial, || panic!("old source")),
            Err(Error::Conflict)
        );
        assert!(Arc::ptr_eq(&source.current().unwrap(), &next));
        let report = c.stop().await;
        assert!(report.complete);
        drop(c);
        drop(source);
        std::fs::remove_dir_all(path).unwrap();
        assert!(marked, "publication did not reach the blocked Registry");
        assert!(old_document, "document changed before Registry publication");
        assert!(effect_blocked, "effect accepted during partial publication");
        assert!(scope_revoked, "old pane after synchronous publication");
        assert_eq!(old_revision, 2);
        assert!(old_project_rejected && current_project_accepted);
    }
}
