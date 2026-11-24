use super::{Endpoint, Error, OPEN_DEADLINE};
use hyper::upgrade::Upgraded;
use hyper_util::rt::TokioIo;
use sodashitsu_management_client::{
    CallError, Socket,
    agent_fork::{self, Location, Preview, Progress, Start},
};
use std::time::Duration;
use tokio::time::{Instant, sleep};
use uuid::Uuid;

pub(crate) struct Connection {
    socket: Socket<TokioIo<Upgraded>>,
}

impl Endpoint {
    pub(crate) async fn connect_fork(self, session: &str) -> Result<Connection, Error> {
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
    pub(crate) async fn preview(&mut self, source: Location) -> Result<Preview, CallError> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut reply = agent_fork::preview(&mut self.socket, source, deadline).await;
        for _ in 0..2 {
            if !matches!(&reply, Err(CallError::Rejected(code)) if code == "capacity") {
                break;
            }
            // The peek can share its per-run slot with the preceding peek.
            sleep(Duration::from_millis(300)).await;
            reply = agent_fork::preview(&mut self.socket, source, deadline).await;
        }
        reply
    }

    pub(crate) async fn start(
        &mut self,
        source: Location,
        preview_id: Uuid,
    ) -> Result<Start, CallError> {
        let now = Instant::now();
        agent_fork::start(
            &mut self.socket,
            source,
            Some(preview_id),
            now + Duration::from_secs(2),
            now + Duration::from_secs(25),
        )
        .await
    }

    pub(crate) async fn status(
        &mut self,
        operation: Uuid,
        child: Location,
    ) -> Result<Progress, CallError> {
        agent_fork::status(
            &mut self.socket,
            operation,
            child,
            Instant::now() + Duration::from_secs(5),
        )
        .await
    }
}
