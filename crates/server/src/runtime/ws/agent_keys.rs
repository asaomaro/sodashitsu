//! A single bounded named-key operation on the ordinary management socket.
use super::{ClientLease, Error, Request, Shared, WebSocket, category, json_send};
use serde_json::{Value, json};
use sodashitsu_protocol::agent_keys::{self, Reply as Receipt};
use sodashitsu_pty::InputGate;
use std::{
    future::{Future, pending},
    pin::Pin,
    sync::Arc,
    time::{Duration, Instant},
};

const SEND_TIME: Duration = Duration::from_secs(4);
// The PTY stops at SEND_TIME. Give its tracked write time to return the exact prefix.
const RECEIPT_GRACE: Duration = Duration::from_millis(250);
type Completion = Pin<Box<dyn Future<Output = Result<Value, Error>> + Send>>;

pub(super) struct Pending {
    id: u32,
    input: Arc<InputGate>,
    completion: Completion,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.input.revoke();
    }
}

pub(super) struct Reply {
    id: u32,
    result: Result<Value, Error>,
}

pub(super) fn start(
    request: Request,
    shared: &Shared,
    lease: &ClientLease,
) -> Result<Pending, Error> {
    if shared.actor.is_some() {
        return Err(Error::Unauthorized);
    }
    let grant = lease.grant(&shared.auth)?;
    let caller = shared
        .agents
        .caller(lease.secret())
        .map_err(|_| Error::Unauthorized)?;
    let params = request.params.as_ref().ok_or(Error::InvalidInput)?;
    let is_prompt = matches!(request.method, super::Method::AgentPrompt);
    let deadline = Instant::now() + SEND_TIME;
    let panes = shared.panes.clone();
    let gate = Arc::new(InputGate::default());
    let current = gate.clone();
    let completion: Completion = if is_prompt {
        let input =
            sodashitsu_protocol::agent_prompt::Request::parse(params).ok_or(Error::InvalidInput)?;
        let target = input.target;
        Box::pin(async move {
            let (expected_bytes, write) = tokio::time::timeout_at(
                (deadline + RECEIPT_GRACE).into(),
                panes.agent_prompt(grant, caller, input, current, deadline),
            )
            .await
            .map_err(|_| Error::OutcomeUnknown)??;
            serde_json::to_value(sodashitsu_protocol::agent_prompt::Reply {
                target,
                expected_bytes,
                write,
            })
            .map_err(|_| Error::OutcomeUnknown)
        })
    } else {
        let input = agent_keys::Request::parse(params).map_err(|_| Error::InvalidInput)?;
        let target = input.target;
        Box::pin(async move {
            let write = tokio::time::timeout_at(
                (deadline + RECEIPT_GRACE).into(),
                panes.agent_send_keys(grant, caller, input, current, deadline),
            )
            .await
            .map_err(|_| Error::OutcomeUnknown)??;
            serde_json::to_value(Receipt { target, write }).map_err(|_| Error::OutcomeUnknown)
        })
    };
    Ok(Pending {
        id: request.id,
        input: gate,
        completion,
    })
}

pub(super) async fn next(slot: &mut Option<Pending>) -> Reply {
    let Some(job) = slot.as_mut() else {
        return pending().await;
    };
    let result = job.completion.as_mut().await;
    let id = job.id;
    *slot = None;
    Reply { id, result }
}

pub(super) async fn deliver(
    reply: Reply,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let Reply { id, result } = reply;
    let response = match result {
        Ok(result) => json!({"id":id,"result":result}),
        Err(error) => json!({"id":id,"error":{"code":category(error)}}),
    };
    json_send(socket, shared, lease, &response, agent_keys::REPLY_BYTES).await
}

pub(super) async fn reject(
    id: u32,
    error: Error,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    deliver(
        Reply {
            id,
            result: Err(error),
        },
        socket,
        shared,
        lease,
    )
    .await
}
