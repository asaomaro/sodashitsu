mod hub;
mod source;
pub(super) use source::Source;
#[cfg(test)]
pub(super) use source::scope_snapshot;
mod owner;
pub(crate) mod render;
mod snapshot;
use super::{
    Error, Result,
    lifecycle::{Clients, ConnectionGrant, Status},
    storage::StateFiles,
};
use crate::auth::{AuthService, Secret};
use sodashitsu_domain::SessionDocument;
use sodashitsu_pty::Geometry;
use std::{path::Path, sync::Arc};
use tokio::{
    sync::{Mutex, mpsc, oneshot, watch},
    task::JoinHandle,
};
use uuid::Uuid;

pub(super) enum Operation {
    Create {
        cwd: String,
        shell: String,
    },
    Remove(Uuid),
    Edit(sodashitsu_domain::Edit),
    Info(Uuid),
    Status(Uuid),
    Start(Uuid),
    Stop(Uuid, Uuid, ConnectionGrant),
    Input(Uuid, Uuid, ConnectionGrant, Vec<u8>),
    Resize(Uuid, Uuid, ConnectionGrant, Geometry),
    Observe(
        Uuid,
        Uuid,
        ConnectionGrant,
        oneshot::Sender<Result<render::Receiver>>,
    ),
}
struct Job {
    secret: Secret,
    operation: Operation,
    reply: oneshot::Sender<Result<serde_json::Value>>,
}
pub(super) struct Hub {
    send: mpsc::Sender<Job>,
    source: Source,
    auth: AuthService,
    clients: Arc<Clients>,
    join: Mutex<Option<JoinHandle<Result<()>>>>,
}
fn valid_path(value: &str) -> bool {
    value.len() <= 4096 && !value.contains('\0') && Path::new(value).is_absolute()
}
pub(super) fn preflight(document: &SessionDocument) -> Result<()> {
    let snapshot = document.snapshot();
    let mut count = 0usize;
    for workspace in &snapshot.workspaces {
        for tab in &workspace.tabs {
            for pane in &tab.panes {
                count += 1;
                if count > 64
                    || pane
                        .content
                        .terminal()
                        .is_some_and(|(cwd, shell)| !valid_path(cwd) || !valid_path(shell))
                {
                    return Err(Error::InvalidState);
                }
            }
        }
    }
    Ok(())
}
impl Hub {
    pub fn start(
        document: Arc<SessionDocument>,
        files: Arc<StateFiles>,
        auth: AuthService,
        clients: Arc<Clients>,
    ) -> Result<Self> {
        preflight(&document)?;
        let source = Source::new(document);
        let (send, receive) = mpsc::channel(32);
        let state = hub::State::new(source.clone(), files, auth.clone(), clients.clone())?;
        let future = hub::run(state, receive);
        Ok(Self {
            send,
            source,
            auth,
            clients,
            join: Mutex::new(Some(tokio::spawn(future))),
        })
    }
    pub fn source(&self) -> Source {
        self.source.clone()
    }
    pub fn changed(&self) -> watch::Receiver<Arc<SessionDocument>> {
        self.source.changed()
    }
    pub fn current(&self) -> Result<Arc<SessionDocument>> {
        self.source.current()
    }
    pub async fn call(&self, secret: Secret, operation: Operation) -> Result<serde_json::Value> {
        if self.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        if !self.auth.verify_session(Some(&secret)) {
            return Err(Error::Unauthorized);
        }
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job {
                secret,
                operation,
                reply,
            })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Error::Busy,
                mpsc::error::TrySendError::Closed(_) => Error::Closed,
            })?;
        receive.await.map_err(|_| Error::Internal)?
    }
    pub async fn observe(
        &self,
        secret: Secret,
        pane: Uuid,
        run: Uuid,
        grant: ConnectionGrant,
    ) -> Result<render::Receiver> {
        let (send, receive) = oneshot::channel();
        self.call(secret, Operation::Observe(pane, run, grant, send))
            .await?;
        receive.await.map_err(|_| Error::Closed)?
    }
    pub async fn wait_stopped(&self) -> Result<()> {
        let mut join = self.join.lock().await;
        let result = join.as_mut().ok_or(Error::Closed)?.await;
        join.take();
        result.map_err(|_| Error::ShutdownIncomplete)?
    }
}
