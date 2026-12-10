use super::Options;
use crate::{
    Failure, client, graph_reads,
    machines::Server,
    ws_client::{CallError, Socket},
};
use serde::Serialize;
use sodashitsu_management_client::agent_fork::{
    self, Location as Child, Notice, NoticeStage, Stage, Start, Unavailable,
    worktree::{self, GitReason, Preview, PreviewReason, Receipt},
};
use std::time::Duration;
use tokio::time::Instant;
use uuid::Uuid;

const READ_TIME: Duration = Duration::from_secs(10);
const SEND_TIME: Duration = Duration::from_secs(2);
const START_REPLY_TIME: Duration = Duration::from_secs(25);
const WORKTREE_START_REPLY_TIME: Duration = Duration::from_secs(38);
const POLL_INTERVAL: Duration = Duration::from_millis(350);

#[derive(Serialize)]
pub(super) struct Confirmed {
    pub operation_id: Uuid,
    pub child: Child,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_notice: Option<Notice>,
}

impl Options {
    pub(super) async fn execute(self) -> Result<Confirmed, Failure> {
        let server = Server::connect(self.url, self.ca_file).await?;
        let upgrade = server.request(reqwest::Method::GET, "api/v1/ws")?;
        let mut socket = Socket::connect(upgrade, &server.origin()).await?;
        let source = graph_reads::current_fork_source(
            &mut socket,
            &self.selector,
            Instant::now() + READ_TIME,
        )
        .await?;
        let source = Child::new(source.workspace_id(), source.pane_id(), source.run_id())
            .ok_or_else(not_sent)?;
        let (operation_id, child, worktree_path) = match self.worktree {
            Some(branch) => {
                let (id, child, path) =
                    start_worktree(&mut socket, source, &branch, self.first_notice).await?;
                (id, child, Some(path))
            }
            None => {
                let (id, child) = start(&mut socket, source).await?;
                (id, child, None)
            }
        };
        let (status, first_notice) = if let Some(wait) = self.wait {
            let confirmed_checkout =
                |error| with_worktree_path(error, "created worktree", worktree_path.as_deref());
            let deadline = Instant::now()
                .checked_add(wait)
                .ok_or_else(|| confirmed_checkout(wait_timeout(operation_id, child, None)))?;
            wait_ready(&mut socket, operation_id, child, deadline)
                .await
                .map_err(confirmed_checkout)?;
            let first_notice = if self.first_notice {
                Some(wait_notice(&mut socket, operation_id, child, deadline).await)
            } else {
                None
            };
            ("ready", first_notice)
        } else {
            ("launched", None)
        };
        Ok(Confirmed {
            operation_id,
            child,
            status,
            worktree_path,
            first_notice,
        })
    }
}

async fn start_worktree(
    socket: &mut Socket,
    source: Child,
    branch: &str,
    first_notice: bool,
) -> Result<(Uuid, Child, String), Failure> {
    let deadline = Instant::now() + READ_TIME;
    let mut preview = worktree::preview(socket, source, branch, deadline).await;
    for _ in 0..2 {
        if !matches!(&preview, Err(CallError::Rejected(code)) if code == "capacity")
            || Instant::now() + POLL_INTERVAL >= deadline
        {
            break;
        }
        tokio::time::sleep(POLL_INTERVAL).await;
        preview = worktree::preview(socket, source, branch, deadline).await;
    }
    let (preview_id, git) = match preview.map_err(preview_error)? {
        Preview::Available {
            preview_id, git, ..
        } => (preview_id, git),
        Preview::Unavailable {
            reason: PreviewReason::Agent(reason),
        } => {
            return Err(failure("ForkUnavailable", unavailable(reason)));
        }
        Preview::Unavailable {
            reason: PreviewReason::Git(reason),
        } => {
            return Err(worktree_rejected(reason));
        }
    };
    if git.branch_exists {
        return Err(worktree_rejected(GitReason::BranchExists));
    }
    if git.target_occupied {
        return Err(with_worktree_path(
            worktree_rejected(GitReason::TargetOccupied),
            "planned worktree",
            Some(&git.target_path),
        ));
    }
    let planned = git.target_path.clone();
    let now = Instant::now();
    let receipt = worktree::start(
        socket,
        source,
        branch,
        preview_id,
        git,
        worktree::StartOptions {
            first_notice,
            send_by: now + SEND_TIME,
            reply_by: now + WORKTREE_START_REPLY_TIME,
        },
    )
    .await
    .map_err(|error| with_worktree_path(start_error(error), "planned worktree", Some(&planned)))?;
    match receipt {
        Receipt::Unavailable { reason } => Err(failure("ForkUnavailable", unavailable(reason))),
        Receipt::CheckoutRejected { reason } => Err(worktree_rejected(reason)),
        Receipt::CheckoutNotStarted {
            operation_id,
            worktree_path,
        } => Err(with_worktree_path(
            at_child(
                "ForkWorktreeNotStarted",
                "Git did not start the checkout",
                operation_id,
                None,
            ),
            "planned worktree",
            Some(&worktree_path),
        )),
        Receipt::CheckoutUnconfirmed {
            operation_id,
            worktree_path,
        } => Err(with_worktree_path(
            at_child(
                "ForkWorktreeUnconfirmed",
                "the Git checkout outcome could not be confirmed",
                operation_id,
                None,
            ),
            "planned worktree",
            Some(&worktree_path),
        )),
        Receipt::CheckoutCreated {
            operation_id,
            worktree_path,
            fork,
        } => {
            let launched = match fork {
                Start::Unavailable { reason } if first_notice => Err(at_child(
                    "ForkUnavailable",
                    unavailable(reason),
                    operation_id,
                    None,
                )),
                fork => interpret_start(fork),
            };
            let (id, child) = launched.map_err(|error| {
                with_worktree_path(error, "created worktree", Some(&worktree_path))
            })?;
            Ok((id, child, worktree_path))
        }
    }
}

fn preview_error(error: CallError) -> Failure {
    match error {
        CallError::Rejected(code)
            if matches!(
                code.as_str(),
                "authentication_required"
                    | "agent_changed"
                    | "agent_not_found"
                    | "capacity"
                    | "invalid_request"
                    | "unsupported"
            ) =>
        {
            start_error(CallError::Rejected(code))
        }
        _ => failure(
            "ForkPreviewUnavailable",
            "the worktree could not be confirmed",
        ),
    }
}

fn worktree_rejected(reason: GitReason) -> Failure {
    let message = match reason {
        GitReason::NotGitRepository => "the selected terminal is outside a Git worktree",
        GitReason::NoHead => "the Git worktree has no commit to fork from",
        GitReason::InvalidBranch => "the branch name is invalid",
        GitReason::BranchNameConflict => {
            "the branch conflicts with the hierarchy of existing branches"
        }
        GitReason::GitUnavailable => "Git is unavailable on the server",
        GitReason::GitReadFailed => "the server could not inspect or prepare the Git checkout",
        GitReason::Changed => "the Git source or the planned checkout changed",
        GitReason::BranchExists => "the branch already exists",
        GitReason::TargetOccupied => "the worktree destination is already occupied",
        GitReason::RepositoryBusy => "another checkout is being prepared for this repository",
    };
    failure("ForkWorktreeRejected", message)
}

fn with_worktree_path(mut error: Failure, state: &str, path: Option<&str>) -> Failure {
    if let Some(path) = path {
        error.message.push_str(&format!(" [{state} {path:?}]"));
    }
    error
}

async fn start(socket: &mut Socket, source: Child) -> Result<(Uuid, Child), Failure> {
    let deadline = Instant::now() + READ_TIME;
    let mut preview = agent_fork::preview(socket, source, deadline).await;
    for _ in 0..2 {
        if !matches!(&preview, Err(CallError::Rejected(code)) if code == "capacity")
            || Instant::now() + POLL_INTERVAL >= deadline
        {
            break;
        }
        tokio::time::sleep(POLL_INTERVAL).await;
        preview = agent_fork::preview(socket, source, deadline).await;
    }
    let preview_id = match preview.map_err(|error| match error {
        CallError::Rejected(_) => start_error(error),
        _ => failure(
            "ForkPreviewUnavailable",
            "the current conversation could not be confirmed",
        ),
    })? {
        agent_fork::Preview::Available { preview_id, .. } => preview_id,
        agent_fork::Preview::Unavailable { reason } => {
            return Err(failure("ForkUnavailable", unavailable(reason)));
        }
    };
    let now = Instant::now();
    let receipt = agent_fork::start(
        socket,
        source,
        Some(preview_id),
        now + SEND_TIME,
        now + START_REPLY_TIME,
    )
    .await
    .map_err(start_error)?;
    interpret_start(receipt)
}

fn interpret_start(receipt: Start) -> Result<(Uuid, Child), Failure> {
    match receipt {
        Start::Launched {
            operation_id,
            child,
        } => Ok((operation_id, child)),
        Start::Unavailable { reason } => Err(failure("ForkUnavailable", unavailable(reason))),
        Start::ShellNotReady {
            operation_id,
            child,
        } => Err(at_child(
            "ForkShellNotReady",
            "the child terminal did not become ready",
            operation_id,
            Some(child),
        )),
        Start::Cancelled {
            operation_id,
            child,
        } => Err(at_child(
            "ForkCancelled",
            "the fork stopped before launch",
            operation_id,
            child,
        )),
        Start::OutcomeUnknown {
            operation_id,
            child,
        } => Err(at_child(
            "ForkOutcomeUnknown",
            "the server could not confirm the fork outcome",
            operation_id,
            child,
        )),
    }
}

async fn wait_ready(
    socket: &mut Socket,
    operation_id: Uuid,
    child: Child,
    deadline: Instant,
) -> Result<(), Failure> {
    let mut last = None;
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err(wait_timeout(operation_id, child, last));
        }
        let unreadable = || {
            at_child(
                "ForkStatusUnavailable",
                "could not confirm the state of the launched child",
                operation_id,
                Some(child),
            )
        };
        let response =
            agent_fork::status(socket, operation_id, child, deadline.min(now + READ_TIME)).await;
        if Instant::now() >= deadline {
            return Err(wait_timeout(operation_id, child, last));
        }
        let progress = response.map_err(|_| unreadable())?;
        if let Some(reason) = progress.reason {
            return Err(at_child(
                "ForkNotReady",
                &format!("the launched child did not become ready ({reason:?})"),
                operation_id,
                Some(child),
            ));
        }
        if progress.status == Stage::Ready {
            return Ok(());
        }
        last = Some(progress.status);
        tokio::time::sleep_until(deadline.min(Instant::now() + POLL_INTERVAL)).await;
    }
}

async fn wait_notice(
    socket: &mut Socket,
    operation_id: Uuid,
    child: Child,
    deadline: Instant,
) -> Notice {
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Notice::UNAVAILABLE;
        }
        let reply =
            agent_fork::notice_status(socket, operation_id, child, deadline.min(now + READ_TIME))
                .await;
        if Instant::now() >= deadline {
            return Notice::UNAVAILABLE;
        }
        match reply {
            Ok(notice) if notice.status == NoticeStage::Waiting => {}
            Ok(notice) => return notice,
            Err(CallError::Rejected(code)) if matches!(code.as_str(), "busy" | "capacity") => {}
            Err(_) => return Notice::UNAVAILABLE,
        }
        tokio::time::sleep_until(deadline.min(Instant::now() + POLL_INTERVAL)).await;
    }
}

#[cfg(test)]
mod notice_tests {
    use super::*;
    use crate::ws_client::tests::{pair, welcome};
    use futures_util::{SinkExt, StreamExt};
    use serde_json::{Value, json};
    use tokio_tungstenite::tungstenite::Message;

    #[tokio::test]
    async fn same_directory_retries_only_the_read_only_capacity_reply() {
        let id = Uuid::from_u128;
        let source = Child::new(id(1), id(2), id(3)).unwrap();
        let child = Child::new(id(1), id(4), id(5)).unwrap();
        let (socket, peer) = pair(true, welcome(), async move |mut peer| {
            for index in 1..=2 {
                let request = peer.next().await.unwrap().unwrap().into_text().unwrap();
                assert_eq!(serde_json::from_str::<Value>(&request).unwrap(),
                    json!({"id":index,"method":"agent_fork_preview","params":source}));
                let reply = if index == 1 { json!({"id":index,"error":{"code":"capacity"}}) }
                    else { json!({"id":index,"result":{"status":"available","engine":"codex",
                        "session_head":"aabbcc11","preview_id":id(6)}}) };
                peer.send(Message::Text(reply.to_string().into())).await.unwrap();
            }
            let request = peer.next().await.unwrap().unwrap().into_text().unwrap();
            assert_eq!(serde_json::from_str::<Value>(&request).unwrap(),
                json!({"id":3,"method":"agent_fork_start","params":{"workspace_id":source.workspace_id,
                    "pane_id":source.pane_id,"run_id":source.run_id,"preview_id":id(6)}}));
            peer.send(Message::Text(json!({"id":3,"result":{"status":"launched",
                "operation_id":id(7),"child":child}}).to_string().into())).await.unwrap();
        }).await;
        let mut socket = socket.unwrap();
        assert_eq!(start(&mut socket, source).await.unwrap(), (id(7), child));
        drop(socket);
        peer.await.unwrap();
    }

    #[tokio::test]
    async fn same_directory_start_uses_the_confirmed_preview_for_each_fork_engine() {
        let id = Uuid::from_u128;
        let source = Child::new(id(1), id(2), id(3)).unwrap();
        let child = Child::new(id(1), id(4), id(5)).unwrap();
        for engine in ["claude", "codex", "muse", "copilot"] {
            let (socket, peer) = pair(true, welcome(), async move |mut peer| {
                let request = peer.next().await.unwrap().unwrap().into_text().unwrap();
                assert_eq!(
                    serde_json::from_str::<Value>(&request).unwrap(),
                    json!({"id":1,"method":"agent_fork_preview","params":source})
                );
                peer.send(Message::Text(
                    json!({"id":1,"result":{"status":"available",
                    "engine":engine,"session_head":"aabbcc11","preview_id":id(6)}})
                    .to_string()
                    .into(),
                ))
                .await
                .unwrap();
                let request = peer.next().await.unwrap().unwrap().into_text().unwrap();
                assert_eq!(
                    serde_json::from_str::<Value>(&request).unwrap(),
                    json!({"id":2,"method":"agent_fork_start","params":{
                        "workspace_id":source.workspace_id,"pane_id":source.pane_id,
                        "run_id":source.run_id,"preview_id":id(6)}})
                );
                peer.send(Message::Text(
                    json!({"id":2,"result":{"status":"launched",
                    "operation_id":id(7),"child":child}})
                    .to_string()
                    .into(),
                ))
                .await
                .unwrap();
            })
            .await;
            let mut socket = socket.unwrap();
            assert_eq!(start(&mut socket, source).await.unwrap(), (id(7), child));
            drop(socket);
            peer.await.unwrap();
        }
    }

    #[tokio::test]
    async fn notice_wait_retries_rpc_capacity_but_preserves_terminal_results() {
        let id = Uuid::from_u128;
        let operation = id(1);
        let child = Child::new(id(2), id(3), id(4)).unwrap();
        for (status, reason, temporary_errors) in [
            ("skipped", Some("capacity"), &["busy", "capacity"][..]),
            ("partial", None, &[][..]),
            ("outcome_unknown", None, &[][..]),
        ] {
            let mut expected = json!({"status":status});
            if let Some(reason) = reason {
                expected["reason"] = json!(reason);
            }
            let (socket, peer) = pair(true, welcome(), async move |mut peer| {
                let mut replies = temporary_errors
                    .iter()
                    .map(|code| json!({"error":{"code":code}}))
                    .collect::<Vec<_>>();
                let mut notice = json!({"operation_id":operation,"child":child,"status":status});
                if let Some(reason) = reason {
                    notice["reason"] = json!(reason);
                }
                replies.push(json!({"result":notice}));
                for (index, mut reply) in replies.into_iter().enumerate() {
                    let request = peer.next().await.unwrap().unwrap().into_text().unwrap();
                    assert_eq!(
                        serde_json::from_str::<Value>(&request).unwrap(),
                        json!({
                            "id":index+1,"method":"agent_fork_notice_status","params":{
                                "operation_id":operation,"workspace_id":child.workspace_id,
                                "pane_id":child.pane_id,"run_id":child.run_id,
                            },
                        })
                    );
                    reply["id"] = json!(index + 1);
                    peer.send(Message::Text(reply.to_string().into()))
                        .await
                        .unwrap();
                }
                assert!(
                    peer.next()
                        .await
                        .is_none_or(|frame| !matches!(frame, Ok(Message::Text(_))))
                );
            })
            .await;
            let mut socket = socket.unwrap();
            let notice = wait_notice(
                &mut socket,
                operation,
                child,
                Instant::now() + Duration::from_secs(3),
            )
            .await;
            drop(socket);
            peer.await.unwrap();
            assert_eq!(serde_json::to_value(notice).unwrap(), expected);
        }
    }
}

fn wait_timeout(operation: Uuid, child: Child, last: Option<Stage>) -> Failure {
    let message = if last == Some(Stage::AwaitingInput) {
        "timed out while the child was waiting for terminal input"
    } else {
        "timed out waiting for the child to become ready"
    };
    at_child("ForkWaitTimeout", message, operation, Some(child))
}

fn unavailable(reason: Unavailable) -> &'static str {
    match reason {
        Unavailable::NoSessionId | Unavailable::BadSessionId => {
            "no valid current conversation was reported"
        }
        Unavailable::WrongEngine => "the selected agent does not support this fork",
        Unavailable::NoAgent => "the selected terminal has no current agent",
        Unavailable::ReportedAgentChanged => "the process that reported the conversation changed",
        Unavailable::UnsupportedShell => "the selected terminal uses an unsupported shell",
        Unavailable::WorkingDirectoryUnavailable => {
            "the selected agent's current directory is unavailable"
        }
        Unavailable::ExecutableUnavailable => {
            "the agent executable could not be opened for the child terminal"
        }
        Unavailable::NameUnavailable => "no fork agent name is available",
    }
}

fn start_error(error: CallError) -> Failure {
    match error {
        CallError::Unsent => not_sent(),
        CallError::Rejected(code) => match code.as_str() {
            "authentication_required" => client::unauthorized(),
            "agent_changed" | "agent_not_found" => {
                failure("ForkTargetChanged", "the selected terminal or run changed")
            }
            "capacity" => failure("ForkBusy", "the terminal or fork service is busy"),
            "agent_cancelled" => failure("ForkCancelled", "the fork stopped before launch"),
            "invalid_request" | "unsupported" => {
                failure("ForkRejected", "the server rejected the fork request")
            }
            _ => unknown(),
        },
        CallError::Transport | CallError::InvalidReply => unknown(),
    }
}

fn failure(name: &'static str, message: impl Into<String>) -> Failure {
    Failure {
        name,
        message: message.into(),
        code: 1,
    }
}

fn at_child(name: &'static str, message: &str, operation: Uuid, child: Option<Child>) -> Failure {
    let context = child.map_or_else(
        || format!("operation {operation}"),
        |child| {
            format!(
                "operation {operation}, workspace {}, pane {}, run {}",
                child.workspace_id, child.pane_id, child.run_id,
            )
        },
    );
    failure(name, format!("{message} ({context})"))
}

fn not_sent() -> Failure {
    failure("ForkNotSent", "the fork request was not sent")
}

fn unknown() -> Failure {
    failure(
        "ForkOutcomeUnknown",
        "the fork outcome could not be confirmed",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fork_cli_never_reports_an_unconfirmed_launch_as_success() {
        assert_eq!(start_error(CallError::Unsent).name, "ForkNotSent");
        for code in ["unavailable", "agent_cancelled"] {
            assert_eq!(
                preview_error(CallError::Rejected(code.into())).name,
                "ForkPreviewUnavailable"
            );
        }
        assert_eq!(
            preview_error(CallError::Rejected("capacity".into())).name,
            "ForkBusy"
        );
        for error in [CallError::Transport, CallError::InvalidReply] {
            assert_eq!(start_error(error).name, "ForkOutcomeUnknown");
        }
        assert_eq!(
            start_error(CallError::Rejected("agent_changed".into())).name,
            "ForkTargetChanged"
        );
        assert_eq!(
            start_error(CallError::Rejected("agent_cancelled".into())).name,
            "ForkCancelled"
        );
        let child = Child {
            workspace_id: Uuid::from_u128(1),
            pane_id: Uuid::from_u128(2),
            run_id: Uuid::from_u128(3),
        };
        let operation = Uuid::from_u128(4);
        let lost = interpret_start(Start::OutcomeUnknown {
            operation_id: operation,
            child: Some(child),
        })
        .unwrap_err();
        assert_eq!(lost.name, "ForkOutcomeUnknown");
        assert!(lost.message.contains(&child.pane_id.to_string()));
        let blocked = wait_timeout(operation, child, Some(Stage::AwaitingInput));
        assert_eq!(blocked.name, "ForkWaitTimeout");
        assert!(blocked.message.contains("waiting for terminal input"));
        assert!(blocked.message.contains(&child.run_id.to_string()));
    }
}
