use super::*;
use crate::runtime::machines::proxy::OperatorFailure;
use crate::runtime::operator_requests::project_read::{Access, FileRequest, wait_for_confirmation};
use sodashitsu_protocol::pane_invocation::project_read as local;
use sodashitsu_tasks::machine_operator::{self as wire, project_edit, project_list, project_read};
use sodashitsu_workspace_files::{
    pane_edit, pane_git_commit_diff, pane_git_history, pane_git_status, pane_git_worktree_diff,
    pane_listing, pane_search,
};
use std::io::ErrorKind;
use tokio::net::unix::{ReadHalf, WriteHalf};

const SAVE_RELAY_MARGIN: Duration = Duration::from_millis(500);
const SAVE_REPLY_MARGIN: Duration = Duration::from_millis(100);

pub(super) async fn serve(
    shared: Arc<Shared>,
    mut reader: BufReader<ReadHalf<'_>>,
    mut outbound: WriteHalf<'_>,
    authenticated: Authenticated,
    initial: OwnedSemaphorePermit,
) {
    let operation = match authenticated.request.operation {
        Operation::ProjectRead => ProjectOperation::Read,
        Operation::ProjectList => ProjectOperation::List,
        Operation::ProjectSearch => ProjectOperation::Search,
        Operation::ProjectGitHistory => ProjectOperation::GitHistory,
        Operation::ProjectGitStatus => ProjectOperation::GitStatus,
        Operation::ProjectGitCommitDiff => ProjectOperation::GitCommitDiff,
        Operation::ProjectGitWorktreeDiff => ProjectOperation::GitWorktreeDiff,
        Operation::ProjectEditRead => ProjectOperation::Edit(pane_edit::Kind::Read),
        Operation::ProjectEditSave => ProjectOperation::Edit(pane_edit::Kind::Save),
        Operation::ProjectEditStatus => ProjectOperation::Edit(pane_edit::Kind::Status),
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
    let receive = async {
        let line = tokio::time::timeout_at(
            payload_deadline,
            read_line(&mut reader, operation.request_line_bytes()),
        )
        .await
        .map_err(|_| Failure::InvalidRequest)?
        .map_err(|_| Failure::InvalidRequest)?;
        operation
            .parse_request(&line)
            .ok_or(Failure::InvalidRequest)
    };
    let incoming = tokio::select! { biased;
        _ = shutdown.wait_for(|status| *status != Status::Running) => return,
        _ = access.ended() => Err(Failure::StalePane),
        request = receive => request,
    };
    let reply = match incoming {
        Err(reason) => Err(reason),
        Ok(input) => {
            let saving = matches!(&input, ProjectQuery::Edit(pane_edit::Request::Save { .. }));
            let (relay_deadline, observer_deadline) = if saving {
                (
                    exchange_deadline - SAVE_RELAY_MARGIN,
                    exchange_deadline - SAVE_REPLY_MARGIN,
                )
            } else {
                (exchange_deadline, exchange_deadline)
            };
            let exchange = execute(&shared, &access, input, relay_deadline, saving);
            tokio::select! { biased;
                _ = shutdown.wait_for(|status| *status != Status::Running) => return,
                // The save relay observes whether DATA started when the run ends.
                _ = access.ended(), if !saving => Err(Failure::StalePane),
                _ = reader.read_u8() => return,
                result = tokio::time::timeout_at(observer_deadline, exchange) => {
                    result.unwrap_or_else(|_| Err(unconfirmed(saving, Failure::Unavailable)))
                },
            }
        }
    };
    let send = async {
        match reply {
            Ok(bytes) => {
                tokio::select! { biased;
                    _ = access.ended() => {}
                    _ = reader.read_u8() => {}
                    _ = send_body(&outbound, &access, &bytes, exchange_deadline) => {}
                }
            }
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

enum ProjectOperation {
    Read,
    List,
    Search,
    GitHistory,
    GitStatus,
    GitCommitDiff,
    GitWorktreeDiff,
    Edit(pane_edit::Kind),
}

enum ProjectQuery {
    Observe(FileRequest),
    GitHistory,
    GitStatus,
    GitCommitDiff(pane_git_commit_diff::Selection),
    GitWorktreeDiff(pane_git_worktree_diff::Selection),
    Edit(pane_edit::Request),
}

impl ProjectOperation {
    fn request_line_bytes(&self) -> usize {
        match self {
            Self::Edit(kind) => kind.request_line_bytes(),
            Self::GitCommitDiff => pane_git_commit_diff::REQUEST_LINE_BYTES,
            Self::GitWorktreeDiff => pane_git_worktree_diff::REQUEST_LINE_BYTES,
            _ => local::REQUEST_LINE_BYTES,
        }
    }

    fn parse_request(&self, line: &[u8]) -> Option<ProjectQuery> {
        let observing = match self {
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
            Self::GitHistory => {
                return pane_git_history::valid_request(line).then_some(ProjectQuery::GitHistory);
            }
            Self::GitStatus => {
                return pane_git_status::valid_request(line).then_some(ProjectQuery::GitStatus);
            }
            Self::GitCommitDiff => {
                return pane_git_commit_diff::parse_request(line).map(ProjectQuery::GitCommitDiff);
            }
            Self::GitWorktreeDiff => {
                return pane_git_worktree_diff::parse_request(line)
                    .map(ProjectQuery::GitWorktreeDiff);
            }
            Self::Edit(kind) => {
                return pane_edit::Request::parse(*kind, line).map(ProjectQuery::Edit);
            }
        };
        observing.map(ProjectQuery::Observe)
    }
}

async fn execute(
    shared: &Shared,
    access: &Access,
    input: ProjectQuery,
    deadline: Instant,
    saving: bool,
) -> std::result::Result<Vec<u8>, Failure> {
    let broker = &shared.operator_requests;
    let bytes = match input {
        ProjectQuery::Observe(input) => match access
            .read(broker, input, deadline)
            .await
            .map_err(failure)?
        {
            wire::Reply::ProjectRead(reply) => {
                local::encode_reply(reply.query().path.as_str(), reply.text())
            }
            wire::Reply::ProjectList(reply) => pane_listing::encode_reply(reply.listing()),
            wire::Reply::ProjectSearch(reply) => {
                pane_search::encode_reply(&reply.query().filter, reply.results())
            }
            _ => None,
        },
        ProjectQuery::GitHistory => {
            let reply =
                access
                    .git_history(broker, deadline)
                    .await
                    .map_err(|error| match error {
                        Error::Conflict => Failure::Conflict,
                        _ => failure(error),
                    })?;
            pane_git_history::encode_reply(reply.history())
        }
        ProjectQuery::GitStatus => {
            let reply = access
                .git_status(broker, deadline)
                .await
                .map_err(|error| match error {
                    Error::Conflict => Failure::Conflict,
                    _ => failure(error),
                })?;
            pane_git_status::encode_reply(reply.changes())
        }
        ProjectQuery::GitCommitDiff(selection) => {
            let reply = access
                .git_commit_diff(broker, &selection, deadline)
                .await
                .map_err(|error| match error {
                    Error::Conflict => Failure::Conflict,
                    _ => failure(error),
                })?;
            selection.encode_reply(reply.diff())
        }
        ProjectQuery::GitWorktreeDiff(selection) => {
            let reply = access
                .git_worktree_diff(broker, &selection, deadline)
                .await
                .map_err(|error| match error {
                    Error::Conflict => Failure::Conflict,
                    _ => failure(error),
                })?;
            selection.encode_reply(reply.diff())
        }
        ProjectQuery::Edit(request) => {
            let reply =
                access
                    .edit(broker, &request, deadline)
                    .await
                    .map_err(|error| match error {
                        OperatorFailure::Before(error) => failure(error),
                        OperatorFailure::Refused(Error::NotFound) => Failure::NotFound,
                        OperatorFailure::Refused(Error::Conflict) => Failure::Conflict,
                        OperatorFailure::Refused(error) => failure(error),
                        OperatorFailure::Unconfirmed => unconfirmed(saving, Failure::Unavailable),
                    })?;
            let reply = match reply {
                project_edit::Reply::Read {
                    path,
                    document_id,
                    version,
                    text,
                    ..
                } => pane_edit::Reply::Read {
                    path,
                    document_id,
                    version,
                    text,
                },
                project_edit::Reply::Status { status, .. } => pane_edit::Reply::Status(status),
            };
            reply.encode_for(&request)
        }
    }
    .ok_or_else(|| unconfirmed(saving, Failure::Unavailable))?;
    access
        .validate(broker)
        .await
        .map_err(|error| unconfirmed(saving, failure(error)))?;
    Ok(bytes)
}

fn unconfirmed(saving: bool, fallback: Failure) -> Failure {
    if saving {
        Failure::OutcomeUnknown
    } else {
        fallback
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
