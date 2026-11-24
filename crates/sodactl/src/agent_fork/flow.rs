use super::{
    Options,
    wire::{Child, Progress, Stage, Start, Unavailable},
};
use crate::{
    Failure, client, graph_reads,
    machines::Server,
    ws_client::{CallError, Method, Socket},
};
use serde::Serialize;
use serde_json::json;
use sodashitsu_agent_observation::Request;
use std::time::Duration;
use tokio::time::Instant;
use uuid::Uuid;

const READ_TIME: Duration = Duration::from_secs(10);
const SEND_TIME: Duration = Duration::from_secs(2);
const START_REPLY_TIME: Duration = Duration::from_secs(25);
const POLL_INTERVAL: Duration = Duration::from_millis(350);

#[derive(Serialize)]
pub(super) struct Confirmed {
    pub operation_id: Uuid,
    pub child: Child,
    pub status: &'static str,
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
        let (operation_id, child) = start(&mut socket, source).await?;
        let status = if let Some(wait) = self.wait {
            wait_ready(&mut socket, operation_id, child, wait).await?;
            "ready"
        } else {
            "launched"
        };
        Ok(Confirmed {
            operation_id,
            child,
            status,
        })
    }
}

async fn start(socket: &mut Socket, source: Request) -> Result<(Uuid, Child), Failure> {
    socket.check_before_send().map_err(start_error)?;
    let now = Instant::now();
    let value = socket
        .call_with_start(
            Method::AgentForkStart,
            json!(source),
            now + SEND_TIME,
            now + START_REPLY_TIME,
        )
        .await
        .map_err(start_error)?
        .ok_or_else(not_sent)?;
    let receipt = Start::decode(value, source).ok_or_else(unknown)?;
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
    wait: Duration,
) -> Result<(), Failure> {
    let deadline = Instant::now()
        .checked_add(wait)
        .ok_or_else(|| wait_timeout(operation_id, child, None))?;
    let params = json!({
        "operation_id":operation_id,
        "workspace_id":child.workspace_id,
        "pane_id":child.pane_id,
        "run_id":child.run_id,
    });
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
        let response = socket
            .call(
                Method::AgentForkStatus,
                params.clone(),
                deadline.min(now + READ_TIME),
            )
            .await;
        if Instant::now() >= deadline {
            return Err(wait_timeout(operation_id, child, last));
        }
        let progress = Progress::decode(response.map_err(|_| unreadable())?, operation_id, child)
            .ok_or_else(unreadable)?;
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
            "Claude Code could not be opened for the child terminal"
        }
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
