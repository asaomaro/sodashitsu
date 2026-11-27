//! One physical management connection for the catalogue and one-shot resume.
use super::{Endpoint, Error, OPEN_DEADLINE};
use hyper::upgrade::Upgraded;
use hyper_util::rt::TokioIo;
use sodashitsu_domain::SessionDocument;
use sodashitsu_management_client::{
    CallError, Socket,
    agent_fork::Location,
    agent_history::{self, Catalogue, Child, Session},
};
use std::time::Duration;
use tokio::time::Instant;

pub(crate) struct Connection {
    socket: Socket<TokioIo<Upgraded>>,
}
impl Endpoint {
    pub(crate) async fn verify_history_source(
        &self,
        source: Location,
        session: &str,
    ) -> Result<bool, Error> {
        let current = self.current_run(source.pane_id, session).await?;
        Ok(current.pane_id == source.pane_id && current.run_id == source.run_id)
    }
    pub(crate) async fn connect_history(self, session: &str) -> Result<Connection, Error> {
        let socket = self.open_socket(session).await?;
        let socket = Socket::from_websocket(socket, Instant::now() + OPEN_DEADLINE)
            .await
            .map_err(|error| match error {
                CallError::InvalidReply => Error::Protocol,
                _ => Error::Transport,
            })?;
        Ok(Connection { socket })
    }
}
impl Connection {
    pub(crate) async fn state(
        &mut self,
        observe: &mut (impl FnMut(SessionDocument) + Send),
    ) -> Result<SessionDocument, CallError> {
        agent_history::state(
            &mut self.socket,
            Instant::now() + Duration::from_secs(10),
            observe,
        )
        .await
    }
    pub(crate) async fn list(
        &mut self,
        observe: &mut (impl FnMut(SessionDocument) + Send),
    ) -> Result<Catalogue, CallError> {
        agent_history::list_observe(
            &mut self.socket,
            None,
            "",
            Instant::now() + Duration::from_secs(10),
            observe,
        )
        .await
    }
    pub(crate) async fn resume(
        &mut self,
        source: Location,
        row: &Session,
        observe: &mut (impl FnMut(SessionDocument) + Send),
        before_send: impl FnMut() -> bool + Send,
    ) -> Result<Child, CallError> {
        let now = Instant::now();
        agent_history::resume_observe(
            &mut self.socket,
            source,
            row,
            now + Duration::from_secs(2),
            now + Duration::from_secs(25),
            observe,
            before_send,
        )
        .await
    }
    pub(crate) async fn next_state(&mut self) -> Result<SessionDocument, CallError> {
        self.socket.next_state().await
    }
    pub(crate) fn drain(
        &mut self,
        observe: &mut (impl FnMut(SessionDocument) + Send),
    ) -> Result<(), CallError> {
        self.socket.drain_state(observe)
    }
    pub(crate) async fn wait_closed(
        &mut self,
        observe: &mut (impl FnMut(SessionDocument) + Send),
    ) -> CallError {
        self.socket.wait_closed_observe(observe).await
    }
}
