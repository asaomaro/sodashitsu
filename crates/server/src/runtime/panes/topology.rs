#[cfg(target_os = "linux")]
use super::AuthenticatedJob;
use super::{PaneRun, State, now};
use crate::runtime::{Error, Result};
use sodashitsu_domain::{Change, Edit, EditError, SessionDocument};
use std::sync::Arc;
#[cfg(target_os = "linux")]
use tokio::sync::mpsc;
use uuid::Uuid;

impl State {
    pub(super) async fn edit(&mut self, edit: Edit) -> Result<serde_json::Value> {
        let expected = self.current()?;
        let change = Self::plan_edit(&expected, edit)?;
        self.apply_change(expected, change).await
    }

    pub(super) fn plan_edit(expected: &SessionDocument, edit: Edit) -> Result<Change> {
        let change = expected.plan(edit, now()?).map_err(|error| match error {
            EditError::InvalidInput => Error::InvalidInput,
            EditError::Conflict => Error::Conflict,
            EditError::NotFound => Error::NotFound,
            EditError::Limit => Error::Busy,
            EditError::Entropy => Error::Internal,
        })?;
        if protected(expected) != protected(&change.document) {
            return Err(Error::Conflict);
        }
        Ok(change)
    }
    /// Only the workspaces captured by a confirmed browser close may lose protected bindings.
    pub(super) fn plan_confirmed_workspace_close(
        expected: &SessionDocument,
        ids: &[Uuid],
    ) -> Result<Change> {
        let unique: std::collections::BTreeSet<_> = ids.iter().copied().collect();
        if unique.len() != ids.len()
            || ids.is_empty()
            || ids
                .iter()
                .any(|id| !expected.snapshot().workspaces.iter().any(|w| w.id == *id))
        {
            return Err(Error::Conflict);
        }
        let edit = if ids.len() == 1 {
            Edit::CloseWorkspace {
                workspace_id: ids[0],
            }
        } else {
            Edit::CloseWorkspaces {
                workspace_ids: ids.to_vec(),
            }
        };
        let change = expected.plan(edit, now()?).map_err(|error| match error {
            EditError::InvalidInput => Error::InvalidInput,
            EditError::Conflict => Error::Conflict,
            EditError::NotFound => Error::NotFound,
            EditError::Limit => Error::Busy,
            EditError::Entropy => Error::Internal,
        })?;
        if change
            .document
            .snapshot()
            .workspaces
            .iter()
            .any(|w| unique.contains(&w.id))
        {
            return Err(Error::Conflict);
        }
        let before = protected(expected)
            .into_iter()
            .filter(|(_, p)| !unique.contains(&p.scope_id()))
            .collect::<std::collections::BTreeMap<_, _>>();
        if before != protected(&change.document) {
            return Err(Error::Conflict);
        }
        Ok(change)
    }
    pub(super) async fn apply_change(
        &mut self,
        expected: Arc<SessionDocument>,
        change: Change,
    ) -> Result<serde_json::Value> {
        self.apply_change_report(expected, change).await.result
    }
    pub(super) async fn apply_change_report(
        &mut self,
        expected: Arc<SessionDocument>,
        change: Change,
    ) -> super::super::AppReport {
        let mut publication = None;
        let result = self
            .apply_change_inner(
                expected,
                change,
                &mut publication,
                #[cfg(target_os = "linux")]
                None,
                #[cfg(target_os = "linux")]
                None,
                #[cfg(target_os = "linux")]
                None,
            )
            .await;
        super::super::AppReport {
            result,
            effect: publication
                .as_ref()
                .map_or(sodashitsu_persist::TargetEffect::None, |p| p.saved.effect),
            cleanup_incomplete: publication
                .as_ref()
                .is_some_and(|p| p.saved.cleanup_incomplete),
            published: publication.as_ref().is_some_and(|p| p.published),
        }
    }

    pub(super) async fn apply_transfer(
        &mut self,
        expected: Arc<SessionDocument>,
        change: Change,
        pane: Uuid,
        old_workspace: Uuid,
        new_workspace: Uuid,
        notice_id: Uuid,
    ) -> super::super::AppReport {
        let mut publication = None;
        #[cfg(target_os = "linux")]
        let result = self
            .apply_change_inner(
                expected,
                change,
                &mut publication,
                Some((pane, old_workspace, new_workspace, notice_id)),
                None,
                None,
            )
            .await;
        #[cfg(not(target_os = "linux"))]
        let result = {
            let _ = (pane, old_workspace, new_workspace, notice_id);
            self.apply_change_inner(expected, change, &mut publication)
                .await
        };
        super::super::AppReport {
            result,
            effect: publication
                .as_ref()
                .map_or(sodashitsu_persist::TargetEffect::None, |p| p.saved.effect),
            cleanup_incomplete: publication
                .as_ref()
                .is_some_and(|p| p.saved.cleanup_incomplete),
            published: publication.as_ref().is_some_and(|p| p.published),
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn apply_fork_child(
        &mut self,
        expected: Arc<SessionDocument>,
        change: Change,
        source: super::fork_child::ForkSource,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<serde_json::Value> {
        self.apply_change_inner(expected, change, &mut None, None, Some(source), Some(live))
            .await
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn apply_fork_cleanup(
        &mut self,
        expected: Arc<SessionDocument>,
        change: Change,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<serde_json::Value> {
        self.apply_change_inner(expected, change, &mut None, None, None, Some(live))
            .await
    }

    async fn apply_change_inner(
        &mut self,
        expected: Arc<SessionDocument>,
        change: Change,
        actual: &mut Option<super::Publication>,
        #[cfg(target_os = "linux")] transfer: Option<(Uuid, Uuid, Uuid, Uuid)>,
        #[cfg(target_os = "linux")] fork: Option<super::fork_child::ForkSource>,
        #[cfg(target_os = "linux")] mut live: Option<&mut mpsc::Receiver<AuthenticatedJob>>,
    ) -> Result<serde_json::Value> {
        super::super::preflight(&change.document).map_err(|_| Error::InvalidInput)?;
        // Allocate terminal run IDs before any OS IO; app panes do not spawn.
        let terminals: Vec<_> = change
            .added
            .iter()
            .filter(|pane| pane.content.terminal().is_some())
            .map(|pane| Self::workspace_for_pane(&change.document, pane.id).map(|id| (pane, id)))
            .collect::<Result<Vec<_>>>()?;
        let runs = terminals
            .iter()
            .map(|_| self.prepare_run())
            .collect::<Result<Vec<_>>>()?;
        let mut launched = Vec::new();
        for ((pane, workspace), run) in terminals.into_iter().zip(runs) {
            #[cfg(target_os = "linux")]
            let started = if let Some(source) = fork.as_ref() {
                let spec = self.interactive_spawn(pane, &run)?;
                let live = live.as_deref_mut().ok_or(Error::Internal)?;
                let prepare =
                    super::owner::prepare_start(self.spawns.clone(), self.render_budget.clone());
                let prepared = self.graph_io(live, prepare).await?;
                let authority = source.clone();
                let activate =
                    prepared.activate_fork(spec, self.files.clone(), source.clone(), move || {
                        authority.check()
                    });
                self.graph_io(live, activate).await
            } else {
                self.launch(pane, &run).await
            };
            #[cfg(not(target_os = "linux"))]
            let started = self.launch(pane, &run).await;
            match started {
                Ok(handle) => launched.push((pane.clone(), workspace, run, handle)),
                Err(error) => {
                    self.rollback_change(
                        &mut launched,
                        #[cfg(target_os = "linux")]
                        live.as_deref_mut(),
                    )
                    .await?;
                    return Err(error);
                }
            }
        }
        // Stop every target before waiting for any one target to settle.
        for id in &change.removed {
            if let Some(handle) = self.slots.get(id).and_then(|slot| slot.handle.as_ref()) {
                handle.stop();
            }
        }
        if change.removed.iter().any(|id| {
            self.slots
                .get(id)
                .and_then(|slot| slot.handle.as_ref())
                .is_some_and(super::Handle::observing)
        }) {
            self.rollback_change(
                &mut launched,
                #[cfg(target_os = "linux")]
                live.as_deref_mut(),
            )
            .await?;
            return Err(Error::Busy);
        }
        let mut incomplete = false;
        for id in &change.removed {
            match self.slots.get_mut(id) {
                Some(slot) => incomplete |= slot.retire().await.is_err(),
                None => {
                    incomplete |= expected
                        .snapshot()
                        .workspaces
                        .iter()
                        .flat_map(|w| &w.tabs)
                        .flat_map(|t| &t.panes)
                        .any(|pane| pane.id == *id && pane.content.terminal().is_some())
                }
            }
        }
        if incomplete {
            self.rollback_change(
                &mut launched,
                #[cfg(target_os = "linux")]
                live.as_deref_mut(),
            )
            .await?;
            return Err(Error::ShutdownIncomplete);
        }
        #[cfg(target_os = "linux")]
        let saved = if let Some(live) = live.as_deref_mut() {
            match fork.as_ref().map_or(Ok(()), |source| source.check()) {
                Ok(()) => {
                    let source = self.source.clone();
                    let files = self.files.clone();
                    let clients = self.clients.clone();
                    let save = Self::publish_domain(
                        &source,
                        &files,
                        &clients,
                        expected,
                        change.document.clone(),
                        false,
                        || {},
                        None,
                        None,
                    );
                    self.graph_io(live, save).await
                }
                Err(error) => Err(error),
            }
        } else if let Some((pane, old_workspace, new_workspace, notice_id)) = transfer {
            let source = self.source.clone();
            let files = self.files.clone();
            let clients = self.clients.clone();
            Self::publish_domain(
                &source,
                &files,
                &clients,
                expected,
                change.document.clone(),
                false,
                || self.transfer_cutover(pane, old_workspace, new_workspace, notice_id),
                None,
                None,
            )
            .await
        } else {
            self.publish(expected, change.document.clone()).await
        };
        #[cfg(not(target_os = "linux"))]
        let saved = self.publish(expected, change.document.clone()).await;
        let publication = match saved {
            Ok(report) => report,
            Err(error) => {
                self.rollback_change(
                    &mut launched,
                    #[cfg(target_os = "linux")]
                    live.as_deref_mut(),
                )
                .await?;
                return Err(error);
            }
        };
        let published = publication.published;
        let saved_result = publication.saved.result;
        *actual = Some(publication);
        if !published {
            self.rollback_change(
                &mut launched,
                #[cfg(target_os = "linux")]
                live,
            )
            .await?;
            return Err(saved_result.err().unwrap_or(Error::Persistence));
        }
        #[cfg(target_os = "linux")]
        if transfer.is_some() {
            self.refresh_graph_sampling();
        }
        #[cfg(target_os = "linux")]
        let removed_panes = !change.removed.is_empty();
        for id in change.removed {
            self.slots.remove(&id);
        }
        #[cfg(target_os = "linux")]
        if removed_panes {
            self.reconcile_graph_delivery(None);
        }
        for (pane, workspace, run, handle) in launched {
            let pane_id = pane.id;
            let run_id = run.id;
            let mut slot = self.fresh_slot(pane, workspace);
            slot.install(run, handle);
            self.slots.insert(pane_id, slot);
            self.watch_pane_exit(pane_id, run_id);
        }
        for workspace in &change.document.snapshot().workspaces {
            for tab in &workspace.tabs {
                for pane in &tab.panes {
                    if let Some(slot) = self.slots.get_mut(&pane.id) {
                        slot.pane = pane.clone();
                    }
                }
            }
        }
        saved_result?;
        serde_json::to_value(change.outcome).map_err(|_| Error::Internal)
    }

    async fn rollback_change(
        &mut self,
        launched: &mut [(sodashitsu_domain::Pane, Uuid, PaneRun, super::Handle)],
        #[cfg(target_os = "linux")] live: Option<&mut mpsc::Receiver<AuthenticatedJob>>,
    ) -> Result<()> {
        #[cfg(target_os = "linux")]
        if let Some(live) = live {
            return self.graph_io(live, rollback(launched)).await;
        }
        rollback(launched).await
    }
}
// Compare only app identity/scope and actual view binding metadata. Ordinary
// focus, labels, pane geometry, and unrelated terminal additions remain normal.
#[derive(Clone, Copy, PartialEq)]
struct Scope<'a> {
    id: Uuid,
    cwd: &'a str,
    project: &'a Option<String>,
}
#[derive(PartialEq)]
enum Protected<'a> {
    Main {
        scope: Scope<'a>,
        tab: Uuid,
        pane: Uuid,
        binding: &'a sodashitsu_domain::AppBinding,
        perspective: Option<sodashitsu_domain::AppPerspective>,
    },
    View {
        scope: Scope<'a>,
        tab: Uuid,
        binding: &'a sodashitsu_domain::ViewBinding,
    },
}
impl Protected<'_> {
    fn scope_id(&self) -> Uuid {
        match self {
            Self::Main { scope, .. } | Self::View { scope, .. } => scope.id,
        }
    }
}
fn protected(document: &SessionDocument) -> std::collections::BTreeMap<Uuid, Protected<'_>> {
    let mut bindings = std::collections::BTreeMap::new();
    for w in &document.snapshot().workspaces {
        let scope = Scope {
            id: w.id,
            cwd: &w.cwd,
            project: &w.project_dir,
        };
        for t in &w.tabs {
            for p in &t.panes {
                if let sodashitsu_domain::PaneContent::App { binding } = &p.content {
                    bindings.insert(
                        binding.id,
                        Protected::Main {
                            scope,
                            tab: t.id,
                            pane: p.id,
                            binding,
                            perspective: t.app_perspective,
                        },
                    );
                }
            }
            for binding in &t.views {
                bindings.insert(
                    binding.id,
                    Protected::View {
                        scope,
                        tab: t.id,
                        binding,
                    },
                );
            }
        }
    }
    bindings
}
pub(super) fn workspace_has_apps(w: &sodashitsu_domain::Workspace) -> bool {
    w.tabs.iter().any(|t| {
        !t.views.is_empty()
            || t.panes
                .iter()
                .any(|p| matches!(p.content, sodashitsu_domain::PaneContent::App { .. }))
    })
}
async fn rollback(
    launched: &mut [(sodashitsu_domain::Pane, Uuid, PaneRun, super::Handle)],
) -> Result<()> {
    for (_, _, _, handle) in launched.iter() {
        handle.stop();
    }
    let mut incomplete = false;
    for (_, _, _, handle) in launched.iter_mut() {
        incomplete |= match handle.finish().await {
            Ok(final_pane) => {
                !final_pane.owner_joined || !super::snapshot::complete(&final_pane.exit)
            }
            Err(_) => true,
        };
    }
    if incomplete {
        Err(Error::ShutdownIncomplete)
    } else {
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::runtime::panes::Operation;
    use crate::{
        auth::{Command, Reply as AuthReply, Secret},
        runtime::{Config, Server, ServerHandle, auth_command},
    };
    use serde_json::json;
    use sodashitsu_protocol::pane_invocation::{
        CAPABILITY_ENV, Capability, Failure, PANE_ENV, RUN_ENV, Reply, Request, SOCKET_ENV, Target,
    };
    use std::os::{linux::net::SocketAddrExt, unix::net::SocketAddr};
    use std::{path::PathBuf, sync::Arc, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::UnixStream,
    };
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "soda-topology-unit-{}",
                sodashitsu_domain::new_id().unwrap()
            ));
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&path)
                .unwrap();
            Self(path)
        }
        fn config(&self) -> Config {
            Config {
                state_dir: self.0.join("state"),
                listen: "127.0.0.1:0".parse().unwrap(),
                tls: None,
            }
        }
        fn program(&self) -> String {
            use std::os::unix::fs::PermissionsExt;
            let program = self.0.join("child.sh");
            std::fs::write(
                &program,
                format!(
                    "#!/bin/sh\necho $$ > '{}'\nexec /bin/cat\n",
                    self.0.join("pid").display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
            program.to_str().unwrap().into()
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    async fn setup(temp: &Temp) -> (ServerHandle, Secret, Uuid) {
        let mut server = Server::start(temp.config()).await.unwrap();
        let token = server.take_initial_token().unwrap();
        let AuthReply::Login {
            session_id: Some(secret),
        } = auth_command(&server.shared.auth, Command::Login { token })
            .await
            .unwrap()
        else {
            panic!("login failed");
        };
        let created = server
            .shared
            .panes
            .call(
                secret.clone(),
                super::super::super::Operation::Create {
                    cwd: temp.0.to_str().unwrap().into(),
                    shell: "/bin/cat".into(),
                },
            )
            .await
            .unwrap();
        let workspace = serde_json::from_value(created["workspace_id"].clone()).unwrap();
        (server, secret, workspace)
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn terminal_launch_rejects_revoked_connection_and_survives_caller_cancellation() {
        use sodashitsu_protocol::terminal_launch::{Cwd, Intent, Request};
        let temp = Temp::new();
        let (server, secret, workspace_id) = setup(&temp).await;
        let shared = server.shared.clone();
        let request = || Request {
            intent: Intent::AddTab { workspace_id },
            cwd: Cwd::Path {
                path: temp.0.to_str().unwrap().into(),
            },
        };
        let lease = shared
            .clients
            .register(&shared.auth, secret.clone())
            .unwrap();
        let grant = lease.grant(&shared.auth).unwrap();
        drop(lease);
        assert!(matches!(
            shared
                .panes
                .call(secret.clone(), Operation::TerminalLaunch(request(), grant))
                .await,
            Err(Error::Unauthorized)
        ));
        assert_eq!(
            shared.panes.current().unwrap().snapshot().workspaces[0]
                .tabs
                .len(),
            1
        );
        let lease = shared
            .clients
            .register(&shared.auth, secret.clone())
            .unwrap();
        let grant = lease.grant(&shared.auth).unwrap();
        let mut changes = shared.panes.changed();
        let (entered, release) = shared.files.pause_next_domain_save();
        let operation = Operation::TerminalLaunch(request(), grant);
        let caller = {
            let shared = shared.clone();
            let secret = secret.clone();
            tokio::spawn(async move { shared.panes.call(secret, operation).await })
        };
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        caller.abort();
        let _ = caller.await;
        drop(release);
        tokio::time::timeout(Duration::from_secs(2), changes.changed())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            shared.panes.current().unwrap().snapshot().workspaces[0]
                .tabs
                .len(),
            2
        );
        drop(lease);
        server.shutdown().await.unwrap();
    }
    async fn wait_pid(temp: &Temp) -> u32 {
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Ok(text) = std::fs::read_to_string(temp.0.join("pid"))
                    && let Ok(pid) = text.trim().parse()
                {
                    return pid;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap()
    }
    fn dead(pid: u32) -> bool {
        !std::path::Path::new(&format!("/proc/{pid}")).exists()
    }
    async fn child_scope(
        server: &ServerHandle,
        secret: &Secret,
        pane: Uuid,
    ) -> (tokio::net::unix::SocketAddr, Request) {
        let info = server
            .shared
            .panes
            .call(secret.clone(), Operation::Status(pane))
            .await
            .unwrap();
        let pid = info["pid"].as_u64().unwrap();
        let run_id = serde_json::from_value(info["run_id"].clone()).unwrap();
        let env = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let env = std::fs::read(format!("/proc/{pid}/environ")).unwrap();
                if env
                    .split(|b| *b == 0)
                    .any(|entry| entry.starts_with(CAPABILITY_ENV.as_bytes()))
                {
                    break env;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let get = |key| {
            let prefix = format!("{key}=");
            env.split(|b| *b == 0)
                .find_map(|part| part.strip_prefix(prefix.as_bytes()))
                .and_then(|value| std::str::from_utf8(value).ok())
                .unwrap()
        };
        assert_eq!(pane.to_string(), get(PANE_ENV));
        assert_eq!(Uuid::to_string(&run_id), get(RUN_ENV));
        let address = SocketAddr::from_abstract_name(get(SOCKET_ENV))
            .unwrap()
            .into();
        let target = Target {
            pane_id: pane,
            run_id,
        };
        (
            address,
            Request::status(target, Capability::parse(get(CAPABILITY_ENV)).unwrap()),
        )
    }
    async fn send_invocation(address: &tokio::net::unix::SocketAddr, line: &[u8]) -> UnixStream {
        let mut socket = UnixStream::connect_addr(address).await.unwrap();
        socket.write_all(line).await.unwrap();
        socket
    }
    async fn reply(socket: &mut UnixStream) -> Vec<u8> {
        let mut reply = Vec::new();
        tokio::time::timeout(
            Duration::from_secs(3),
            socket.take(2048).read_to_end(&mut reply),
        )
        .await
        .unwrap()
        .unwrap();
        reply
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn current_invocation_is_bound_to_live_pane_run_and_discards_queued_loss() {
        use std::sync::atomic::Ordering::Relaxed;
        let temp = Temp::new();
        let (server, secret, workspace) = setup(&temp).await;
        let shared = server.shared.clone();
        let pane = shared.panes.current().unwrap().snapshot().workspaces[0].tabs[0].panes[0].id;
        let b = shared
            .panes
            .call(
                secret.clone(),
                Operation::Edit(Edit::AddTab {
                    workspace_id: workspace,
                    cwd: temp.0.to_str().unwrap().into(),
                    shell: "/bin/cat".into(),
                }),
            )
            .await
            .unwrap();
        let (address, mut request) = child_scope(&server, &secret, pane).await;
        let (_b_socket, b_scope) = child_scope(
            &server,
            &secret,
            serde_json::from_value(b["pane_id"].clone()).unwrap(),
        )
        .await;
        let original = request.target;
        let request_a = request.encode();
        assert_eq!(
            Reply::parse(&reply(&mut send_invocation(&address, &request_a).await).await),
            Some(Reply::Running(original))
        );
        request.target = b_scope.target;
        assert_eq!(
            Reply::parse(&reply(&mut send_invocation(&address, &request.encode()).await).await),
            Some(Reply::Rejected(Failure::Unauthorized))
        );
        assert_eq!(
            Reply::parse(&reply(&mut send_invocation(&address, &[b'x'; 1024]).await).await),
            Some(Reply::Rejected(Failure::InvalidRequest))
        );

        let (entered, release) = shared.files.pause_next_domain_save();
        let edit = {
            let hub = shared.panes.clone();
            let secret = secret.clone();
            let cwd = temp.0.to_str().unwrap().to_owned();
            tokio::spawn(async move {
                hub.call(
                    secret,
                    Operation::Edit(Edit::AddTab {
                        workspace_id: workspace,
                        cwd,
                        shell: "/bin/cat".into(),
                    }),
                )
                .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        let lookups = shared.panes.invocation_lookups.load(Relaxed);
        let empty = shared.panes.send.capacity();
        let mut disconnected = send_invocation(&address, &request_a).await;
        let mut expired = send_invocation(&address, &request_a).await;
        tokio::time::timeout(Duration::from_secs(1), async {
            while shared.panes.send.capacity() + 2 != empty {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        disconnected.shutdown().await.unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(500), reply(&mut disconnected))
                .await
                .unwrap()
                .is_empty()
        );
        assert!(reply(&mut expired).await.is_empty());

        let deadline = tokio::time::Instant::now() + Duration::from_millis(200);
        let awaited = {
            let panes = shared.panes.clone();
            let auth = crate::runtime::pane_invocation::Authenticated::for_test(
                Request::parse(&request_a).unwrap(),
                deadline,
            );
            tokio::spawn(async move { panes.current_invocation(auth).await })
        };
        wait_queue(&shared, empty - 3).await;
        tokio::time::sleep_until(deadline).await;
        assert!(!awaited.is_finished(), "receiver must survive the deadline");

        // Repeatedly disconnect after Hub admission to recycle connection slots.
        for queued in 4..=16 {
            let mut peer = send_invocation(&address, &request_a).await;
            wait_queue(&shared, empty - queued).await;
            peer.shutdown().await.unwrap();
            assert!(reply(&mut peer).await.is_empty());
        }
        let mut rejected = send_invocation(&address, &request_a).await;
        assert_eq!(
            Reply::parse(&reply(&mut rejected).await),
            Some(Reply::Rejected(Failure::Busy))
        );
        assert_eq!(shared.panes.send.capacity(), empty - 16);
        drop(release);
        edit.await.unwrap().unwrap();
        assert_eq!(
            awaited.await.unwrap(),
            Reply::Rejected(Failure::Unavailable)
        );
        shared
            .panes
            .call(secret.clone(), Operation::Status(pane))
            .await
            .unwrap();
        assert_eq!(shared.panes.invocation_lookups.load(Relaxed), lookups);
        assert_eq!(shared.panes.invocation_jobs.available_permits(), 16);

        let lease = shared
            .clients
            .register(&shared.auth, secret.clone())
            .unwrap();
        shared
            .panes
            .call(
                secret.clone(),
                Operation::Stop(pane, original.run_id, lease.grant(&shared.auth).unwrap()),
            )
            .await
            .unwrap();
        assert_eq!(
            Reply::parse(&reply(&mut send_invocation(&address, &request_a).await).await),
            Some(Reply::Rejected(Failure::StalePane))
        );
        shared
            .panes
            .call(secret.clone(), Operation::Start(pane))
            .await
            .unwrap();
        let (_, fresh) = child_scope(&server, &secret, pane).await;
        assert_ne!(fresh.target.run_id, original.run_id);
        assert_eq!(
            Reply::parse(&reply(&mut send_invocation(&address, &fresh.encode()).await).await),
            Some(Reply::Running(fresh.target))
        );
        assert_eq!(
            Reply::parse(&reply(&mut send_invocation(&address, &request_a).await).await),
            Some(Reply::Rejected(Failure::StalePane))
        );
        let b_pid = shared
            .panes
            .call(secret.clone(), Operation::Status(b_scope.target.pane_id))
            .await
            .unwrap()["pid"]
            .as_u64()
            .unwrap() as i32;
        shared
            .panes
            .internal_stop_for_test(b_scope.target.pane_id)
            .await;
        assert_eq!(
            Reply::parse(&reply(&mut send_invocation(&address, &b_scope.encode()).await).await),
            Some(Reply::Rejected(Failure::StalePane))
        );
        use nix::{
            sys::signal::{Signal, kill},
            unistd::Pid,
        };
        kill(Pid::from_raw(b_pid), Signal::SIGTERM).unwrap();
        drop(lease);
        let mut pending = send_invocation(&address, b"{").await;
        assert!(server.shutdown().await.unwrap().complete);
        let error = pending.read_u8().await.unwrap_err();
        assert!(matches!(
            error.kind(),
            std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset
        ));
        assert!(UnixStream::connect_addr(&address).await.is_err());
    }

    async fn wait_queue(shared: &crate::runtime::Shared, remaining: usize) {
        tokio::time::timeout(Duration::from_secs(1), async {
            while shared.panes.send.capacity() != remaining {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }
    #[path = "preview_socket.rs"]
    mod preview_socket;
    #[path = "agent_reports.rs"]
    mod reports;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn accepted_add_and_close_survive_callers_cancelled_while_saving() {
        let temp = Temp::new();
        let (server, secret, workspace_id) = setup(&temp).await;
        let shared = server.shared.clone();
        let mut changes = shared.panes.changed();
        let (entered, release) = shared.files.pause_next_domain_save();
        let caller = {
            let shared = shared.clone();
            let secret = secret.clone();
            let shell = temp.program();
            let cwd = temp.0.to_str().unwrap().into();
            tokio::spawn(async move {
                shared
                    .panes
                    .call(
                        secret,
                        super::super::super::Operation::Edit(Edit::AddTab {
                            workspace_id,
                            cwd,
                            shell,
                        }),
                    )
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        let pid = wait_pid(&temp).await;
        assert!(!changes.has_changed().unwrap());
        assert_eq!(
            shared.panes.current().unwrap().snapshot().workspaces[0]
                .tabs
                .len(),
            1
        );
        caller.abort();
        let _ = caller.await;
        drop(release);
        tokio::time::timeout(Duration::from_secs(2), changes.changed())
            .await
            .unwrap()
            .unwrap();
        let after = shared.panes.current().unwrap();
        assert_eq!(after.snapshot().workspaces[0].tabs.len(), 2);
        assert!(!dead(pid));
        let tab_id = after.snapshot().workspaces[0].tabs[1].id;
        let (entered, release) = shared.files.pause_next_domain_save();
        let caller = {
            let shared = shared.clone();
            tokio::spawn(async move {
                shared
                    .panes
                    .call(
                        secret,
                        super::super::super::Operation::Edit(Edit::CloseTab {
                            tab_id,
                            expected_pane_ids: None,
                        }),
                    )
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        assert!(dead(pid), "close must reap before publishing deletion");
        assert_eq!(
            shared.panes.current().unwrap().snapshot().workspaces[0]
                .tabs
                .len(),
            2
        );
        caller.abort();
        let _ = caller.await;
        drop(release);
        tokio::time::timeout(Duration::from_secs(2), changes.changed())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            shared.panes.current().unwrap().snapshot().workspaces[0]
                .tabs
                .len(),
            1
        );
        assert!(server.shutdown().await.unwrap().complete);
        drop(shared);
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn failed_add_save_reaps_spawn_without_publishing_candidate() {
        let temp = Temp::new();
        let (server, secret, workspace_id) = setup(&temp).await;
        let shared = server.shared.clone();
        let before = shared.panes.current().unwrap();
        let changes = shared.panes.changed();
        let (entered, release) = shared.files.pause_next_domain_save();
        let caller = {
            let shared = shared.clone();
            let shell = temp.program();
            let cwd = temp.0.to_str().unwrap().into();
            tokio::spawn(async move {
                shared
                    .panes
                    .call(
                        secret,
                        super::super::super::Operation::Edit(Edit::AddTab {
                            workspace_id,
                            cwd,
                            shell,
                        }),
                    )
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        let pid = wait_pid(&temp).await;
        // Change only this fixture's valid on-disk revision to force the existing CAS boundary.
        let mut disk = serde_json::to_value(&*before).unwrap();
        disk["snapshot"]["saved_ms"] = json!(u64::MAX);
        std::fs::write(
            temp.config().state_dir.join("session.json"),
            serde_json::to_vec(&disk).unwrap(),
        )
        .unwrap();
        drop(release);
        assert!(caller.await.unwrap().is_err());
        assert!(dead(pid));
        assert_eq!(shared.panes.current().unwrap(), before);
        assert!(!changes.has_changed().unwrap());
        assert_eq!(
            shared.clients.status(),
            crate::runtime::lifecycle::Status::Fault
        );
        assert_eq!(server.shutdown().await, Err(Error::Persistence));
        drop(shared);
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn failed_close_save_does_not_publish_deleted_structure() {
        let temp = Temp::new();
        let (server, secret, workspace_id) = setup(&temp).await;
        let shared = Arc::clone(&server.shared);
        let added = shared
            .panes
            .call(
                secret.clone(),
                super::super::super::Operation::Edit(Edit::AddTab {
                    workspace_id,
                    cwd: temp.0.to_str().unwrap().into(),
                    shell: temp.program(),
                }),
            )
            .await
            .unwrap();
        let pid = wait_pid(&temp).await;
        let tab_id = serde_json::from_value(added["tab_id"].clone()).unwrap();
        let before = shared.panes.current().unwrap();
        let changes = shared.panes.changed();
        let (entered, release) = shared.files.pause_next_domain_save();
        let caller = {
            let shared = shared.clone();
            tokio::spawn(async move {
                shared
                    .panes
                    .call(
                        secret,
                        super::super::super::Operation::Edit(Edit::CloseTab {
                            tab_id,
                            expected_pane_ids: None,
                        }),
                    )
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        assert!(dead(pid));
        let mut disk = serde_json::to_value(&*before).unwrap();
        disk["snapshot"]["saved_ms"] = json!(u64::MAX);
        std::fs::write(
            temp.config().state_dir.join("session.json"),
            serde_json::to_vec(&disk).unwrap(),
        )
        .unwrap();
        drop(release);
        assert!(caller.await.unwrap().is_err());
        assert_eq!(shared.panes.current().unwrap(), before);
        assert!(!changes.has_changed().unwrap());
        assert_eq!(
            shared.clients.status(),
            crate::runtime::lifecycle::Status::Fault
        );
        assert_eq!(server.shutdown().await, Err(Error::Persistence));
        drop(shared);
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn queued_close_checks_latest_pane_set_before_any_process_cleanup() {
        let temp = Temp::new();
        let (server, secret, _) = setup(&temp).await;
        let shared = server.shared.clone();
        let doc = shared.panes.current().unwrap();
        let tab = &doc.snapshot().workspaces[0].tabs[0];
        let tab_id = tab.id;
        let pane_id = tab.panes[0].id;
        let (entered, release) = shared.files.pause_next_domain_save();
        let split = {
            let shared = shared.clone();
            let secret = secret.clone();
            let shell = temp.program();
            let cwd = temp.0.to_str().unwrap().into();
            tokio::spawn(async move {
                shared
                    .panes
                    .call(
                        secret,
                        super::super::super::Operation::Edit(Edit::SplitPane {
                            pane_id,
                            direction: sodashitsu_domain::Direction::Right,
                            ratio: 0.5,
                            cwd,
                            shell,
                        }),
                    )
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        let close = {
            let shared = shared.clone();
            let secret = secret.clone();
            tokio::spawn(async move {
                shared
                    .panes
                    .call(
                        secret,
                        super::super::super::Operation::Edit(Edit::CloseTab {
                            tab_id,
                            expected_pane_ids: Some(vec![pane_id]),
                        }),
                    )
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), async {
            while shared.panes.send.capacity() == 32 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        drop(release);
        let split = split.await.unwrap().unwrap();
        assert_eq!(close.await.unwrap(), Err(Error::Conflict));
        let second = serde_json::from_value(split["pane_id"].clone()).unwrap();
        for pane in [pane_id, second] {
            let info = shared
                .panes
                .call(secret.clone(), super::super::super::Operation::Status(pane))
                .await
                .unwrap();
            assert_eq!(info["status"], "running");
            assert!(!dead(info["pid"].as_u64().unwrap() as u32));
        }
        assert!(server.shutdown().await.unwrap().complete);
        drop(shared);
    }
}
