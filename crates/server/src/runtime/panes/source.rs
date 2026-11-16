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

struct Inner {
    current: RwLock<Arc<SessionDocument>>,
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
        let (changed, _) = watch::channel(document.clone());
        Self(Arc::new(Inner {
            current: RwLock::new(document),
            publisher: Mutex::new(None),
            changed,
            publishing: AtomicBool::new(false),
        }))
    }
    pub(in crate::runtime) fn current(&self) -> Result<Arc<SessionDocument>> {
        self.0
            .current
            .read()
            .map(|value| value.clone())
            .map_err(|_| Error::Internal)
    }
    pub(in crate::runtime) fn changed(&self) -> watch::Receiver<Arc<SessionDocument>> {
        self.0.changed.subscribe()
    }
    /// 呼出側はRegistry guardを先に取得する。callback内では再入/await/通知をしない。
    pub(in crate::runtime) fn with_current<T>(
        &self,
        expected: &Arc<SessionDocument>,
        operation: impl FnOnce() -> T,
    ) -> Result<T> {
        let current = self.0.current.read().map_err(|_| Error::Internal)?;
        if self.0.publishing.load(Ordering::Acquire) || !Arc::ptr_eq(&current, expected) {
            return Err(Error::Conflict);
        }
        Ok(operation())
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
    pub(super) fn prepare_publish(&self, expected: &Arc<SessionDocument>) -> Result<()> {
        let publisher = self.0.publisher.lock().map_err(|_| Error::Internal)?;
        if publisher.is_none() {
            return Err(Error::Unavailable);
        }
        self.with_current(expected, || ())
    }
    /// 呼出元は一つのHub workerだけ。保存後に同期公開し、通知はguardを抜けてから行う。
    pub(super) fn publish(
        &self,
        expected: &Arc<SessionDocument>,
        document: Arc<SessionDocument>,
        clients: &Clients,
    ) -> Result<()> {
        let publisher = self.0.publisher.lock().map_err(|_| Error::Internal)?;
        self.with_current(expected, || ())?;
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
            if !Arc::ptr_eq(&current, expected) {
                return Err(Error::Conflict);
            }
            *current = document.clone();
        }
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
            project_dir: None,
        });
        for tab in &workspace.tabs {
            for pane in &tab.panes {
                result.panes.push(Pane {
                    id: pane.id.to_string(),
                    workspace_id: workspace.id.to_string(),
                    value: json!({"id":pane.id,"workspaceId":workspace.id,"tabId":tab.id,
                        "label":pane.label,"cwd":pane.cwd,"shell":pane.shell}),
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
        let workspace =
            DomainWorkspace::single(path.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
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
    }
}
