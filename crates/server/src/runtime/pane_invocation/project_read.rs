use super::*;
use crate::runtime::machines::proxy::OperatorFailure;
use crate::runtime::operator_requests::project_read::{Access, FileRequest, wait_for_confirmation};
use sodashitsu_protocol::{
    pane_invocation::project_read as local, work_memory::Action as MemoryAction,
};
use sodashitsu_tasks::machine_operator::{
    self as wire, project_edit, project_list, project_memory, project_read, project_skill,
};
use sodashitsu_workspace_files::{
    pane_edit, pane_exec, pane_git_commit_diff, pane_git_history, pane_git_status,
    pane_git_worktree_diff, pane_listing, pane_search,
};
use std::io::ErrorKind;
use tokio::net::unix::{ReadHalf, WriteHalf};

const MUTATION_RELAY_MARGIN: Duration = Duration::from_millis(500);
const MUTATION_REPLY_MARGIN: Duration = Duration::from_millis(100);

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
        Operation::ProjectSkill => ProjectOperation::Skill,
        Operation::ProjectMemoryObserve => ProjectOperation::Memory(project_memory::Kind::Observe),
        Operation::ProjectMemoryWrite => ProjectOperation::Memory(project_memory::Kind::Write),
        Operation::ProjectGitHistory => ProjectOperation::GitHistory,
        Operation::ProjectGitStatus => ProjectOperation::GitStatus,
        Operation::ProjectGitCommitDiff => ProjectOperation::GitCommitDiff,
        Operation::ProjectGitWorktreeDiff => ProjectOperation::GitWorktreeDiff,
        Operation::ProjectEditRead => ProjectOperation::Edit(pane_edit::Kind::Read),
        Operation::ProjectEditSave => ProjectOperation::Edit(pane_edit::Kind::Save),
        Operation::ProjectEditStatus => ProjectOperation::Edit(pane_edit::Kind::Status),
        ref operation => match pane_exec::Kind::from_operation(operation) {
            Some(kind) => ProjectOperation::Exec(kind),
            None => return,
        },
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
        let skill = if matches!(operation, ProjectOperation::Skill) {
            Some(access.admit_skill().map_err(failure)?)
        } else {
            None
        };
        outbound
            .write_all(&Reply::Running(target).encode())
            .await
            .map_err(|_| Failure::Unavailable)?;
        drop(initial);
        Ok((access, skill))
    };
    let access = tokio::select! { biased;
        _ = shutdown.wait_for(|status| *status != Status::Running) => return,
        _ = reader.read_u8() => return,
        result = tokio::time::timeout_at(exchange_deadline, access) => result,
    };
    // Keep this permit through the last write so a refresh cannot overtake a read.
    let (access, _skill) = match access {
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
    let exec_request = match &incoming {
        Ok(ProjectQuery::Exec(request)) => Some(request.clone()),
        _ => None,
    };
    let revocation_reply = match &incoming {
        Ok(ProjectQuery::Edit(pane_edit::Request::Save { .. })) => Some(Failure::OutcomeUnknown),
        Ok(ProjectQuery::Memory(action))
            if project_memory::Kind::for_action(action) == project_memory::Kind::Write =>
        {
            Some(Failure::OutcomeUnknown)
        }
        Ok(ProjectQuery::Exec(_)) | Err(_) => None,
        Ok(_) => Some(Failure::StalePane),
    };
    let reply = match incoming {
        Err(reason) => Err(reason.into()),
        Ok(input) => {
            let mutates = input.changes_state();
            let (relay_deadline, observer_deadline) = if mutates {
                (
                    exchange_deadline - MUTATION_RELAY_MARGIN,
                    exchange_deadline - MUTATION_REPLY_MARGIN,
                )
            } else {
                (exchange_deadline, exchange_deadline)
            };
            let exchange = execute(&shared, &access, input, relay_deadline, mutates);
            tokio::select! { biased;
                _ = shutdown.wait_for(|status| *status != Status::Running) => return,
                // A mutating relay reports whether the physical write began.
                _ = access.ended(), if !mutates => Err(Failure::StalePane.into()),
                _ = reader.read_u8() => return,
                result = tokio::time::timeout_at(observer_deadline, exchange) => {
                    result.unwrap_or_else(|_| Err(unconfirmed(mutates, Failure::Unavailable).into()))
                },
            }
        }
    };
    let send = async {
        let bytes = match reply {
            Ok(bytes) => bytes,
            Err(ExchangeFailure::Other(reason)) if revocation_reply.is_some() => {
                rejection(None, reason)
            }
            // A locally proven unsent save cannot carry a B result.
            Err(ExchangeFailure::UnsentSave(reason) | ExchangeFailure::Other(reason)) => {
                let _ = outbound
                    .write_all(&rejection(exec_request.as_ref(), reason))
                    .await;
                return;
            }
        };
        let suppressed = exec_request
            .as_ref()
            .map(|_| Failure::OutcomeUnknown)
            .or(revocation_reply);
        let mut remaining = bytes.as_slice();
        tokio::select! { biased;
            _ = access.ended() => {}
            _ = reader.read_u8() => return,
            _ = send_body(
                &outbound, &access, &mut remaining, exchange_deadline, suppressed.is_some(),
                #[cfg(test)]
                &shared.operator_requests,
            ) => {}
        }
        if remaining.len() == bytes.len()
            && let Some(reason) = suppressed
            && (revocation_reply.is_none()
                || (access.authorize().is_err() && Instant::now() < exchange_deadline))
        {
            let _ = outbound
                .write_all(&rejection(exec_request.as_ref(), reason))
                .await;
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
    Skill,
    Memory(project_memory::Kind),
    GitHistory,
    GitStatus,
    GitCommitDiff,
    GitWorktreeDiff,
    Edit(pane_edit::Kind),
    Exec(pane_exec::Kind),
}

enum ProjectQuery {
    Observe(FileRequest),
    Skill(project_skill::Operation),
    Memory(Arc<MemoryAction>),
    GitHistory,
    GitStatus,
    GitCommitDiff(pane_git_commit_diff::Selection),
    GitWorktreeDiff(pane_git_worktree_diff::Selection),
    Edit(pane_edit::Request),
    Exec(pane_exec::Request),
}

impl ProjectQuery {
    fn changes_state(&self) -> bool {
        match self {
            Self::Edit(pane_edit::Request::Save { .. }) => true,
            Self::Memory(action) => {
                project_memory::Kind::for_action(action) == project_memory::Kind::Write
            }
            Self::Exec(request) => request.operation.kind().changes_state(),
            _ => false,
        }
    }
}

impl ProjectOperation {
    fn request_line_bytes(&self) -> usize {
        match self {
            Self::Edit(kind) => kind.request_line_bytes(),
            Self::Exec(kind) => kind.request_line_bytes(),
            Self::Skill => project_skill::pane::REQUEST_LINE_BYTES,
            Self::Memory(kind) => kind.request_line_bytes(),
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
            Self::Skill => {
                return project_skill::pane::parse_request(line)
                    .ok()
                    .map(ProjectQuery::Skill);
            }
            Self::Memory(kind) => {
                return project_memory::pane::parse_request(*kind, line)
                    .ok()
                    .map(|request| ProjectQuery::Memory(Arc::new(request)));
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
            Self::Exec(kind) => {
                return pane_exec::Request::parse(*kind, line).map(ProjectQuery::Exec);
            }
        };
        observing.map(ProjectQuery::Observe)
    }
}

enum ExchangeFailure {
    UnsentSave(Failure),
    Other(Failure),
}

impl From<Failure> for ExchangeFailure {
    fn from(reason: Failure) -> Self {
        Self::Other(reason)
    }
}

async fn execute(
    shared: &Shared,
    access: &Access,
    input: ProjectQuery,
    deadline: Instant,
    mutates: bool,
) -> std::result::Result<Vec<u8>, ExchangeFailure> {
    let broker = &shared.operator_requests;
    let outcome_sensitive = mutates || matches!(&input, ProjectQuery::Exec(_));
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
        ProjectQuery::Skill(operation) => {
            let reply = access
                .skill(broker, &operation, deadline)
                .await
                .map_err(|error| match error {
                    Error::NotFound => Failure::NotFound,
                    Error::Conflict => Failure::Conflict,
                    _ => failure(error),
                })?;
            project_skill::pane::encode_reply(&operation, &reply.inspection).ok()
        }
        ProjectQuery::Memory(action) => {
            let reply = access
                .memory(broker, action.clone(), deadline)
                .await
                .map_err(|error| match error {
                    OperatorFailure::Before(error) if mutates => {
                        ExchangeFailure::UnsentSave(failure(error))
                    }
                    OperatorFailure::Before(error) | OperatorFailure::Refused(error) => match error
                    {
                        Error::NotFound => Failure::NotFound,
                        Error::Conflict => Failure::Conflict,
                        _ => failure(error),
                    }
                    .into(),
                    OperatorFailure::Unconfirmed => {
                        unconfirmed(mutates, Failure::Unavailable).into()
                    }
                })?;
            project_memory::pane::encode_reply(&action, &reply).ok()
        }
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
                        OperatorFailure::Before(error) if mutates => {
                            ExchangeFailure::UnsentSave(failure(error))
                        }
                        OperatorFailure::Before(error) => failure(error).into(),
                        OperatorFailure::Refused(Error::NotFound) => Failure::NotFound.into(),
                        OperatorFailure::Refused(Error::Conflict) => Failure::Conflict.into(),
                        OperatorFailure::Refused(error) => failure(error).into(),
                        OperatorFailure::Unconfirmed => {
                            unconfirmed(mutates, Failure::Unavailable).into()
                        }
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
        ProjectQuery::Exec(request) => {
            let reply = match access.exec(broker, &request, deadline).await {
                Ok(reply) => pane_exec::Reply::State(reply.result),
                Err(OperatorFailure::Before(error)) => return Err(failure(error).into()),
                Err(OperatorFailure::Unconfirmed) => return Err(Failure::OutcomeUnknown.into()),
                Err(OperatorFailure::Refused(error)) => {
                    let reason = match error {
                        Error::NotFound => Failure::NotFound,
                        Error::Conflict => Failure::Conflict,
                        _ => failure(error),
                    };
                    pane_exec::Reply::Rejected(reason)
                }
            };
            request.encode_reply(&reply)
        }
    }
    .ok_or_else(|| unconfirmed(outcome_sensitive, Failure::Unavailable))?;
    access
        .validate(broker)
        .await
        .map_err(|error| unconfirmed(outcome_sensitive, failure(error)))?;
    Ok(bytes)
}

fn unconfirmed(mutates: bool, fallback: Failure) -> Failure {
    if mutates {
        Failure::OutcomeUnknown
    } else {
        fallback
    }
}

fn rejection(request: Option<&pane_exec::Request>, reason: Failure) -> Vec<u8> {
    request
        .and_then(|request| request.encode_reply(&pane_exec::Reply::Rejected(reason)))
        .unwrap_or_else(|| Reply::Rejected(reason).encode())
}

async fn send_body(
    outbound: &WriteHalf<'_>,
    access: &Access,
    bytes: &mut &[u8],
    deadline: Instant,
    guarded: bool,
    #[cfg(test)] broker: &crate::runtime::operator_requests::Broker,
) {
    while !bytes.is_empty() {
        if outbound.writable().await.is_err() || Instant::now() >= deadline {
            return;
        }
        #[cfg(test)]
        if guarded {
            // Pause after an ordinary check, before acquiring the actual guards.
            if access.authorize().is_err() {
                return;
            }
            broker.pause_project_pane_publication(false).await;
        }
        let write = || {
            if Instant::now() >= deadline {
                return Err(ErrorKind::TimedOut.into());
            }
            #[cfg(test)]
            if guarded && broker.project_pane_pauses_after_write() {
                return outbound.try_write(&bytes[..1]);
            }
            outbound.try_write(bytes)
        };
        let result = if guarded {
            access.publish_project(write)
        } else if access.authorize().is_ok() {
            access.while_run_open(write)
        } else {
            None
        };
        match result {
            Some(Ok(n)) if n > 0 => {
                *bytes = &bytes[n..];
                #[cfg(test)]
                if guarded {
                    broker.pause_project_pane_publication(true).await;
                }
            }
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
