use super::*;
use crate::runtime::operator_requests::project_read::{Access, FileRequest, wait_for_confirmation};
use sodashitsu_protocol::pane_invocation::project_read as local;
use sodashitsu_tasks::machine_operator::{self as wire, project_list, project_read};
use sodashitsu_workspace_files::{pane_listing, pane_search};
use std::io::ErrorKind;
use tokio::net::unix::{ReadHalf, WriteHalf};

pub(super) async fn serve(
    shared: Arc<Shared>,
    mut reader: BufReader<ReadHalf<'_>>,
    mut outbound: WriteHalf<'_>,
    authenticated: Authenticated,
    initial: OwnedSemaphorePermit,
) {
    let operation = match authenticated.request.operation {
        Operation::ProjectRead => FileOperation::Read,
        Operation::ProjectList => FileOperation::List,
        Operation::ProjectSearch => FileOperation::Search,
        _ => return,
    };
    let deadline = authenticated.deadline;
    let exchange_deadline = deadline - DEADLINE + local::EXCHANGE_TIMEOUT;
    let mut shutdown = shared.clients.subscribe();
    let access = async {
        let (target, ready) =
            tokio::time::timeout_at(deadline, shared.panes.project_invocation(authenticated))
                .await
                .map_err(|_| Failure::Unavailable)??;
        wait_for_confirmation(ready).await.map_err(failure)?;
        let access = shared
            .operator_requests
            .project_access(target)
            .map_err(failure)?;
        access
            .validate(&shared.operator_requests)
            .await
            .map_err(failure)?;
        outbound
            .write_all(&Reply::Running(target).encode())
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
        let selected = operation
            .parse_request(&line)
            .ok_or(Failure::InvalidRequest)?;
        tokio::select! { biased;
            // A vanishing peer or any additional request cancels the read.
            _ = reader.read_u8() => return Ok(None),
            reply = access.read(&shared.operator_requests, selected, exchange_deadline) => {
                let bytes = match reply.map_err(failure)? {
                    wire::Reply::ProjectRead(reply) => local::encode_reply(reply.query().path.as_str(), reply.text()),
                    wire::Reply::ProjectList(reply) => pane_listing::encode_reply(reply.listing()),
                    wire::Reply::ProjectSearch(reply) => pane_search::encode_reply(&reply.query().filter, reply.results()),
                    _ => None,
                }.ok_or(Failure::Unavailable)?;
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

enum FileOperation {
    Read,
    List,
    Search,
}

impl FileOperation {
    fn parse_request(&self, line: &[u8]) -> Option<FileRequest> {
        match self {
            Self::Read => {
                let path = local::parse_request(line)?;
                project_read::Path::parse(&path).ok().map(FileRequest::Read)
            }
            Self::Search => pane_search::parse_request(line).map(FileRequest::Search),
            Self::List => {
                let path = pane_listing::parse_request(line)?;
                project_list::Path::parse(path.as_str())
                    .ok()
                    .map(FileRequest::List)
            }
        }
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
        match access.while_run_open(|| outbound.try_write(bytes)) {
            Some(Ok(n)) if n > 0 => bytes = &bytes[n..],
            Some(Err(error)) if error.kind() == ErrorKind::WouldBlock => {}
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
