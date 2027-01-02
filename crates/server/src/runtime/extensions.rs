//! Product ownership of the native extension controller.
mod control;
#[cfg(test)]
pub(in crate::runtime) use control::ScreenPorts;
mod journal;
pub(crate) mod notices;
mod package;
mod package_management;
mod registration;
use super::displays::Broker;
use super::panes::Source;
#[cfg(test)]
use super::panes::scope_snapshot as snapshot;
use super::{
    Error, Result,
    lifecycle::{Clients, Status},
    storage::StateFiles,
};
use crate::auth::{AuthService, Secret};
pub(super) use control::{Change, ChangeRequest};
use journal::Journal;
pub(super) use package_management::Request as PackageRequest;
pub(super) use registration::{
    EditRequest as RegistrationEditRequest, Target as RegistrationTarget,
};
use serde_json::{Value, json};
#[cfg(test)]
use sodashitsu_domain::SessionDocument;
use sodashitsu_extension_host::controller::{Controller, Options};
use std::{
    future::Future,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
};

type ControllerError = sodashitsu_extension_host::controller::Error;
pub(super) enum Operation {
    Reload,
    Restart(String),
    Log(String),
    Change(ChangeRequest),
    RegistrationRead(RegistrationTarget),
    RegistrationEdit(RegistrationEditRequest),
    PackageDiscover,
    Package(package_management::Request),
}
impl Operation {
    fn operation_id(&self) -> Option<uuid::Uuid> {
        match self {
            Self::Change(request) => Some(request.operation_id),
            Self::RegistrationEdit(request) => Some(request.operation_id),
            Self::Package(request) => Some(request.operation_id),
            _ => None,
        }
    }
    fn check_session(&self, secret: &Secret) -> Result<()> {
        match self {
            Self::Change(request) => request.grant.check_session(secret),
            Self::RegistrationEdit(request) => request.grant.check_session(secret),
            Self::Package(request) => request.check_session(secret),
            _ => Ok(()),
        }
    }
}
struct Job {
    secret: Secret,
    operation: Operation,
    reply: oneshot::Sender<Result<Value>>,
}
#[derive(Default)]
struct Startup {
    ready: bool,
    problem: Option<&'static str>,
}
pub(super) struct Host {
    controller: Controller,
    displays: Arc<Broker>,
    apps: Arc<crate::runtime::apps::Broker>,
    artifacts: Option<Arc<crate::runtime::artifacts::Broker>>,
    tasks: Option<Arc<crate::runtime::tasks::Broker>>,
    notices: Arc<notices::ExtensionNotices>,
    send: mpsc::Sender<Job>,
    startup: Arc<Mutex<Startup>>,
    journal: Arc<Journal>,
    package_cache: Arc<package_management::Cache>,
    join: tokio::sync::Mutex<Option<JoinHandle<Result<()>>>>,
}
/// This bundle outlives the worker on panic/abort, and retains the server lease.
struct Cleanup {
    controller: Controller,
    clients: Arc<Clients>,
    _files: Arc<StateFiles>,
    journal: Arc<Journal>,
    package_cache: Arc<package_management::Cache>,
    package_roots: package_management::Roots,
    package_store: sodashitsu_extension_package::managed::Store,
}
struct Guard(Option<Cleanup>);
impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(cleanup) = self.0.take() {
            cleanup.journal.interrupt();
            cleanup.controller.stop_now();
            cleanup.clients.fault();
            // Forced runtime/process termination has no graceful completion guarantee.
            tokio::spawn(async move {
                let _ = drain(&cleanup).await;
            });
        }
    }
}
async fn drain(cleanup: &Cleanup) -> Result<()> {
    let report = cleanup.controller.stop().await;
    loop {
        let resources = cleanup.controller.resources();
        if resources.controlled_children == 0
            && resources.io_workers == 0
            && resources.request_workers == 0
            && !resources.management_busy
            && !resources.approval_poll_busy
            && resources.write.is_none()
        {
            return if report.complete && report.write.is_none() {
                Ok(())
            } else {
                Err(Error::ShutdownIncomplete)
            };
        }
        // An incomplete worker keeps the lease, even after the transport deadline.
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
fn controller_error(error: ControllerError) -> Error {
    match error {
        ControllerError::Busy
        | ControllerError::Check(
            sodashitsu_extension_host::controller::reconcile::CheckError::WritePending,
        ) => Error::Busy,
        ControllerError::NotFound => Error::NotFound,
        ControllerError::StaleRegistration => Error::Conflict,
        ControllerError::TargetUnavailable
        | ControllerError::Stale
        | ControllerError::Check(
            sodashitsu_extension_host::controller::reconcile::CheckError::Transient,
        ) => Error::Unavailable,
        ControllerError::ScreenRequired => Error::Unauthorized,
        ControllerError::Scope => Error::InvalidInput,
        ControllerError::Limit => Error::ObservationLimit,
        _ => Error::Internal,
    }
}
/// Poll the operation before the stop notification: start() must establish its
/// epoch before stop_now() revokes it. Never drop an already-polled operation.
async fn settle<T>(
    controller: &Controller,
    clients: &Clients,
    status: &mut watch::Receiver<Status>,
    future: impl Future<Output = std::result::Result<T, ControllerError>>,
) -> Result<T> {
    if clients.status() != Status::Running {
        return Err(Error::Closed);
    }
    tokio::pin!(future);
    tokio::select! { biased;
        result = &mut future => result.map_err(controller_error),
        _ = status.changed() => {
            controller.stop_now();
            future.await.map_err(controller_error)
        }
    }
}
fn catalog_display_count(
    run: Option<&sodashitsu_extension_host::controller::model::RunId>,
    counts: Option<&std::collections::BTreeMap<sodashitsu_display::Id, usize>>,
) -> Option<usize> {
    let id = sodashitsu_display::Id::parse(run?.as_str()).ok()?;
    Some(*counts?.get(&id).unwrap_or(&0))
}
impl Host {
    pub fn start(
        files: Arc<StateFiles>,
        clients: Arc<Clients>,
        auth: AuthService,
        source: Source,
        url: &str,
        preferences: super::displays::settings::Loaded,
        task_hub: super::panes::TaskHandle,
    ) -> Result<Self> {
        let directory = files.directory().to_owned();
        let mut options = Options::new(directory.clone(), directory.clone(), directory.clone());
        options.resolver = Arc::new(package::Checked::new(directory.clone()));
        for key in [
            "PATH",
            "HOME",
            "USER",
            "LOGNAME",
            "SHELL",
            "LANG",
            "LC_ALL",
            "TZ",
            "TERM",
            "COLORTERM",
            "DISPLAY",
            "WAYLAND_DISPLAY",
            "XDG_RUNTIME_DIR",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "SSH_AUTH_SOCK",
            "GH_TOKEN",
            "GITHUB_TOKEN",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "SystemRoot",
            "COMSPEC",
        ] {
            if let Some(value) = std::env::var_os(key) {
                options.base_env.insert(key.into(), value);
            }
        }
        options
            .base_env
            .entry("HOME".into())
            .or_insert_with(|| directory.into_os_string());
        options.server_url = Some(url.into());
        let displays = Broker::new(source.clone(), clients.clone(), options.clock.clone())?;
        displays.start_preferences(files.clone(), preferences)?;
        let apps =
            crate::runtime::apps::Broker::new(source.clone(), clients.clone(), auth.clone())?;
        let artifacts = crate::runtime::artifacts::Broker::new(
            source.clone(),
            clients.clone(),
            displays.clone(),
            options.clock.clone(),
            files.clone(),
        )?;
        let tasks = crate::runtime::tasks::Broker::new(
            source.clone(),
            clients.clone(),
            options.clock.clone(),
            files.clone(),
            std::env::var_os("PATH").unwrap_or_default(),
        )?;
        tasks.bind(task_hub)?;
        let notices = Arc::new(notices::ExtensionNotices::default());
        let ports = Arc::new(
            control::ScreenPorts::new(clients.clone(), displays.clone(), Some(apps.clone()))?
                .with_artifacts(artifacts.clone())
                .with_tasks(tasks.clone())
                .with_notices(notices.clone())
                .with_state_dir(files.directory().to_path_buf()),
        );
        let controller = Controller::with_ports(options, ports).map_err(controller_error)?;
        let mut host = Self::own(controller, files, clients, auth, source, displays, apps)?;
        host.artifacts = Some(artifacts);
        host.tasks = Some(tasks);
        host.notices = notices;
        Ok(host)
    }
    fn own(
        controller: Controller,
        files: Arc<StateFiles>,
        clients: Arc<Clients>,
        auth: AuthService,
        source: Source,
        displays: Arc<Broker>,
        apps: Arc<crate::runtime::apps::Broker>,
    ) -> Result<Self> {
        displays.bind(controller.link())?;
        apps.bind_controller(controller.link())?;
        source.bind_scope(controller.link())?;
        let (send, receive) = mpsc::channel(8);
        let startup = Arc::new(Mutex::new(Startup::default()));
        let journal = Arc::new(Journal::default());
        let package_cache = Arc::new(package_management::Cache::default());
        let package_store =
            sodashitsu_extension_package::managed::Store::new(controller.registration_io_pool());
        let guard = Guard(Some(Cleanup {
            controller: controller.clone(),
            clients: clients.clone(),
            _files: files,
            journal: journal.clone(),
            package_cache: package_cache.clone(),
            package_roots: package_management::Roots::capture(),
            package_store,
        }));
        let join = tokio::spawn(run(guard, auth, receive, startup.clone()));
        Ok(Self {
            controller,
            displays,
            apps,
            artifacts: None,
            tasks: None,
            notices: Arc::new(notices::ExtensionNotices::default()),
            send,
            startup,
            journal,
            package_cache,
            join: tokio::sync::Mutex::new(Some(join)),
        })
    }
    pub fn apps(&self) -> Arc<crate::runtime::apps::Broker> {
        self.apps.clone()
    }
    pub fn artifacts(&self) -> Option<Arc<crate::runtime::artifacts::Broker>> {
        self.artifacts.clone()
    }
    pub(super) fn tasks(&self) -> Option<&Arc<crate::runtime::tasks::Broker>> {
        self.tasks.as_ref()
    }
    pub fn displays(&self) -> Arc<Broker> {
        self.displays.clone()
    }
    pub(crate) fn notices(&self) -> Arc<notices::ExtensionNotices> {
        self.notices.clone()
    }
    pub fn view(&self) -> Value {
        let startup = self.startup.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = self.controller.catalog_snapshot();
        let display_counts = self.displays.extension_display_counts();
        let mut sources = vec![
            json!({"scope":"user","root":null,"config_path":snapshot.user_config_path.to_string_lossy()}),
        ];
        let mut project_sources: Vec<(String, String)> = Vec::new();
        let mut extensions = Vec::with_capacity(snapshot.rows.len());
        for row in &snapshot.rows {
            let view = &row.view;
            let source = if let Some(root) = row.root.as_ref() {
                let path = row.config_path.to_string_lossy().into_owned();
                if let Some(index) = project_sources
                    .iter()
                    .position(|(r, p)| r == root && p == &path)
                {
                    index + 1
                } else {
                    project_sources.push((root.clone(), path.clone()));
                    sources.push(json!({"scope":"project","root":root,"config_path":path}));
                    project_sources.len()
                }
            } else {
                0
            };
            let display_count =
                catalog_display_count(view.run_id.as_ref(), display_counts.as_ref());
            let last_exit=view.last_exit.as_ref().map(|exit|json!({"run_id":exit.run_id.as_str(),"code":exit.code,"signal":exit.signal,"at":exit.at.as_millis(),"reason":exit.reason.as_str()}));
            extensions.push(json!({"key":view.key,"id":view.id,"scope":control::scope(view.scope),"source":source,
                "description":row.description,"allow":row.allow,"on_unresponsive":row.on_unresponsive,"approval":row.approval,"managed":row.managed,"saved_decision":row.saved_decision,
                "configured_enabled":view.configured_enabled,"disabled_by_user":view.disabled_by_user,"group_writable":view.group_writable,"display_count":display_count,
                "decision":control::decision(view.decision),"state":view.state.as_str(),"failures":view.failures,"run_id":view.run_id.as_ref().map(|id|id.as_str()),"digest":view.digest.to_hex(),"last_exit":last_exit}));
        }
        let problems:Vec<_>=snapshot.problems.iter().map(|p|json!({"scope":p.scope.map(control::scope),"path":p.path.to_string_lossy(),"message":p.message})).collect();
        json!({"ready":startup.ready,"problem":startup.problem,"sources":sources,"extensions":extensions,"problems":problems,"problems_omitted":0})
    }
    pub fn bounded_view(&self) -> Result<Value> {
        bounded_catalog(self.view())
    }
    pub fn approvals(&self) -> Result<Value> {
        let snapshot = self.controller.approval_history();
        let problems: Vec<Value> = snapshot
            .problem
            .as_ref()
            .map(|message| {
                vec![json!({"scope":null,"path":snapshot.path.to_string_lossy(),"message":message})]
            })
            .unwrap_or_default();
        let records:Vec<_>=snapshot.records.iter().map(|r|json!({"key":r.key,"root":r.root,"id":r.id,"state":r.state,"at_ms":r.at_ms.to_string(),"digest":r.digest.to_hex(),"record_fingerprint":r.fingerprint.to_hex(),"active":r.active})).collect();
        let value = json!({"records":records,"problems":problems});
        if serde_json::to_vec(&value)
            .map_err(|_| Error::Internal)?
            .len()
            > 640 * 1024
        {
            return Err(Error::ObservationLimit);
        }
        Ok(value)
    }
    pub fn candidate(&self, key: &str) -> Result<Value> {
        control::candidate(&self.controller, key)
    }
    pub fn operation(&self, secret: &Secret, id: uuid::Uuid) -> Result<Value> {
        self.journal.get(secret, id)
    }
    pub fn registration_operation(&self, secret: &Secret, id: uuid::Uuid) -> Result<Value> {
        self.journal.get_registration(secret, id)
    }
    pub async fn call(&self, secret: Secret, mut operation: Operation) -> Result<Value> {
        let permit = self.send.try_reserve().map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => Error::Busy,
            mpsc::error::TrySendError::Closed(_) => Error::Closed,
        })?;
        // Reserve a caller-known intent only after a queue slot is guaranteed.
        if let Operation::Change(request) = &operation {
            self.journal.reserve(
                &secret,
                request.operation_id,
                &request.key,
                request.digest,
                request.change,
            )?;
        }
        if let Operation::RegistrationEdit(request) = &operation {
            self.journal.reserve_registration(&secret, request)?;
        }
        if let Operation::Package(request) = &mut operation {
            request.check_session(&secret)?;
            let descriptor = self
                .package_cache
                .descriptor(&self.controller, &secret, request)?;
            self.journal.reserve_package(&secret, request, descriptor)?;
        }
        let (reply, receive) = oneshot::channel();
        permit.send(Job {
            secret,
            operation,
            reply,
        });
        receive.await.map_err(|_| Error::OutcomeUnknown)?
    }
    #[cfg(test)]
    pub(super) fn test_stop_controller_now(&self) {
        self.controller.stop_now();
    }
    pub async fn wait_stopped(&self) -> Result<()> {
        let mut join = self.join.lock().await;
        let result = join.as_mut().ok_or(Error::Closed)?.await;
        join.take();
        let result = result.unwrap_or(Err(Error::ShutdownIncomplete));
        let apps = self.apps.shutdown().await;
        let artifacts = match &self.artifacts {
            Some(artifacts) => artifacts.shutdown().await,
            None => Ok(()),
        };
        let tasks = match &self.tasks {
            Some(tasks) => tasks.shutdown().await,
            None => Ok(()),
        };
        result.and(apps).and(artifacts).and(tasks)
    }
}
fn bounded_catalog(mut value: Value) -> Result<Value> {
    let problems = std::mem::take(value["problems"].as_array_mut().ok_or(Error::Internal)?);
    let fixed = serde_json::to_vec(&value)
        .map_err(|_| Error::Internal)?
        .len();
    if fixed > 2 * 1024 * 1024 {
        return Err(Error::ObservationLimit);
    }
    let mut used = fixed;
    let mut kept = Vec::new();
    let count = problems.len();
    for problem in problems {
        let size = serde_json::to_vec(&problem)
            .map_err(|_| Error::Internal)?
            .len()
            + usize::from(!kept.is_empty());
        // Reserve twenty bytes for decimal omission count and its growth.
        if kept.len() >= 1024 || used.saturating_add(size).saturating_add(20) > 2 * 1024 * 1024 {
            break;
        }
        used += size;
        kept.push(problem);
    }
    value["problems_omitted"] = json!(count - kept.len());
    value["problems"] = json!(kept);
    if serde_json::to_vec(&value)
        .map_err(|_| Error::Internal)?
        .len()
        > 2 * 1024 * 1024
    {
        return Err(Error::ObservationLimit);
    }
    Ok(value)
}
async fn run(
    mut guard: Guard,
    auth: AuthService,
    mut receive: mpsc::Receiver<Job>,
    startup: Arc<Mutex<Startup>>,
) -> Result<()> {
    let cleanup = guard.0.as_ref().expect("owned cleanup");
    let controller = &cleanup.controller;
    let journal = &cleanup.journal;
    let clients = &cleanup.clients;
    let mut status = clients.subscribe();
    let started = settle(controller, clients, &mut status, controller.start()).await;
    {
        let mut startup = startup.lock().unwrap_or_else(|p| p.into_inner());
        startup.ready = true;
        startup.problem = started.err().map(|_| "extension_start_failed");
    }
    loop {
        if clients.status() != Status::Running {
            break;
        }
        tokio::select! { biased;
            _ = status.changed() => {},
            job = receive.recv() => {
                let Some(job) = job else { clients.stop(); break; };
                let operation_id = job.operation.operation_id();
                let result = if clients.status() != Status::Running { Err(Error::Closed) }
                else if !auth.verify_session(Some(&job.secret)) || job.operation.check_session(&job.secret).is_err() { Err(Error::Unauthorized) }
                else { match job.operation {
                    Operation::Reload => settle(controller, clients, &mut status, controller.reload()).await.map(|_| json!({"completed":true})),
                    Operation::Restart(key) => settle(controller, clients, &mut status, controller.restart(&key)).await.map(|_| json!({"completed":true})),
                    Operation::Log(key) => controller.log(&key).map(|log| json!({"key":key,"lines":log.lines,"dropped":log.dropped})).map_err(controller_error),
                    Operation::PackageDiscover => {
                        if !auth.verify_normal_session(&job.secret) { Err(Error::Unauthorized) }
                        else {
                            let value = cleanup.package_cache.discover(controller, &job.secret, &cleanup.package_roots, || auth.verify_normal_session(&job.secret)).await;
                            if !auth.verify_normal_session(&job.secret) { Err(Error::Unauthorized) } else { value }
                        }
                    },
                    Operation::Package(request) => {
                        let id = request.operation_id;
                        match journal.begin(id) {
                            Err(error) => Err(error),
                            Ok(()) => {
                                let accepted = if request.enable {
                                    cleanup.package_cache.enable(controller, &job.secret, &request, &cleanup.package_store)
                                } else {
                                    cleanup.package_cache.install(controller, &job.secret, &request, &cleanup.package_store)
                                };
                                match accepted {
                                    Ok((ticket, monitor)) => journal.attach_package(id, ticket, monitor).and_then(|()| journal.get(&job.secret, id)),
                                    Err(error) => { journal.reject_before_write(id, error); journal.get(&job.secret, id) }
                                }
                            }
                        }
                    },
                    Operation::RegistrationRead(target) => match target.core() {
                        Ok(target)=>settle(controller,clients,&mut status,controller.read_registration(target)).await.and_then(registration::value),
                        Err(error)=>Err(error),
                    },
                    Operation::RegistrationEdit(request) => {
                        let id=request.operation_id;
                        match journal.begin(id) {
                            Err(error)=>Err(error),
                            Ok(())=>match registration::apply(controller,request) {
                                Ok(ticket)=>journal.attach(id,ticket).and_then(|()|journal.get_registration(&job.secret,id)),
                                Err(error)=>{journal.reject_before_write(id,error);journal.get_registration(&job.secret,id)},
                            }
                        }
                    },
                    Operation::Change(request) => {
                        match journal.begin(request.operation_id) {
                            Err(error) => Err(error),
                            Ok(()) => match control::apply(controller,&request) {
                                Ok(ticket) => journal.attach(request.operation_id,ticket).and_then(|()| journal.get(&job.secret,request.operation_id)),
                                Err(error) => { journal.reject_before_write(request.operation_id,error); journal.get(&job.secret,request.operation_id) },
                            },
                        }
                    },
                }};
                if let (Some(id), Err(error)) = (operation_id, &result) { journal.reject_queued(id,*error); }
                let _ = job.reply.send(result);
            }
        }
    }
    receive.close();
    journal.interrupt();
    while let Some(job) = receive.recv().await {
        let _ = job.reply.send(Err(Error::Closed));
    }
    let result = drain(cleanup).await;
    guard.0.take(); // Normal completion, including an honest incomplete report.
    result
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    mod controls;
    #[cfg(target_env = "gnu")]
    mod registration;
    use super::*;
    use crate::{
        auth,
        runtime::{Config, Server, auth_command, finish_auth},
    };
    use sodashitsu_extension_host::{
        controller::{
            reconcile::Desired,
            runtime::{Executable, LaunchResolver, Registered},
        },
        registration::Document,
    };
    use std::{
        os::unix::fs::{DirBuilderExt, PermissionsExt},
        path::PathBuf,
    };
    fn directory() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "soda-extension-owner-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        path
    }
    #[test]
    fn catalog_budget_counts_json_escaping_and_omitted_problems() {
        let p = json!({"scope":null,"path":"/tmp","message":"\u{0001}".repeat(4096)});
        let v = json!({"ready":true,"problem":null,"sources":[],"extensions":[],"problems":vec![p;1025],"problems_omitted":0});
        let result = bounded_catalog(v).unwrap();
        assert!(serde_json::to_vec(&result).unwrap().len() <= 2 * 1024 * 1024);
        assert!(result["problems_omitted"].as_u64().unwrap() > 0);
        assert_eq!(
            result["problems"].as_array().unwrap().len() as u64
                + result["problems_omitted"].as_u64().unwrap(),
            1025
        );
    }
    #[test]
    fn domain_snapshot_preserves_ids_and_native_fields() {
        let workspace =
            sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let document = SessionDocument::new(sodashitsu_domain::Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace.clone()],
            groups: vec![],
            focus: None,
        })
        .unwrap();
        let output = snapshot(&document);
        output.validate().unwrap();
        assert_eq!(output.workspaces[0].id, workspace.id.to_string());
        assert_eq!(output.workspaces[0].project_dir, None);
        assert_eq!(
            output.panes[0].value,
            json!({"id":workspace.tabs[0].panes[0].id,
            "workspaceId":workspace.id,"tabId":workspace.tabs[0].id,"label":null,
                "content":{"kind":"terminal","cwd":"/tmp","shell":"/bin/sh"},"project_dir":null,"views":[]})
        );
    }
    #[test]
    fn catalog_display_counts_only_follow_the_exact_current_run() {
        use sodashitsu_extension_host::controller::model::RunId;
        let old = RunId::new().unwrap();
        let current = RunId::new().unwrap();
        let old_id = sodashitsu_display::Id::parse(old.as_str()).unwrap();
        let mut counts = std::collections::BTreeMap::from([(old_id, 3)]);
        assert_eq!(catalog_display_count(Some(&old), Some(&counts)), Some(3));
        assert_eq!(
            catalog_display_count(Some(&current), Some(&counts)),
            Some(0)
        );
        assert_eq!(catalog_display_count(Some(&current), None), None);
        assert_eq!(catalog_display_count(None, Some(&counts)), None);
        counts.insert(sodashitsu_display::Id::parse(current.as_str()).unwrap(), 1);
        assert_eq!(
            catalog_display_count(Some(&current), Some(&counts)),
            Some(1)
        );
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn empty_registry_starts_no_children_and_releases_lease_after_shutdown() {
        let path = directory();
        let config = Config {
            state_dir: path.clone(),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        };
        let server = Server::start(config.clone()).await.unwrap();
        let host = &server.shared.extensions;
        tokio::time::timeout(Duration::from_secs(3), async {
            while !host.view()["ready"].as_bool().unwrap() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(host.controller.live_children(), 0);
        assert_eq!(host.view()["extensions"], json!([]));
        assert!(server.shutdown().await.unwrap().complete);
        Server::start(config)
            .await
            .unwrap()
            .shutdown()
            .await
            .unwrap();
        std::fs::remove_dir_all(path).unwrap();
    }
    #[tokio::test]
    async fn stop_notification_keeps_polled_management_future_until_actual_completion() {
        let path = directory();
        let controller =
            Controller::new(Options::new(path.clone(), path.clone(), path.clone())).unwrap();
        let clients = Clients::new();
        let mut status = clients.subscribe();
        let (entered, entry) = oneshot::channel();
        let (release, blocked) = oneshot::channel();
        let (finished, completion) = oneshot::channel();
        let owned = controller.clone();
        let c = clients.clone();
        let task = tokio::spawn(async move {
            settle(&owned, &c, &mut status, async move {
                entered.send(()).unwrap();
                blocked.await.unwrap();
                finished.send(()).unwrap();
                Ok(())
            })
            .await
        });
        entry.await.unwrap();
        clients.stop();
        tokio::task::yield_now().await;
        assert!(!task.is_finished());
        release.send(()).unwrap();
        task.await.unwrap().unwrap();
        completion.await.unwrap();
        std::fs::remove_dir_all(path).unwrap();
    }
    struct BlockedResolver {
        entered: Mutex<Option<oneshot::Sender<()>>>,
        release: Mutex<std::sync::mpsc::Receiver<()>>,
    }
    impl LaunchResolver for BlockedResolver {
        fn select(
            &self,
            desired: &Desired,
        ) -> std::result::Result<Executable, sodashitsu_extension_host::launch::PrepareError>
        {
            if let Some(entered) = self.entered.lock().unwrap().take() {
                let _ = entered.send(());
                let _ = self
                    .release
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(8));
            }
            Registered.select(desired)
        }
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn aborted_owner_transfers_lease_until_actual_blocking_io_finishes() {
        let path = directory();
        let bytes = json!({"schema_version":1,"extensions":[{"id":"blocked","execution":{"kind":"native","program":"/bin/cat"}}]}).to_string();
        Document::parse(
            bytes.as_bytes(),
            sodashitsu_extension_host::launch::Scope::User,
        )
        .unwrap();
        std::fs::write(path.join("extensions.json"), bytes).unwrap();
        std::fs::set_permissions(
            path.join("extensions.json"),
            std::fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        let clients = Clients::new();
        let (files, _) = StateFiles::open(path.clone(), clients.clone())
            .await
            .unwrap();
        let auth =
            AuthService::start(files.clone(), auth::Options::default(), clients.clone()).unwrap();
        auth_command(&auth, auth::Command::Initialize)
            .await
            .unwrap();
        let (entered, entry) = oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel();
        let mut options = Options::new(path.clone(), path.clone(), path.clone());
        options.resolver = Arc::new(BlockedResolver {
            entered: Mutex::new(Some(entered)),
            release: Mutex::new(blocked),
        });
        let receive = Source::new(Arc::new(SessionDocument::empty(0)));
        let displays =
            Broker::new(receive.clone(), clients.clone(), options.clock.clone()).unwrap();
        let controller = Controller::new(options).unwrap();
        let host = Host::own(
            controller,
            files.clone(),
            clients.clone(),
            auth.clone(),
            receive.clone(),
            displays,
            crate::runtime::apps::Broker::new(receive, clients.clone(), auth.clone()).unwrap(),
        )
        .unwrap();
        tokio::time::timeout(Duration::from_secs(3), entry)
            .await
            .unwrap()
            .unwrap();
        host.join.lock().await.as_ref().unwrap().abort();
        assert_eq!(host.wait_stopped().await, Err(Error::ShutdownIncomplete));
        finish_auth(&auth, &files).await.unwrap();
        drop(auth);
        drop(files);
        drop(host);
        assert!(matches!(
            StateFiles::open(path.clone(), Clients::new()).await,
            Err(Error::StateInUse)
        ));
        release.send(()).unwrap();
        let (files, _) = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                match StateFiles::open(path.clone(), Clients::new()).await {
                    Err(Error::StateInUse) => tokio::time::sleep(Duration::from_millis(5)).await,
                    result => break result.unwrap(),
                }
            }
        })
        .await
        .unwrap();
        drop(files);
        std::fs::remove_dir_all(path).unwrap();
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn shutdown_deadline_does_not_abandon_late_io_and_auth_lease_cleanup() {
        let path = directory();
        let config = Config {
            state_dir: path.clone(),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        };
        let mut server = Server::start(config).await.unwrap();
        let token = server.take_initial_token().unwrap();
        let (entered, release) = server.shared.files.pause_next_auth_save();
        let auth = server.shared.auth.clone();
        let mut login = auth.submit(auth::Command::Login { token }).unwrap();
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        let shutdown = tokio::spawn(server.shutdown());
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(12), shutdown)
                .await
                .unwrap()
                .unwrap(),
            Err(Error::ShutdownIncomplete)
        );
        assert!(matches!(
            StateFiles::open(path.clone(), Clients::new()).await,
            Err(Error::StateInUse)
        ));
        drop(release);
        let _ = login.wait().await;
        drop(login);
        drop(auth);
        let (files, _) = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                match StateFiles::open(path.clone(), Clients::new()).await {
                    Err(Error::StateInUse) => tokio::time::sleep(Duration::from_millis(5)).await,
                    result => break result.unwrap(),
                }
            }
        })
        .await
        .unwrap();
        drop(files);
        std::fs::remove_dir_all(path).unwrap();
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn extension_owner_failure_still_finishes_auth_and_releases_server_lease() {
        let path = directory();
        let server = Server::start(Config {
            state_dir: path.clone(),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        })
        .await
        .unwrap();
        tokio::time::timeout(Duration::from_secs(3), async {
            while !server.shared.extensions.view()["ready"].as_bool().unwrap() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let auth_observer = server.shared.auth.clone();
        let owner = server
            .shared
            .extensions
            .join
            .lock()
            .await
            .as_ref()
            .unwrap()
            .abort_handle();
        owner.abort();
        // An abort request can race with ordinary shutdown. Observe the injected
        // task cancellation before asking the runtime to shut down normally.
        tokio::time::timeout(Duration::from_secs(3), async {
            while !owner.is_finished() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(server.shutdown().await, Err(Error::ShutdownIncomplete));
        assert_eq!(auth_observer.health(), auth::Health::Stopped);
        let (files, _) = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                match StateFiles::open(path.clone(), Clients::new()).await {
                    Err(Error::StateInUse) => tokio::time::sleep(Duration::from_millis(5)).await,
                    result => break result.unwrap(),
                }
            }
        })
        .await
        .unwrap();
        drop(files);
        std::fs::remove_dir_all(path).unwrap();
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn management_queue_is_bounded_and_rechecks_revoked_credentials_at_dequeue() {
        let path = directory();
        let file = path.join("extensions.json");
        std::fs::write(&file,json!({"schema_version":1,"extensions":[{"id":"blocked","execution":{"kind":"native","program":"/bin/sleep","args":["60"]}}]}).to_string()).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        let clients = Clients::new();
        let (files, _) = StateFiles::open(path.clone(), clients.clone())
            .await
            .unwrap();
        let auth =
            AuthService::start(files.clone(), auth::Options::default(), clients.clone()).unwrap();
        auth_command(&auth, auth::Command::Initialize)
            .await
            .unwrap();
        let token = match auth_command(&auth, auth::Command::EnsureToken)
            .await
            .unwrap()
        {
            auth::Reply::TokenIssue {
                token: Some(token), ..
            } => token,
            other => panic!("{other:?}"),
        };
        let secret = match auth_command(
            &auth,
            auth::Command::Login {
                token: token.clone(),
            },
        )
        .await
        .unwrap()
        {
            auth::Reply::Login {
                session_id: Some(secret),
            } => secret,
            other => panic!("{other:?}"),
        };
        let revoked = match auth_command(&auth, auth::Command::Login { token })
            .await
            .unwrap()
        {
            auth::Reply::Login {
                session_id: Some(secret),
            } => secret,
            other => panic!("{other:?}"),
        };
        let (entered, entry) = oneshot::channel();
        let (release, blocked) = std::sync::mpsc::channel();
        let mut options = Options::new(path.clone(), path.clone(), path.clone());
        options.resolver = Arc::new(BlockedResolver {
            entered: Mutex::new(Some(entered)),
            release: Mutex::new(blocked),
        });
        let receiver = Source::new(Arc::new(SessionDocument::empty(0)));
        let displays =
            Broker::new(receiver.clone(), clients.clone(), options.clock.clone()).unwrap();
        let controller = Controller::new(options).unwrap();
        let host = Arc::new(
            Host::own(
                controller,
                files.clone(),
                clients.clone(),
                auth.clone(),
                receiver.clone(),
                displays,
                crate::runtime::apps::Broker::new(receiver, clients.clone(), auth.clone()).unwrap(),
            )
            .unwrap(),
        );
        tokio::time::timeout(Duration::from_secs(3), entry)
            .await
            .unwrap()
            .unwrap();
        let mut requests = Vec::new();
        for index in 0..8 {
            let host = host.clone();
            let secret = if index == 0 {
                revoked.clone()
            } else {
                secret.clone()
            };
            requests.push(tokio::spawn(async move {
                host.call(secret, Operation::Log("user:blocked".into()))
                    .await
            }));
        }
        tokio::time::timeout(Duration::from_secs(2), async {
            while host.send.capacity() != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(host.call(secret, Operation::Reload).await, Err(Error::Busy));
        auth_command(
            &auth,
            auth::Command::Logout {
                session_id: revoked,
            },
        )
        .await
        .unwrap();
        release.send(()).unwrap();
        assert_eq!(requests.remove(0).await.unwrap(), Err(Error::Unauthorized));
        for request in requests {
            assert_eq!(request.await.unwrap().unwrap()["key"], "user:blocked");
        }
        clients.stop();
        host.wait_stopped().await.unwrap();
        finish_auth(&auth, &files).await.unwrap();
        drop(host);
        drop(auth);
        drop(files);
        std::fs::remove_dir_all(path).unwrap();
    }
}
