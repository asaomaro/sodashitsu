//! Read-only self-pane session tools. Every emitted byte is guarded by the
//! capability-derived workspace, run and report proof captured by the Hub.
use super::*;
use sodashitsu_protocol::{
    json::{self as wire, Limits},
    session_tools as dto,
};
use tokio::net::unix::{ReadHalf, WriteHalf};

pub(super) async fn serve(
    shared: Arc<Shared>,
    mut reader: BufReader<ReadHalf<'_>>,
    outbound: WriteHalf<'_>,
    authenticated: Authenticated,
    _initial: OwnedSemaphorePermit,
) {
    let deadline = authenticated.deadline();
    let todos = matches!(
        authenticated.request().operation,
        Operation::AgentSessionTodos
    );
    let mut status = shared.clients.subscribe();
    let work = async {
        let proof = shared.panes.session_tools_proof(authenticated).await?;
        proof.publish(|| ()).ok_or(Failure::StalePane)?;
        let source = proof.report.clone();
        let value = if todos {
            let content = shared
                .agent_usage
                .todos_source(source.clone(), deadline.into_std())
                .await
                .map_err(agent_failure)?;
            serde_json::to_value(dto::Todos { source, content })
                .map_err(|_| Failure::Unavailable)?
        } else {
            let notes = shared
                .session_tools
                .read_source(source, deadline.into_std())
                .await
                .map_err(note_failure)?;
            serde_json::to_value(notes).map_err(|_| Failure::Unavailable)?
        };
        proof.publish(|| ()).ok_or(Failure::StalePane)?;
        let limit = if todos {
            dto::TODOS_REPLY_BYTES
        } else {
            dto::NOTES_REPLY_BYTES
        };
        let text = wire::encode(&serde_json::json!({"version":1,"result":{"pane_id":proof.target.pane_id,"run_id":proof.target.run_id,"data":value}}), Limits { output_bytes: limit - 1, max_depth: 12, max_nodes: 8192, ..Limits::default() }).map_err(|_| Failure::Unavailable)?;
        let mut bytes = text.into_bytes();
        bytes.push(b'\n');
        Ok::<_, Failure>((proof, bytes))
    };
    let prepared = tokio::select! { biased;
        _ = status.changed() => return,
        _ = reader.read_u8() => return,
        result = tokio::time::timeout_at(deadline, work) => result,
    };
    let (proof, bytes) = match prepared {
        Ok(Ok(prepared)) => prepared,
        Ok(Err(reason)) => {
            let mut outbound = outbound;
            let _ = tokio::time::timeout_at(
                deadline,
                outbound.write_all(&Reply::Rejected(reason).encode()),
            )
            .await;
            return;
        }
        Err(_) => return,
    };
    let mut rest = bytes.as_slice();
    while !rest.is_empty() {
        tokio::select! { biased;
            _ = status.changed() => return,
            _ = reader.read_u8() => return,
            result = tokio::time::timeout_at(deadline, outbound.writable()) => {
                if !matches!(result, Ok(Ok(()))) { return; }
            }
        }
        let wrote = proof.publish(|| {
            if Instant::now() >= deadline {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            outbound.try_write(rest)
        });
        match wrote {
            Some(Ok(n)) if n > 0 => rest = &rest[n..],
            Some(Err(e)) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
            _ => return,
        }
    }
}

fn agent_failure(error: crate::runtime::agents::Failure) -> Failure {
    use crate::runtime::agents::Failure as F;
    match error {
        F::Unauthorized => Failure::Unauthorized,
        F::Invalid => Failure::InvalidRequest,
        F::NotFound => Failure::NotFound,
        F::Changed => Failure::StalePane,
        F::Busy => Failure::Busy,
        _ => Failure::Unavailable,
    }
}
fn note_failure(error: crate::runtime::session_tools::Failure) -> Failure {
    match error {
        crate::runtime::session_tools::Failure::Agent(error) => agent_failure(error),
        _ => Failure::Unavailable,
    }
}
