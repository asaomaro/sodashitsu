use super::*;
use crate::runtime::operator_requests::project_read::Access;
use sodashitsu_protocol::pane_invocation::project_read as local;
use sodashitsu_tasks::machine_operator::project_read::Path;
use std::io::ErrorKind;
use tokio::net::unix::{ReadHalf, WriteHalf};

pub(super) async fn serve(
    shared: Arc<Shared>,
    mut reader: BufReader<ReadHalf<'_>>,
    mut outbound: WriteHalf<'_>,
    authenticated: Authenticated,
    initial: OwnedSemaphorePermit,
) {
    let deadline = authenticated.deadline;
    let exchange_deadline = deadline - DEADLINE + local::EXCHANGE_TIMEOUT;
    let mut shutdown = shared.clients.subscribe();
    let access = async {
        let reply =
            tokio::time::timeout_at(deadline, shared.panes.current_invocation(authenticated))
                .await
                .map_err(|_| Failure::Unavailable)?;
        let target = match reply {
            Reply::Running(target) => target,
            Reply::Rejected(reason) => return Err(reason),
            _ => return Err(Failure::Unavailable),
        };
        let access = shared
            .operator_requests
            .wait_for_project_access(target)
            .await
            .map_err(failure)?;
        access
            .validate(&shared.operator_requests)
            .await
            .map_err(failure)?;
        outbound
            .write_all(&reply.encode())
            .await
            .map_err(|_| Failure::Unavailable)?;
        drop(initial);
        Ok(access)
    };
    let access = tokio::select! { biased;
        _ = shutdown.wait_for(|status| *status != Status::Running) => return,
        _ = reader.read_u8() => return,
        result = tokio::time::timeout_at(exchange_deadline, access) => result,
    };
    let access = match access {
        Ok(Ok(access)) => access,
        Ok(Err(reason)) => {
            let _ = tokio::time::timeout_at(
                exchange_deadline,
                outbound.write_all(&Reply::Rejected(reason).encode()),
            )
            .await;
            return;
        }
        Err(_) => return,
    };
    let payload_deadline = (Instant::now() + DEADLINE).min(exchange_deadline);
    let result = async {
        let line = tokio::time::timeout_at(
            payload_deadline,
            read_line(&mut reader, local::REQUEST_LINE_BYTES),
        )
        .await
        .map_err(|_| Failure::InvalidRequest)?
        .map_err(|_| Failure::InvalidRequest)?;
        let path = local::parse_request(&line).ok_or(Failure::InvalidRequest)?;
        let selected = Path::parse(&path).map_err(|_| Failure::InvalidRequest)?;
        tokio::select! { biased;
            // A vanishing peer or any additional request cancels the read.
            _ = reader.read_u8() => return Ok(None),
            reply = access.read(&shared.operator_requests, selected, exchange_deadline) => {
                let reply = reply.map_err(failure)?;
                let bytes = local::encode_reply(&path, reply.text()).ok_or(Failure::Unavailable)?;
                access.validate(&shared.operator_requests).await.map_err(failure)?;
                Ok(Some(bytes))
            }
        }
    };
    let reply = tokio::select! { biased;
        _ = shutdown.wait_for(|status| *status != Status::Running) => return,
        _ = access.ended() => Err(Failure::StalePane),
        result = tokio::time::timeout_at(exchange_deadline, result) => {
            result.unwrap_or(Err(Failure::Unavailable))
        },
    };
    let send = async {
        match reply {
            Ok(Some(bytes)) => {
                tokio::select! { biased;
                    _ = access.ended() => {}
                    _ = reader.read_u8() => {}
                    _ = send_body(&outbound, &access, &bytes, exchange_deadline) => {}
                }
            }
            Ok(None) => {}
            Err(reason) => {
                let _ = outbound.write_all(&Reply::Rejected(reason).encode()).await;
            }
        }
    };
    tokio::select! { biased;
        _ = shutdown.wait_for(|status| *status != Status::Running) => {}
        _ = tokio::time::timeout_at(exchange_deadline, send) => {}
    }
}

async fn send_body(outbound: &WriteHalf<'_>, access: &Access, mut bytes: &[u8], deadline: Instant) {
    while !bytes.is_empty() {
        if outbound.writable().await.is_err()
            || Instant::now() >= deadline
            || access.authorize().is_err()
        {
            return;
        }
        match outbound.try_write(bytes) {
            Ok(n) if n > 0 => bytes = &bytes[n..],
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            _ => return,
        }
    }
}

fn failure(error: Error) -> Failure {
    match error {
        Error::InvalidInput | Error::ResourceLimit => Failure::InvalidRequest,
        Error::Unauthorized => Failure::Unauthorized,
        Error::Busy => Failure::Busy,
        Error::Closed | Error::NotFound => Failure::StalePane,
        _ => Failure::Unavailable,
    }
}
