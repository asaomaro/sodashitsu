//! One native owner of current state, authentication and bounded native transport.
mod http;
mod lifecycle;
mod panes;
mod storage;
mod tls;
mod transport;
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
    SpawnFailed,
    ObservationLimit,
    Unsupported,
    StateInUse,
    InvalidState,
    Persistence,
    Bind,
    Unauthorized,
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
            Self::SpawnFailed => "cannot start process",
            Self::ObservationLimit => "observation exceeds budget",
            Self::Unsupported => "native server runtime is not supported on this OS yet",
            Self::StateInUse => "state directory is already owned by another server",
            Self::InvalidState => "invalid or unsafe current state; files were not repaired",
            Self::Persistence => "state operation failed; server cannot continue",
            Self::Bind => "cannot bind the listener",
            Self::Unauthorized => "authentication required",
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
impl Config {
    fn validate(&self) -> Result<()> {
        if !cfg!(target_os = "linux") {
            return Err(Error::Unsupported);
        }
        if !self.state_dir.is_absolute() || (self.tls.is_none() && !self.listen.ip().is_loopback())
        {
            return Err(Error::InvalidConfig);
        }
        if let Some(tls) = &self.tls {
            tls.validate()?;
        }
        Ok(())
    }
}
struct Shared {
    auth: AuthService,
    clients: Arc<Clients>,
    files: Arc<StateFiles>,
    panes: panes::Hub,
    access: tls::Access,
}
/// A stopped runtime is complete only after accepted IO and client guards settle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopReport {
    pub complete: bool,
}
pub struct Server;
pub struct ServerHandle {
    address: SocketAddr,
    token: Option<Secret>,
    shared: Arc<Shared>,
    manager: Option<JoinHandle<Result<StopReport>>>,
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
    while auth.health() != Health::Stopped || files.pool.in_flight() != 0 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    result.map(|_| ()).map_err(|_| Error::Persistence)
}
impl Server {
    pub async fn start(config: Config) -> Result<ServerHandle> {
        config.validate()?;
        let tls = tls::prepare(config.tls).await?;
        let clients = Clients::new();
        let (files, existing) = StateFiles::open(config.state_dir, clients.clone()).await?;
        if let Some(document) = &existing {
            panes::preflight(document)?;
        }
        let listener = TcpListener::bind(config.listen)
            .await
            .map_err(|_| Error::Bind)?;
        let address = listener.local_addr().map_err(|_| Error::Bind)?;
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
        let panes = panes::Hub::start(document, files.clone(), auth.clone(), clients.clone())?;
        let access = tls::Access::new(address, tls.as_ref());
        let shared = Arc::new(Shared {
            auth,
            clients: clients.clone(),
            files,
            panes,
            access,
        });
        let guard = ManagerGuard(clients);
        let owned = shared.clone();
        let manager = tokio::spawn(async move {
            let _guard = guard;
            transport::run(listener, owned, tls.map(|tls| tls.acceptor)).await
        });
        Ok(ServerHandle {
            address,
            token,
            shared,
            manager: Some(manager),
        })
    }
    /// Explicit offline credential rotation. Refuses ownership held by a running server.
    pub async fn reset_token(state_dir: PathBuf) -> Result<Secret> {
        if !cfg!(target_os = "linux") {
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
}
