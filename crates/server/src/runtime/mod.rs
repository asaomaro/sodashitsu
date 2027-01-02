//! One native owner of current state, authentication and bounded native transport.
mod agent_integrations;
mod agent_summary;
mod agent_usage;
mod agents;
mod apps;
mod artifacts;
mod assets;
mod assistant_settings;
mod board;
pub(crate) mod bridge;
mod caller;
mod cdp_share;
mod child_group;
mod clipboard_images;
mod copilot_fork;
mod custom_commands;
mod desktop_conversation;
mod desktop_share;
mod displays;
mod dropped_files;
mod extensions;
mod files;
mod git_history;
#[cfg(target_os = "linux")]
pub mod handoff;
mod http;
mod lifecycle;
mod machines;
mod muse_msp;
mod notifications;
mod operator_requests;
mod pane_invocation;
mod panes;
mod preview_http;
mod preview_socket;
mod preview_stream;
mod project_exec;
mod questions;
mod reminders;
mod resource_monitor;
mod schedules;
mod session_tools;
mod storage;
mod tasks;
mod terminal_files;
mod terminal_theme;
#[cfg(all(test, target_os = "linux"))]
mod test_graph_pty;
mod tls;
mod transport;
pub mod voice;
mod web_extras;
mod work_items;
mod web_preferences;
mod work;
mod work_binding;
mod work_transfer;
pub use tls::TlsConfig;
mod ws;

use crate::auth::{AuthService, Command, Health, Options, Reply, Secret};
use lifecycle::{Clients, Status};
use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};
use storage::StateFiles;
use tokio::{net::TcpListener, task::JoinHandle};

pub type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidConfig,
    InvalidInput,
    NotFound,
    Conflict,
    NameConflict,
    NameNotFound,
    FrameOverlap,
    SpawnFailed,
    ObservationLimit,
    ResourceLimit,
    OutcomeUnknown,
    Unsupported,
    StateInUse,
    InvalidState,
    Persistence,
    Bind,
    Unauthorized,
    Unavailable,
    Busy,
    Closed,
    ShutdownIncomplete,
    Internal,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidConfig => "invalid server configuration",
            Self::InvalidInput => "invalid operation input",
            Self::NotFound => "target not found",
            Self::Conflict => "operation conflicts with current state",
            Self::NameConflict => "agent name is already in use",
            Self::NameNotFound => "agent name not found",
            Self::FrameOverlap => "graph frames would overlap or overlap more",
            Self::SpawnFailed => "cannot start process",
            Self::ObservationLimit => "observation exceeds budget",
            Self::ResourceLimit => "operation exceeds resource limit",
            Self::OutcomeUnknown => "accepted operation outcome is unknown",
            Self::Unsupported => "native server runtime is not supported on this OS yet",
            Self::StateInUse => "state directory is already owned by another server",
            Self::InvalidState => "invalid or unsafe current state; files were not repaired",
            Self::Persistence => "state operation failed; server cannot continue",
            Self::Bind => "cannot bind the listener",
            Self::Unauthorized => "authentication required",
            Self::Unavailable => "requested source is unavailable",
            Self::Busy => "server capacity reached",
            Self::Closed => "server is closing or already stopped",
            Self::ShutdownIncomplete => "shutdown incomplete; operation outcomes may be unknown",
            Self::Internal => "server operation failed",
        })
    }
}
impl std::error::Error for Error {}
#[derive(Clone, Debug)]
pub struct Config {
    pub state_dir: PathBuf,
    pub listen: SocketAddr,
    pub tls: Option<TlsConfig>,
}
pub(super) fn allow_lan_http_enabled(state_dir: &std::path::Path) -> bool {
    if std::env::var("SODA_ALLOW_LAN_HTTP")
        .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    {
        return true;
    }
    std::fs::read(state_dir.join("public-access.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get("allowLanHttp").and_then(serde_json::Value::as_bool))
        .unwrap_or(false)
}

impl Config {
    fn validate(&self) -> Result<()> {
        if !cfg!(any(
            target_os = "linux",
            target_os = "windows",
            target_os = "macos"
        )) {
            return Err(Error::Unsupported);
        }
        if !self.state_dir.is_absolute()
            || (self.tls.is_none()
                && !self.listen.ip().is_loopback()
                && !allow_lan_http_enabled(&self.state_dir))
        {
            return Err(Error::InvalidConfig);
        }
        if let Some(tls) = &self.tls {
            tls.validate()?;
        }
        Ok(())
    }
}
#[derive(Clone)]
struct Shared {
    agent_integrations: agent_integrations::Service,
    assistant_settings: Arc<assistant_settings::Service>,
    auth: AuthService,
    login_attempts: Arc<tokio::sync::Mutex<http::LoginAttempts>>,
    clients: Arc<Clients>,
    files: Arc<StateFiles>,
    panes: Arc<panes::Hub>,
    extensions: Arc<extensions::Host>,
    displays: Arc<displays::Broker>,
    apps: Arc<apps::Broker>,
    artifacts: Option<Arc<artifacts::Broker>>,
    workspace_files: Arc<files::Broker>,
    terminal_files: Arc<terminal_files::Service>,
    clipboard_images: Arc<clipboard_images::Broker>,
    dropped_files: Arc<dropped_files::Broker>,
    git_history: Arc<git_history::Broker>,
    work: Arc<work::Broker>,
    work_binding: Arc<work_binding::Broker>,
    work_transfer: Arc<work_transfer::Broker>,
    work_memory_body: Arc<tokio::sync::Semaphore>,
    operator_write_bodies: Arc<tokio::sync::Semaphore>,
    operator_exec_bodies: Arc<tokio::sync::Semaphore>,
    operator_requests: Arc<operator_requests::Broker>,
    agents: Arc<agents::Context>,
    agent_summaries: Arc<agent_summary::Service>,
    summary_settings: agent_summary::settings::SummarySettingsStore,
    web_preferences: web_preferences::store::WebPreferencesStore,
    desktop_settings: desktop_share::settings::DesktopSettingsStore,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    desktop_owner: Arc<desktop_share::Owner>,
    cdp: Arc<cdp_share::Service>,
    custom_commands: Arc<custom_commands::Service>,
    agent_usage: Arc<agent_usage::Broker>,
    resource_monitor: Arc<resource_monitor::Broker>,
    session_tools: Arc<session_tools::Service>,
    fork_readiness: Arc<ws::ForkReadiness>,
    questions: Arc<questions::Broker>,
    notifications: Arc<notifications::Broker>,
    notification_reply_receipts: Arc<ws::notifications::reply_receipts::Receipts>,
    desktop_conversation: Arc<std::sync::Mutex<desktop_conversation::Registry>>,
    desktop_engines: Vec<sodashitsu_protocol::desktop_conversation::Engine>,
    preview_controller: Arc<ws::PreviewController>,
    schedules: schedules::Broker,
    reminders: reminders::Broker,
    access: tls::Access,
    transport_slots: Arc<tokio::sync::Semaphore>,
    actor: Option<bridge::realm::Actor>,
    ws_output: Option<Arc<ws::publication::Output>>,
    #[cfg(all(test, target_os = "linux"))]
    ws_output_test: Arc<ws::publication::TestOutput>,
    machines: Arc<std::sync::OnceLock<machines::Handle>>,
    outbound_delegations: Arc<std::sync::OnceLock<Arc<machines::reverse::OutboundDelegations>>>,
    hook_token: String,
    #[cfg(all(test, target_os = "linux"))]
    bridge_realms: Arc<std::sync::OnceLock<bridge::realm::WeakRealms>>,
}
impl Shared {
    pub(super) fn is_actor(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        {
            self.actor.is_some()
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        {
            false
        }
    }
}
/// A stopped runtime is complete only after accepted IO and client guards settle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopReport {
    pub complete: bool,
}
pub struct Server;

#[cfg(target_os = "linux")]
pub use bridge::local_tui::Session as LocalTerminalSession;

#[cfg(target_os = "linux")]
pub async fn local_terminal_session(state_dir: PathBuf) -> Result<LocalTerminalSession> {
    if !state_dir.is_absolute() {
        return Err(Error::InvalidConfig);
    }
    tokio::time::timeout(
        Duration::from_secs(10),
        bridge::local_tui::attach(state_dir),
    )
    .await
    .map_err(|_| Error::Unavailable)?
}
pub struct ServerHandle {
    address: SocketAddr,
    token: Option<Secret>,
    shared: Arc<Shared>,
    manager: Option<JoinHandle<Result<StopReport>>>,
    #[cfg(target_os = "linux")]
    handoff_result: Option<handoff::LastHandoff>,
}
impl std::fmt::Debug for ServerHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerHandle")
            .field("address", &self.address)
            .field("status", &self.shared.clients.status())
            .finish_non_exhaustive()
    }
}
struct ManagerGuard(Arc<Clients>);
impl Drop for ManagerGuard {
    fn drop(&mut self) {
        self.0.stop();
    }
}
async fn auth_command(auth: &AuthService, command: Command) -> Result<Reply> {
    let mut operation = auth.submit(command).map_err(|_| Error::Internal)?;
    operation.wait().await.map_err(|_| Error::Persistence)
}
async fn finish_auth(auth: &AuthService, files: &StateFiles) -> Result<()> {
    let mut operation = loop {
        match auth.submit(Command::Shutdown) {
            Ok(operation) => break operation,
            Err(crate::auth::Error::Busy) => tokio::time::sleep(Duration::from_millis(1)).await,
            Err(_) => return Err(Error::Persistence),
        }
    };
    let result = operation.wait().await;
    auth.wait_stopped().await.map_err(|_| Error::Internal)?;
    // Reply delivery and worker/resource Drop can run on different executor threads.
    while auth.health() != Health::Stopped || files.in_flight() != 0 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    result.map(|_| ()).map_err(|_| Error::Persistence)
}
#[cfg(target_os = "linux")]
async fn failed_machine_start(
    shared: Arc<Shared>,
    mut bridge: Option<bridge::service::Owner>,
    machines: Option<machines::Owner>,
    error: Error,
) -> Error {
    shared.clients.stop();
    let mut cleanup =
        tokio::spawn(
            async move { transport::finish_services(shared, bridge.as_mut(), machines).await },
        );
    match tokio::time::timeout(DRAIN_TIMEOUT, &mut cleanup).await {
        Ok(Ok(Ok(_))) => error,
        _ => Error::ShutdownIncomplete,
    }
}
impl Server {
    pub async fn start(config: Config) -> Result<ServerHandle> {
        Self::start_with_operator_cli(config, None).await
    }

    /// The installed entry point supplies the paired executable for machine operator runs.
    pub async fn start_with_operator_cli(
        config: Config,
        operator_cli: Option<PathBuf>,
    ) -> Result<ServerHandle> {
        Self::start_with_handoff(config, operator_cli, None).await
    }

    /// Entry point used by `soda serve` with optional live-handoff nonce captured before runtime start.
    pub async fn start_with_handoff(
        config: Config,
        operator_cli: Option<PathBuf>,
        handoff_nonce: Option<String>,
    ) -> Result<ServerHandle> {
        let sources = sodashitsu_work_inspection::TrustedSources::new(
            std::env::var_os("HOME").map(PathBuf::from),
            std::env::var_os("CODEX_HOME").map(PathBuf::from),
            std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from),
            Some(PathBuf::from("/etc/codex/skills")),
        );
        Self::start_owned(
            config,
            sources,
            operator_cli,
            handoff_nonce,
            #[cfg(test)]
            None,
        )
        .await
    }
    #[cfg(test)]
    async fn start_with_work_sources(
        config: Config,
        sources: sodashitsu_work_inspection::TrustedSources,
    ) -> Result<ServerHandle> {
        Self::start_owned(config, sources, None, None, None).await
    }
    #[cfg(all(test, target_os = "linux"))]
    async fn start_failing_after_bridge(config: Config) -> (Result<ServerHandle>, String) {
        let (send, mut receive) = tokio::sync::oneshot::channel();
        let result = Self::start_owned(
            config,
            sodashitsu_work_inspection::TrustedSources::new(None, None, None, None),
            None,
            None,
            Some(send),
        )
        .await;
        (result, receive.try_recv().unwrap())
    }
    async fn start_owned(
        config: Config,
        sources: sodashitsu_work_inspection::TrustedSources,
        operator_cli: Option<PathBuf>,
        handoff_nonce: Option<String>,
        #[cfg(test)] fail_after_bridge: Option<tokio::sync::oneshot::Sender<String>>,
    ) -> Result<ServerHandle> {
        #[cfg(not(target_os = "linux"))]
        let _ = handoff_nonce;
        config.validate()?;
        #[cfg(target_os = "linux")]
        let state_dir_for_handoff = config.state_dir.clone();
        #[cfg(target_os = "linux")]
        let mut taken_handoff = handoff::take_handoff(&config.state_dir, handoff_nonce.as_deref());
        #[cfg(target_os = "linux")]
        let bind_addr = match &taken_handoff {
            handoff::TakenHandoff::Taken { listen, .. } => *listen,
            _ => config.listen,
        };
        #[cfg(not(target_os = "linux"))]
        let bind_addr = config.listen;
        let tls = tls::prepare(config.tls).await?;
        let clients = Clients::new();
        let guard = ManagerGuard(clients.clone());
        let (files, existing) = StateFiles::open(config.state_dir, clients.clone()).await?;
        let notification_state = files.load_notifications().await?;
        let schedule_store = schedules::Store::load(files.clone(), schedules::now()?).await?;
        let reminder_data = files.load_reminders().await;
        let machine_store = machines::prepare(files.clone(), clients.clone()).await?;
        let preferences = displays::settings::load(files.clone()).await?;
        let custom_commands = custom_commands::Service::load(files.clone()).await?;
        let web_preferences =
            web_preferences::store::WebPreferencesStore::load(files.clone(), clients.clone())
                .await?;
        let summary_settings =
            agent_summary::settings::SummarySettingsStore::load(files.clone(), clients.clone())
                .await?;
        let desktop_settings =
            desktop_share::settings::DesktopSettingsStore::load(files.clone(), clients.clone())
                .await?;
        let assistant_settings = Arc::new(assistant_settings::Service::load(
            files.directory().to_owned(),
        ));
        if let Some(document) = &existing {
            panes::preflight(document)?;
        }
        let listener = TcpListener::bind(bind_addr)
            .await
            .map_err(|_| Error::Bind)?;
        let address = listener.local_addr().map_err(|_| Error::Bind)?;
        let cdp = cdp_share::Service::load(
            files.clone(),
            format!("http://localhost:{}", address.port()),
        )
        .await?;
        #[cfg(target_os = "linux")]
        let handoff_pane_socket = match &mut taken_handoff {
            handoff::TakenHandoff::Taken { pane_socket, .. } => pane_socket.take(),
            _ => None,
        };
        #[cfg(target_os = "linux")]
        let invocation_endpoint = match handoff_pane_socket {
            Some((name, fd)) => pane_invocation::Endpoint::adopt(name, fd)
                .or_else(|_| pane_invocation::Endpoint::bind())?,
            None => pane_invocation::Endpoint::bind()?,
        };
        let document = files.initialize_domain(existing).await?;
        let auth = AuthService::start(files.clone(), Options::default(), clients.clone())
            .map_err(|_| Error::Internal)?;
        auth_command(&auth, Command::Initialize).await?;
        let token = match auth_command(&auth, Command::EnsureToken).await? {
            Reply::TokenIssue { token, .. } => token,
            _ => return Err(Error::Internal),
        };
        if clients.status() != Status::Running || auth.health() != Health::Ready {
            return Err(Error::Persistence);
        }
        if assistant_settings.is_enabled() {
            let assistant_url = if address.ip().is_unspecified() {
                format!("http://127.0.0.1:{}", address.port())
            } else {
                format!("http://{address}")
            };
            if let Ok(Reply::Session { session_id }) = auth_command(
                &auth,
                Command::IssueSession {
                    expected_version: None,
                },
            )
            .await
            {
                assistant_settings.ensure_started_on_boot(&assistant_url, session_id.expose());
            }
        }
        let mut hook_token_bytes = [0u8; 32];
        getrandom::fill(&mut hook_token_bytes).map_err(|_| Error::Internal)?;
        let hook_token: String = hook_token_bytes
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        #[cfg(target_os = "linux")]
        let invocation_name = Some(invocation_endpoint.name().to_owned());
        #[cfg(not(target_os = "linux"))]
        let invocation_name = None;
        #[cfg(target_os = "linux")]
        let hook_endpoint = None;
        #[cfg(not(target_os = "linux"))]
        let hook_endpoint = Some((
            format!("http://127.0.0.1:{}/api/v1/hooks/pane-session", address.port()),
            hook_token.clone(),
        ));
        let panes = panes::Hub::start_with_hook(
            document,
            files.clone(),
            auth.clone(),
            clients.clone(),
            invocation_name,
            address.port(),
            hook_endpoint,
        )?;
        #[cfg(target_os = "linux")]
        let initial_handoff: Option<handoff::LastHandoff> =
            match std::mem::replace(&mut taken_handoff, handoff::TakenHandoff::None) {
                handoff::TakenHandoff::Taken {
                    id,
                    panes: adopted_panes,
                    dropped,
                    ..
                } => {
                    let (adopted, extra_dropped) = panes.adopt_handoff(adopted_panes).await?;
                    Some(handoff::LastHandoff {
                        id,
                        adopted,
                        dropped: dropped + extra_dropped,
                        at_ms: std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_millis() as u64,
                        error: None,
                    })
                }
                handoff::TakenHandoff::Broken(reason) => Some(handoff::LastHandoff {
                    id: String::new(),
                    adopted: 0,
                    dropped: 0,
                    at_ms: std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as u64,
                    error: Some(reason),
                }),
                handoff::TakenHandoff::None => None,
            };
        let mut access = tls::Access::new(address, tls.as_ref());
        access.load_allowed_origins_file(files.directory(), address);
        let extensions = extensions::Host::start(
            files.clone(),
            clients.clone(),
            auth.clone(),
            panes.source(),
            &access.origin,
            preferences,
            panes.task_handle(),
        )?;
        let displays = extensions.displays();
        let apps = extensions.apps();
        let artifacts = extensions.artifacts();
        apps.bind(panes.app_handle())?;
        let clock = Arc::new(sodashitsu_extension_host::controller::runtime::RealClock::default());
        let workspace_files = files::Broker::new(
            auth.clone(),
            panes.source(),
            clients.clone(),
            files.clone(),
            clock.clone(),
        )
        .map_err(|_| Error::Internal)?;
        let work = work::Broker::new(
            auth.clone(),
            panes.source(),
            clients.clone(),
            files.clone(),
            workspace_files.clone(),
            clock.clone(),
            sources,
        )
        .map_err(|_| Error::Internal)?;
        let panes = Arc::new(panes);
        let (schedules, scheduler) =
            schedules::Broker::prepare(schedule_store, panes.clone(), clients.clone())?;
        let (reminders, reminder_owner) =
            reminders::Broker::prepare(files.clone(), clients.clone(), reminder_data);
        let agents = panes.agent_context();
        let clipboard_images = clipboard_images::Broker::new(files.clone(), panes.clone());
        clipboard_images.prune_on_start().await;
        let dropped_files = dropped_files::Broker::new(files.clone(), panes.clone());
        dropped_files.prune_on_start().await;
        let agent_usage = agent_usage::Broker::new(clients.clone(), agents.clone());
        let resource_monitor = resource_monitor::Broker::new(clients.clone());
        let session_tools = session_tools::Service::new(files.clone(), clients.clone());
        let questions = questions::Broker::new(clients.clone(), agents.clone());
        let notifications = notifications::Broker::start(
            notification_state,
            files.clone(),
            panes.clone(),
            clients.clone(),
        );
        let work_binding = work_binding::Broker::new(panes.clone(), files.clone(), clients.clone());
        let operator_requests = Arc::new(operator_requests::Broker::new(
            panes.clone(),
            workspace_files.clone(),
            clients.clone(),
            clock,
            operator_cli,
        ));
        let desktop_engines = operator_requests
            .desktop_engines(files.directory().to_owned())
            .await;
        let work_transfer = work_transfer::Broker::new(files.clone(), clients.clone());
        let shared = Arc::new(Shared {
            custom_commands,
            login_attempts: Arc::default(),
            agent_integrations: agent_integrations::Service::new(),
            assistant_settings,
            agents,
            agent_summaries: agent_summary::Service::new(files.directory())?,
            summary_settings,
            web_preferences,
            desktop_settings,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            desktop_owner: Arc::new(desktop_share::Owner::default()),
            cdp,
            agent_usage,
            resource_monitor,
            session_tools,
            fork_readiness: Arc::default(),
            questions,
            notifications,
            notification_reply_receipts: Arc::default(),
            desktop_conversation: Arc::new(std::sync::Mutex::new(
                desktop_conversation::Registry::new(),
            )),
            desktop_engines,
            preview_controller: Arc::default(),
            schedules,
            reminders,
            auth,
            clients: clients.clone(),
            files,
            panes,
            extensions: Arc::new(extensions),
            displays,
            apps,
            artifacts,
            git_history: git_history::Broker::new(clients.clone(), workspace_files.clone()),
            workspace_files,
            terminal_files: terminal_files::Service::new()?,
            clipboard_images,
            dropped_files,
            work,
            work_binding,
            work_transfer,
            work_memory_body: Arc::new(tokio::sync::Semaphore::new(4)),
            operator_write_bodies: Arc::new(tokio::sync::Semaphore::new(2)),
            operator_exec_bodies: Arc::new(tokio::sync::Semaphore::new(2)),
            operator_requests,
            access,
            transport_slots: Arc::new(tokio::sync::Semaphore::new(transport::CONNECTIONS)),
            actor: None,
            ws_output: None,
            #[cfg(all(test, target_os = "linux"))]
            ws_output_test: Arc::default(),
            machines: Arc::new(std::sync::OnceLock::new()),
            outbound_delegations: Arc::new(std::sync::OnceLock::new()),
            hook_token,
            #[cfg(all(test, target_os = "linux"))]
            bridge_realms: Arc::new(std::sync::OnceLock::new()),
        });
        shared.panes.bind_auto_shared(&shared)?;
        #[cfg(target_os = "linux")]
        let (bridge, local_tui, bridge_in_process_tx) = match bridge::service::start(shared.clone()).await {
            Ok(bridge) => bridge,
            Err(error) => return Err(failed_machine_start(shared.clone(), None, None, error).await),
        };
        #[cfg(target_os = "linux")]
        {
            let outbound = machines::reverse::OutboundDelegations::new(
                shared.files.directory().to_owned(),
                bridge_in_process_tx,
            );
            let _ = shared.outbound_delegations.set(outbound.clone());
            outbound.start_from_disk();
        }
        #[cfg(target_os = "linux")]
        let machine_start = {
            #[cfg(test)]
            if let Some(name) = fail_after_bridge {
                let _ = name.send(invocation_endpoint.name().to_owned());
                Err(Error::Internal)
            } else {
                machines::start(
                    bridge.instance(),
                    machine_store,
                    clients.clone(),
                    shared.files.directory().to_owned(),
                )
                .await
            }
            #[cfg(not(test))]
            {
                machines::start(
                    bridge.instance(),
                    machine_store,
                    clients.clone(),
                    shared.files.directory().to_owned(),
                )
                .await
            }
        };
        #[cfg(target_os = "linux")]
        let machine_owner = match machine_start {
            Ok((handle, owner)) => {
                if shared.machines.set(handle).is_err() {
                    return Err(failed_machine_start(
                        shared.clone(),
                        Some(bridge),
                        Some(owner),
                        Error::Internal,
                    )
                    .await);
                }
                owner
            }
            Err(error) => {
                return Err(failed_machine_start(shared.clone(), Some(bridge), None, error).await);
            }
        };
        #[cfg(target_os = "linux")]
        if let Err(error) = shared.panes.refresh_graph_remote().await {
            return Err(failed_machine_start(
                shared.clone(),
                Some(bridge),
                Some(machine_owner),
                error,
            )
            .await);
        }
        let owned = shared.clone();
        #[cfg(target_os = "linux")]
        let handoff_result = initial_handoff.clone();
        #[cfg(target_os = "linux")]
        let pane_socket_handle = invocation_endpoint.clone_handle();
        #[cfg(target_os = "linux")]
        let handoff_socket = handoff::start_control_socket(
            state_dir_for_handoff,
            address,
            shared.clone(),
            Arc::new(std::sync::Mutex::new(initial_handoff)),
            handoff::ExecSpec::from_current_process(),
            pane_socket_handle,
        )
        .ok();
        let manager = tokio::spawn(async move {
            let _guard = guard;
            #[cfg(target_os = "linux")]
            {
                let invocations = invocation_endpoint.start(owned.clone());
                let schedules = tokio::spawn(scheduler.run());
                let reminders = tokio::spawn(reminder_owner.run());
                let report = transport::run(
                    listener,
                    owned,
                    tls.map(|tls| tls.acceptor),
                    bridge,
                    local_tui,
                    machine_owner,
                    invocations,
                    schedules,
                    reminders,
                )
                .await;
                if let Some(sock) = handoff_socket {
                    sock.stop();
                }
                report
            }
            #[cfg(not(target_os = "linux"))]
            {
                #[cfg(target_os = "windows")]
                let (mut win_bridge, bridge_in_process_tx) =
                    bridge::service::start_in_process(owned.clone()).await?;
                #[cfg(target_os = "windows")]
                {
                    let outbound = machines::reverse::OutboundDelegations::new(
                        owned.files.directory().to_owned(),
                        bridge_in_process_tx,
                    );
                    let _ = owned.outbound_delegations.set(outbound.clone());
                    outbound.start_from_disk();
                }
                #[cfg(target_os = "windows")]
                let runtime_id = win_bridge.instance();
                #[cfg(not(target_os = "windows"))]
                let runtime_id = uuid::Uuid::new_v4();
                let (machine_handle, machine_owner) = machines::start(
                    runtime_id,
                    machine_store,
                    clients.clone(),
                    owned.files.directory().to_owned(),
                )
                .await?;
                let _ = owned.machines.set(machine_handle);
                let schedules = tokio::spawn(scheduler.run());
                let reminders = tokio::spawn(reminder_owner.run());
                let report =
                    transport::run(listener, owned, tls.map(|tls| tls.acceptor), machine_owner)
                        .await;
                #[cfg(target_os = "windows")]
                {
                    win_bridge.stop();
                    let _ = win_bridge.wait().await;
                }
                schedules.abort();
                reminders.abort();
                report
            }
        });
        Ok(ServerHandle {
            address,
            token,
            shared,
            manager: Some(manager),
            #[cfg(target_os = "linux")]
            handoff_result,
        })
    }
    /// Explicit offline credential rotation. Refuses ownership held by a running server.
    pub async fn reset_token(state_dir: PathBuf) -> Result<Secret> {
        if !cfg!(any(target_os = "linux", target_os = "windows")) {
            return Err(Error::Unsupported);
        }
        if !state_dir.is_absolute() {
            return Err(Error::InvalidConfig);
        }
        let clients = Clients::new();
        let (files, _) = StateFiles::open(state_dir, clients.clone()).await?;
        let auth = AuthService::start(files.clone(), Options::default(), clients)
            .map_err(|_| Error::Internal)?;
        let reply = auth_command(&auth, Command::ResetToken).await?;
        tokio::time::timeout(DRAIN_TIMEOUT, finish_auth(&auth, &files))
            .await
            .map_err(|_| Error::ShutdownIncomplete)??;
        match reply {
            Reply::ResetToken { token } => Ok(token),
            _ => Err(Error::Internal),
        }
    }
}
impl ServerHandle {
    pub fn address(&self) -> SocketAddr {
        self.address
    }
    pub fn url(&self) -> String {
        self.shared.access.origin.clone()
    }
    pub fn take_initial_token(&mut self) -> Option<Secret> {
        self.token.take()
    }
    #[cfg(windows)]
    pub async fn issue_local_session(&self) -> Result<Secret> {
        match auth_command(
            &self.shared.auth,
            Command::IssueSession {
                expected_version: None,
            },
        )
        .await?
        {
            Reply::Session { session_id } => Ok(session_id),
            _ => Err(Error::Internal),
        }
    }
    #[cfg(target_os = "linux")]
    pub fn handoff_result(&self) -> Option<&handoff::LastHandoff> {
        self.handoff_result.as_ref()
    }
    /// Auto-start restored terminal panes that are not already running (e.g. cold restart
    /// without live handoff), and create a default workspace when empty — matching TypeScript
    /// `SessionService.restore()` + `ensureNotEmpty()`.
    pub async fn auto_start_restored_panes(&self) -> usize {
        if let Ok(doc) = self.shared.panes.current()
            && doc.snapshot().workspaces.is_empty()
        {
            #[cfg(target_os = "windows")]
            let (cwd, shell) = {
                let cwd = std::env::var("USERPROFILE")
                    .or_else(|_| std::env::var("HOME"))
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        std::env::current_dir()
                            .ok()
                            .map(|p| p.to_string_lossy().into_owned())
                    })
                    .unwrap_or_else(|| r"C:\".to_owned());
                let pwsh = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
                let shell = std::env::var("SODA_SHELL")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        std::path::Path::new(pwsh)
                            .is_file()
                            .then(|| pwsh.to_owned())
                    })
                    .or_else(|| std::env::var("COMSPEC").ok())
                    .unwrap_or_else(|| r"C:\Windows\System32\cmd.exe".to_owned());
                (cwd, shell)
            };
            #[cfg(not(target_os = "windows"))]
            let (cwd, shell) = {
                let cwd = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_owned());
                let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_owned());
                (cwd, shell)
            };
            let _ = self.shared.panes.ensure_not_empty(cwd, shell).await;
        }
        let Ok(doc) = self.shared.panes.current() else {
            return 0;
        };
        let mut started = 0usize;
        for ws in &doc.snapshot().workspaces {
            for tab in &ws.tabs {
                for pane in &tab.panes {
                    if matches!(
                        pane.content,
                        sodashitsu_domain::PaneContent::Terminal { .. }
                    ) && self.shared.panes.auto_start_terminal(pane.id).await.is_ok()
                    {
                        started += 1;
                    }
                }
            }
        }
        let panes = self.shared.panes.clone();
        let clients = self.shared.clients.clone();
        #[cfg(target_os = "linux")]
        let state_dir_bg = self.shared.files.directory().to_path_buf();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(30));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            interval.tick().await;
            while clients.status() == lifecycle::Status::Running {
                interval.tick().await;
                if clients.status() != lifecycle::Status::Running {
                    break;
                }
                let _ = panes.flush_pane_histories_internal().await;
                #[cfg(target_os = "linux")]
                web_extras::check_reverse_connections(&state_dir_bg).await;
            }
        });
        started
    }
    /// Cancelling this wait does not remove the manager or abandon its cleanup.
    pub async fn wait(&mut self) -> Result<StopReport> {
        let result = self.manager.as_mut().ok_or(Error::Closed)?.await;
        self.manager.take();
        result.map_err(|_| Error::Internal)?
    }
    pub async fn shutdown(mut self) -> Result<StopReport> {
        self.shared.clients.stop();
        self.wait().await
    }
}
impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.shared.clients.stop();
    }
}

const DRAIN_TIMEOUT: Duration = Duration::from_secs(10);

/// Fixed `soda bridge` stdio entry point. Its directory arrives only in the
/// bounded Connect frame, never a shell argument or an environment override.
pub async fn bridge_stdio() -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        bridge::stdio::run().await
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err(Error::Unsupported)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn disconnected_workspace_create_and_shutdown_settle_child_domain_save_and_lease() {
        let directory = std::env::temp_dir().join(format!(
            "soda-domain-http-owner-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let config = Config {
            state_dir: directory.clone(),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        };
        let mut server = Server::start(config.clone()).await.unwrap();
        let token = server.take_initial_token().unwrap();
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(4))
            .build()
            .unwrap();
        let response = client
            .post(format!("{}/api/v1/login", server.url()))
            .json(&serde_json::json!({"token":token.expose()}))
            .send()
            .await
            .unwrap();
        let cookie = response.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let (entered, release) = server.shared.files.pause_next_domain_save();
        let clients = server.shared.clients.clone();
        let url = server.url();
        let request = tokio::spawn(async move {
            client
                .post(format!("{url}/api/v1/workspaces"))
                .header("cookie", cookie)
                .json(&serde_json::json!({"cwd":"/tmp","shell":"/bin/sh"}))
                .send()
                .await
        });
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        request.abort();
        let _ = request.await;
        let mut shutdown = tokio::spawn(server.shutdown());
        tokio::time::timeout(Duration::from_secs(1), async {
            while clients.status() == Status::Running {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let waited = tokio::time::timeout(Duration::from_millis(30), &mut shutdown)
            .await
            .is_err();
        let locked = matches!(Server::start(config.clone()).await, Err(Error::StateInUse));
        let before = sodashitsu_domain::SessionDocument::parse(
            &std::fs::read(directory.join("session.json")).unwrap(),
        )
        .unwrap();
        drop(release);
        let report = tokio::time::timeout(Duration::from_secs(4), shutdown)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let after = sodashitsu_domain::SessionDocument::parse(
            &std::fs::read(directory.join("session.json")).unwrap(),
        )
        .unwrap();
        let server = Server::start(config).await.unwrap();
        server.shutdown().await.unwrap();
        std::fs::remove_dir_all(directory).unwrap();
        assert!(waited && locked && report.complete);
        assert!(before.snapshot().workspaces.is_empty());
        assert_eq!(after.snapshot().workspaces.len(), 1);
    }
    #[tokio::test]
    async fn failed_manager_join_is_consumed_before_another_wait() {
        let directory = std::env::temp_dir().join(format!(
            "soda-manager-error-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let mut server = Server::start(Config {
            state_dir: directory.clone(),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        })
        .await
        .unwrap();
        server.manager.as_ref().unwrap().abort();
        assert_eq!(server.wait().await, Err(Error::Internal));
        assert_eq!(server.wait().await, Err(Error::Closed));
        finish_auth(&server.shared.auth, &server.shared.files)
            .await
            .unwrap();
        drop(server);
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn disconnected_http_login_and_shutdown_keep_accepted_save_and_lease() {
        let directory = std::env::temp_dir().join(format!(
            "soda-auth-owner-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let config = Config {
            state_dir: directory.clone(),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        };
        let mut server = Server::start(config.clone()).await.unwrap();
        let token = server.take_initial_token().unwrap();
        let url = server.url();
        let clients = server.shared.clients.clone();
        let (entered, release) = server.shared.files.pause_next_auth_save();
        let _ = rustls::crypto::ring::default_provider().install_default();
        let request = tokio::spawn(async move {
            reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .timeout(Duration::from_secs(3))
                .build()
                .unwrap()
                .post(format!("{url}/api/v1/login"))
                .json(&serde_json::json!({"token":token.expose()}))
                .send()
                .await
        });
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        request.abort();
        let _ = request.await;
        let mut shutdown = tokio::spawn(server.shutdown());
        tokio::time::timeout(Duration::from_secs(1), async {
            while clients.status() == Status::Running {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(30), &mut shutdown)
                .await
                .is_err()
        );
        assert_eq!(
            Server::start(config.clone()).await.unwrap_err(),
            Error::StateInUse
        );
        let before = std::fs::read(directory.join("auth.json")).unwrap();
        assert_eq!(
            crate::auth::AuthData::parse(&before)
                .unwrap()
                .session_count(),
            0
        );
        drop(release);
        assert!(
            tokio::time::timeout(Duration::from_secs(4), shutdown)
                .await
                .unwrap()
                .unwrap()
                .unwrap()
                .complete
        );
        let after = std::fs::read(directory.join("auth.json")).unwrap();
        assert_eq!(
            crate::auth::AuthData::parse(&after)
                .unwrap()
                .session_count(),
            1
        );
        let mut restarted = Server::start(config).await.unwrap();
        assert!(restarted.take_initial_token().is_none());
        restarted.shutdown().await.unwrap();
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn ws_input_wait_timeout_is_unknown_and_accepted_job_still_settles_once() {
        use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
        use futures_util::{SinkExt, StreamExt};
        use serde_json::{Value, json};
        use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
        let directory = std::env::temp_dir().join(format!(
            "soda-input-unknown-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let mut server = Server::start(Config {
            state_dir: directory.clone(),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        })
        .await
        .unwrap();
        let token = server.take_initial_token().unwrap();
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let response = client
            .post(format!("{}/api/v1/login", server.url()))
            .json(&json!({"token":token.expose()}))
            .send()
            .await
            .unwrap();
        let cookie = response.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let secret = server.shared.auth.cookies().parse(Some(&cookie)).unwrap();
        let ids = server
            .shared
            .panes
            .call(
                secret.clone(),
                panes::Operation::Create {
                    cwd: directory.to_str().unwrap().into(),
                    shell: "/bin/sh".into(),
                },
            )
            .await
            .unwrap();
        let pane = uuid::Uuid::parse_str(ids["pane_id"].as_str().unwrap()).unwrap();
        let info = server
            .shared
            .panes
            .call(secret.clone(), panes::Operation::Status(pane))
            .await
            .unwrap();
        let mut request = format!("ws://{}/api/v1/ws", server.address())
            .into_client_request()
            .unwrap();
        for (key, value) in [
            ("cookie", cookie),
            ("origin", server.url()),
            ("sec-websocket-protocol", "soda.v1".into()),
        ] {
            request.headers_mut().insert(key, value.parse().unwrap());
        }
        let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        let _welcome = socket.next().await.unwrap().unwrap();
        let (entered, release) = server.shared.files.pause_next_domain_save();
        let owned = server.shared.clone();
        let create_secret = secret.clone();
        let cwd = directory.to_str().unwrap().to_owned();
        let creating = tokio::spawn(async move {
            owned
                .panes
                .call(
                    create_secret,
                    panes::Operation::Create {
                        cwd,
                        shell: "/bin/sh".into(),
                    },
                )
                .await
        });
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        socket.send(Message::Text(json!({"id":51,"method":"pane_input","params":{"pane_id":pane,"run_id":info["run_id"],"data_base64":URL_SAFE_NO_PAD.encode(b"printf '%s%s\\n' UNKNOWN_ SETTLED\n")}}).to_string().into())).await.unwrap();
        let observed = tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let text = socket.next().await.unwrap().unwrap().into_text().unwrap();
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["id"] == 51 {
                    break value;
                }
            }
        })
        .await;
        drop(release);
        let created = creating.await.unwrap().is_ok();
        let executed = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let current = server
                    .shared
                    .panes
                    .call(secret.clone(), panes::Operation::Info(pane))
                    .await
                    .unwrap();
                if current["terminal"]["screen"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|row| row.as_str().unwrap().trim() == "UNKNOWN_SETTLED")
                    .count()
                    == 1
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .is_ok();
        let complete = server.shutdown().await.unwrap().complete;
        std::fs::remove_dir_all(directory).unwrap();
        let observed = observed.unwrap();
        assert_eq!(observed["error"]["code"], "outcome_unknown");
        assert!(created && executed && complete);
    }
}
