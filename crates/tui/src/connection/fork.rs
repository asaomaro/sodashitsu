use super::{Endpoint, Error, OPEN_DEADLINE};
use hyper::upgrade::Upgraded;
use hyper_util::rt::TokioIo;
use sodashitsu_management_client::{
    CallError, Socket,
    agent_fork::{self, Location, Notice, Preview, Progress, Start, worktree},
};
use std::time::Duration;
use tokio::time::{Instant, sleep};
use uuid::Uuid;

pub(crate) struct Connection {
    socket: Socket<TokioIo<Upgraded>>,
}

const READ_TIME: Duration = Duration::from_secs(5);

pub(crate) enum WorktreePreview {
    Suggestion(worktree::Suggestion),
    Branch(worktree::Preview),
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

    pub(crate) async fn worktree_preview(
        &mut self,
        source: Location,
        branch: Option<&str>,
    ) -> Result<WorktreePreview, CallError> {
        let deadline = Instant::now() + Duration::from_secs(8);
        let interval = Duration::from_millis(300);
        let mut retries = 2;
        loop {
            let result = if let Some(branch) = branch {
                worktree::preview(&mut self.socket, source, branch, deadline)
                    .await
                    .map(WorktreePreview::Branch)
            } else {
                worktree::suggest(&mut self.socket, source, deadline)
                    .await
                    .map(WorktreePreview::Suggestion)
            };
            if retries == 0
                || Instant::now() + interval >= deadline
                || !matches!(&result, Err(CallError::Rejected(code)) if code == "capacity")
            {
                return result;
            }
            retries -= 1;
            sleep(interval).await;
        }
    }

    pub(crate) async fn start_worktree(
        &mut self,
        source: Location,
        branch: &str,
        preview_id: Uuid,
        git: worktree::GitPreview,
        first_notice: bool,
    ) -> Result<worktree::Receipt, CallError> {
        let now = Instant::now();
        worktree::start(
            &mut self.socket,
            source,
            branch,
            preview_id,
            git,
            worktree::StartOptions {
                first_notice,
                send_by: now + Duration::from_secs(2),
                reply_by: now + Duration::from_secs(38),
            },
        )
        .await
    }

    pub(crate) async fn status(
        &mut self,
        operation: Uuid,
        child: Location,
        deadline: Instant,
    ) -> Result<Progress, CallError> {
        agent_fork::status(
            &mut self.socket,
            operation,
            child,
            deadline.min(Instant::now() + READ_TIME),
        )
        .await
    }

    pub(crate) async fn notice_status(
        &mut self,
        operation: Uuid,
        child: Location,
        deadline: Instant,
    ) -> Result<Notice, CallError> {
        agent_fork::notice_status(
            &mut self.socket,
            operation,
            child,
            deadline.min(Instant::now() + READ_TIME),
        )
        .await
    }
}
