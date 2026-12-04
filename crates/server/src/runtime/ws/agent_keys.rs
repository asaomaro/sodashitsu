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
    let is_start = matches!(request.method, super::Method::AgentStart);
    let is_name_set = matches!(request.method, super::Method::AgentNameSet);
    let is_name_resolve = matches!(request.method, super::Method::AgentNameResolve);
    let deadline = Instant::now() + SEND_TIME;
    let panes = shared.panes.clone();
    let gate = Arc::new(InputGate::default());
    let current = gate.clone();
    let completion: Completion = if is_name_set {
        let input = sodashitsu_protocol::agent_names::SetRequest::parse(params)
            .ok_or(Error::InvalidInput)?;
        Box::pin(async move {
            let value = tokio::time::timeout_at(
                deadline.into(),
                panes.agent_name_set(grant, caller, input),
            )
            .await
            .map_err(|_| Error::OutcomeUnknown)??;
            serde_json::to_value(value).map_err(|_| Error::Internal)
        })
    } else if is_name_resolve {
        let input = sodashitsu_protocol::agent_names::ResolveRequest::parse(params)
            .ok_or(Error::InvalidInput)?;
        Box::pin(async move {
            let value = tokio::time::timeout_at(
                deadline.into(),
                panes.agent_name_resolve(grant, caller, input),
            )
            .await
            .map_err(|_| Error::OutcomeUnknown)??;
            serde_json::to_value(value).map_err(|_| Error::Internal)
        })
    } else if is_start {
        let input =
            sodashitsu_protocol::agent_start::Request::parse(params).ok_or(Error::InvalidInput)?;
        let target = input.target;
        let engine = input.engine;
        let receipts = Arc::new(crate::runtime::panes::StartReceipts::default());
        let search = shared.operator_requests.launch_path();
        Box::pin(async move {
            let (interrupt, command) = finish_start(
                panes.agent_start(
                    grant,
                    caller,
                    input,
                    search,
                    current.clone(),
                    deadline,
                    receipts.clone(),
                ),
                current,
                receipts,
                deadline + RECEIPT_GRACE,
            )
            .await?;
            serde_json::to_value(sodashitsu_protocol::agent_start::Reply {
                target,
                engine: engine.as_str(),
                interrupt,
                command,
            })
            .map_err(|_| Error::OutcomeUnknown)
        })
    } else if is_prompt {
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

async fn finish_start(
    work: impl Future<Output = Result<(), Error>>,
    current: Arc<InputGate>,
    receipts: Arc<crate::runtime::panes::StartReceipts>,
    deadline: Instant,
) -> Result<
    (
        sodashitsu_protocol::agent_start::Stage,
        sodashitsu_protocol::agent_start::Stage,
    ),
    Error,
> {
    let result = tokio::time::timeout_at(deadline.into(), work).await;
    current.revoke();
    if let Ok(Err(error)) = result {
        return Err(error);
    }
    Ok(receipts.snapshot())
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

#[cfg(test)]
mod start_tests {
    use super::*;
    use sodashitsu_protocol::agent_keys::Outcome;
    #[tokio::test]
    async fn start_outer_timeout_preserves_confirmed_interrupt() {
        let gate = Arc::new(InputGate::default());
        let receipts = Arc::new(crate::runtime::panes::StartReceipts::default());
        let record = receipts.clone();
        let work = async move {
            record.possible(0, 1);
            record.finish(0, Outcome::Written { bytes: 1 });
            record.possible(1, 30);
            std::future::pending::<Result<(), Error>>().await
        };
        let (first, second) = finish_start(
            work,
            gate.clone(),
            receipts,
            Instant::now() + Duration::from_millis(10),
        )
        .await
        .unwrap();
        assert!(!gate.is_current());
        assert_eq!(first.write, Outcome::Written { bytes: 1 });
        assert_eq!(second.write, Outcome::Unknown);
    }
}
