use super::{
    BindingRun, Body, Bytes, CallerGrant, ConnectionGrant, Error, Exchange, Failure, Instant,
    OwnedSemaphorePermit, ProjectReadLease, Relay, Request, Scope, StatusCode, header,
};
use sodashitsu_machines::control::OPERATOR_REQUESTS_CAPABILITY;
use sodashitsu_protocol::git_history::REPLY_BYTES;
use sodashitsu_tasks::machine_operator::{
    self as wire, Reply, project_edit, project_exec, project_git_commit_diff, project_git_history,
    project_git_status, project_git_worktree_diff, project_memory, project_skill,
};
use std::sync::Arc;

#[derive(Debug, PartialEq, Eq)]
pub(in crate::runtime) enum OperatorFailure {
    Before(Error),
    Refused(Error),
    Unconfirmed,
}

impl Relay {
    pub(in crate::runtime) async fn operator_project_exec(
        self: &Arc<Self>,
        scope: &Scope,
        caller: &CallerGrant,
        request: project_exec::Request,
        slot: Arc<OwnedSemaphorePermit>,
        deadline: Instant,
        run: Arc<BindingRun>,
    ) -> std::result::Result<project_exec::Reply, OperatorFailure> {
        use OperatorFailure::{Before, Unconfirmed};

        let kind = request.operation.kind();
        let mutates = kind != project_exec::Kind::Status;
        let exchange = Exchange::Operator {
            fence_physical_write: true,
            limit: project_exec::REPLY_BYTES,
            mutates,
            connection: None,
            run: Some(run.clone()),
            use_held_login: true,
        };
        self.check_operator_exchange(scope, caller, &exchange)?;
        let body = request.encode().map_err(|_| Before(Error::InvalidInput))?;
        let http = operator_http(kind.path(), body)?;
        let reply = self
            .send_operator(
                scope,
                caller,
                http,
                &exchange,
                Some(ProjectReadLease {
                    _slot: slot,
                    deadline,
                    run,
                }),
            )
            .await?;
        // B can deny publication after admitting a mutation. An HTTP error
        // alone does not prove zero writes or a rejected start/cancellation.
        if mutates && reply.status != StatusCode::OK {
            return Err(Unconfirmed);
        }
        exchange
            .authorize(self, scope, caller)
            .map_err(|_| Unconfirmed)?;
        project_exec::Reply::parse_for(&request, &operator_body(reply, mutates, true)?)
            .map_err(|_| Unconfirmed)
    }

    pub(in crate::runtime) async fn operator_project_memory(
        self: &Arc<Self>,
        scope: &Scope,
        caller: &CallerGrant,
        request: project_memory::Request,
        slot: Arc<OwnedSemaphorePermit>,
        deadline: Instant,
        run: Arc<BindingRun>,
    ) -> std::result::Result<project_memory::ResultBody, OperatorFailure> {
        use OperatorFailure::{Before, Unconfirmed};

        let kind = project_memory::Kind::for_action(&request.action);
        let mutates = kind == project_memory::Kind::Write;
        let exchange = Exchange::Operator {
            fence_physical_write: mutates,
            limit: project_memory::LARGE_BYTES,
            mutates,
            connection: None,
            run: Some(run.clone()),
            use_held_login: true,
        };
        self.check_operator_exchange(scope, caller, &exchange)?;
        let payload = request.encode().map_err(|_| Before(Error::InvalidInput))?;
        let http = operator_http(kind.path(), payload)?;
        let reply = self
            .send_operator(
                scope,
                caller,
                http,
                &exchange,
                Some(ProjectReadLease {
                    _slot: slot,
                    deadline,
                    run,
                }),
            )
            .await?;
        if mutates && reply.status != StatusCode::OK {
            return Err(Unconfirmed);
        }
        let body = operator_body(reply, mutates, true)?;
        let result = project_memory::parse_reply(&request, &body).map_err(|_| Unconfirmed)?;
        exchange
            .authorize(self, scope, caller)
            .map_err(|_| Unconfirmed)?;
        Ok(result)
    }

    pub(in crate::runtime) async fn operator_project_edit(
        self: &Arc<Self>,
        scope: &Scope,
        caller: &CallerGrant,
        request: project_edit::Request,
        slot: Arc<OwnedSemaphorePermit>,
        deadline: Instant,
        run: Arc<BindingRun>,
    ) -> std::result::Result<project_edit::Reply, OperatorFailure> {
        use OperatorFailure::{Before, Refused, Unconfirmed};

        let kind = request.operation.kind();
        let mutates = kind == project_edit::Kind::Save;
        let exchange = Exchange::Operator {
            fence_physical_write: false,
            limit: kind.reply_bytes(),
            mutates,
            connection: None,
            run: Some(run.clone()),
            use_held_login: true,
        };
        self.check_operator_exchange(scope, caller, &exchange)?;
        let body = request.encode().map_err(|_| Before(Error::InvalidInput))?;
        let http = operator_http(kind.path(), body)?;
        let reply = self
            .send_operator(
                scope,
                caller,
                http,
                &exchange,
                Some(ProjectReadLease {
                    _slot: slot,
                    deadline,
                    run,
                }),
            )
            .await?;
        if reply.status == StatusCode::REQUEST_TIMEOUT {
            return Err(Refused(Error::InvalidInput));
        }
        let data = project_edit::Reply::parse_for(&request, &operator_body(reply, mutates, true)?)
            .map_err(|_| Unconfirmed)?;
        exchange
            .authorize(self, scope, caller)
            .map_err(|_| Unconfirmed)?;
        Ok(data)
    }

    pub(in crate::runtime) async fn operator_project_git_history(
        self: &Arc<Self>,
        scope: &Scope,
        caller: &CallerGrant,
        request: project_git_history::Request,
        slot: Arc<OwnedSemaphorePermit>,
        deadline: Instant,
        run: Arc<BindingRun>,
    ) -> std::result::Result<project_git_history::Reply, OperatorFailure> {
        self.exchange_project_observation(
            scope,
            caller,
            project_git_history::PATH,
            REPLY_BYTES,
            ProjectReadLease {
                _slot: slot,
                deadline,
                run,
            },
            || request.encode(),
            |body| project_git_history::Reply::parse_for(&request, body),
        )
        .await
    }

    pub(in crate::runtime) async fn operator_project_git_status(
        self: &Arc<Self>,
        scope: &Scope,
        caller: &CallerGrant,
        request: project_git_status::Request,
        slot: Arc<OwnedSemaphorePermit>,
        deadline: Instant,
        run: Arc<BindingRun>,
    ) -> std::result::Result<project_git_status::Reply, OperatorFailure> {
        self.exchange_project_observation(
            scope,
            caller,
            project_git_status::PATH,
            REPLY_BYTES,
            ProjectReadLease {
                _slot: slot,
                deadline,
                run,
            },
            || request.encode(),
            |body| project_git_status::Reply::parse_for(&request, body),
        )
        .await
    }

    pub(in crate::runtime) async fn operator_project_git_commit_diff(
        self: &Arc<Self>,
        scope: &Scope,
        caller: &CallerGrant,
        request: project_git_commit_diff::Request,
        slot: Arc<OwnedSemaphorePermit>,
        deadline: Instant,
        run: Arc<BindingRun>,
    ) -> std::result::Result<project_git_commit_diff::Reply, OperatorFailure> {
        self.exchange_project_observation(
            scope,
            caller,
            project_git_commit_diff::PATH,
            REPLY_BYTES,
            ProjectReadLease {
                _slot: slot,
                deadline,
                run,
            },
            || request.encode(),
            |body| project_git_commit_diff::Reply::parse_for(&request, body),
        )
        .await
    }

    pub(in crate::runtime) async fn operator_project_git_worktree_diff(
        self: &Arc<Self>,
        scope: &Scope,
        caller: &CallerGrant,
        request: project_git_worktree_diff::Request,
        slot: Arc<OwnedSemaphorePermit>,
        deadline: Instant,
        run: Arc<BindingRun>,
    ) -> std::result::Result<project_git_worktree_diff::Reply, OperatorFailure> {
        self.exchange_project_observation(
            scope,
            caller,
            project_git_worktree_diff::PATH,
            REPLY_BYTES,
            ProjectReadLease {
                _slot: slot,
                deadline,
                run,
            },
            || request.encode(),
            |body| project_git_worktree_diff::Reply::parse_for(&request, body),
        )
        .await
    }

    pub(in crate::runtime) async fn operator_project_skill(
        self: &Arc<Self>,
        scope: &Scope,
        caller: &CallerGrant,
        request: project_skill::Request,
        slot: Arc<OwnedSemaphorePermit>,
        deadline: Instant,
        run: Arc<BindingRun>,
    ) -> std::result::Result<project_skill::Reply, OperatorFailure> {
        self.exchange_project_observation(
            scope,
            caller,
            project_skill::PATH,
            project_skill::REPLY_BYTES,
            ProjectReadLease {
                _slot: slot,
                deadline,
                run,
            },
            || request.encode(),
            |body| project_skill::Reply::parse_for(&request, body),
        )
        .await
    }

    async fn exchange_project_observation<T>(
        self: &Arc<Self>,
        scope: &Scope,
        caller: &CallerGrant,
        path: &'static str,
        reply_limit: usize,
        lease: ProjectReadLease,
        encode: impl FnOnce() -> sodashitsu_tasks::Result<String>,
        decode: impl FnOnce(&[u8]) -> sodashitsu_tasks::Result<T>,
    ) -> std::result::Result<T, OperatorFailure> {
        use OperatorFailure::{Before, Unconfirmed};

        let exchange = Exchange::Operator {
            fence_physical_write: false,
            limit: reply_limit,
            mutates: false,
            connection: None,
            run: Some(Arc::clone(&lease.run)),
            use_held_login: true,
        };
        self.check_operator_exchange(scope, caller, &exchange)?;
        let body = encode().map_err(|_| Before(Error::InvalidInput))?;
        let http = operator_http(path, body)?;
        let reply = self
            .send_operator(scope, caller, http, &exchange, Some(lease))
            .await?;
        let data = decode(&operator_body(reply, false, true)?).map_err(|_| Unconfirmed)?;
        exchange
            .authorize(self, scope, caller)
            .map_err(|_| Unconfirmed)?;
        Ok(data)
    }

    pub(in crate::runtime) async fn operator(
        self: &Arc<Self>,
        scope: &Scope,
        caller: &CallerGrant,
        request: &wire::Request,
        connection: Option<&ConnectionGrant>,
    ) -> std::result::Result<Reply, OperatorFailure> {
        self.exchange_operator(scope, caller, request, connection, None)
            .await
    }

    pub(in crate::runtime) async fn operator_project_files(
        self: &Arc<Self>,
        scope: &Scope,
        caller: &CallerGrant,
        request: wire::Request,
        slot: Arc<OwnedSemaphorePermit>,
        deadline: Instant,
        run: Arc<BindingRun>,
    ) -> std::result::Result<Reply, OperatorFailure> {
        if !matches!(
            request,
            wire::Request::ProjectRead(_)
                | wire::Request::ProjectList(_)
                | wire::Request::ProjectSearch(_)
        ) {
            return Err(OperatorFailure::Before(Error::Unauthorized));
        }
        self.exchange_operator(
            scope,
            caller,
            &request,
            None,
            Some(ProjectReadLease {
                _slot: slot,
                deadline,
                run,
            }),
        )
        .await
    }

    async fn exchange_operator(
        self: &Arc<Self>,
        scope: &Scope,
        caller: &CallerGrant,
        request: &wire::Request,
        connection: Option<&ConnectionGrant>,
        project_read_lease: Option<ProjectReadLease>,
    ) -> std::result::Result<Reply, OperatorFailure> {
        use OperatorFailure::{Before, Unconfirmed};

        if caller.session().is_bridge() {
            return Err(Before(Error::Unauthorized));
        }
        match (request, connection) {
            (
                wire::Request::List { .. }
                | wire::Request::Finish { .. }
                | wire::Request::TakePrompt { .. }
                | wire::Request::CheckPrompt { .. }
                | wire::Request::FinishPrompt { .. },
                None,
            ) => {}
            (
                wire::Request::ProjectRead(_)
                | wire::Request::ProjectList(_)
                | wire::Request::ProjectSearch(_),
                None,
            ) if project_read_lease.is_some() => {}
            (wire::Request::Claim { .. } | wire::Request::Check { .. }, Some(grant))
                if grant.is_normal_for(&self.clients) =>
            {
                caller.check_connection(grant).map_err(Before)?;
            }
            _ => return Err(Before(Error::Unauthorized)),
        }
        let mutates = matches!(
            request,
            wire::Request::Claim { .. }
                | wire::Request::Finish { .. }
                | wire::Request::TakePrompt { .. }
                | wire::Request::FinishPrompt { .. }
        );
        let exchange = Exchange::Operator {
            fence_physical_write: false,
            limit: request.max_reply_bytes(),
            mutates,
            connection: connection.cloned(),
            run: project_read_lease.as_ref().map(|lease| lease.run.clone()),
            use_held_login: matches!(
                request,
                wire::Request::TakePrompt { .. }
                    | wire::Request::CheckPrompt { .. }
                    | wire::Request::FinishPrompt { .. }
                    | wire::Request::ProjectRead(_)
                    | wire::Request::ProjectList(_)
                    | wire::Request::ProjectSearch(_)
            ),
        };
        self.check_operator_exchange(scope, caller, &exchange)?;
        let body = request.encode().map_err(|_| Before(Error::InvalidInput))?;
        let http = operator_http(wire::PATH, body)?;
        let reply = self
            .send_operator(scope, caller, http, &exchange, project_read_lease)
            .await?;
        let file_operation = matches!(
            request,
            wire::Request::ProjectRead(_)
                | wire::Request::ProjectList(_)
                | wire::Request::ProjectSearch(_)
        );
        let data = request
            .parse_reply(&operator_body(reply, mutates, file_operation)?)
            .map_err(|_| Unconfirmed)?;
        exchange
            .authorize(self, scope, caller)
            .map_err(|_| Unconfirmed)?;
        Ok(data)
    }

    fn check_operator_exchange(
        &self,
        scope: &Scope,
        caller: &CallerGrant,
        exchange: &Exchange,
    ) -> std::result::Result<(), OperatorFailure> {
        use OperatorFailure::Before;

        if caller.session().is_bridge() {
            return Err(Before(Error::Unauthorized));
        }
        exchange.authorize(self, scope, caller).map_err(Before)?;
        if !scope
            .capabilities()
            .iter()
            .any(|capability| capability == OPERATOR_REQUESTS_CAPABILITY)
        {
            return Err(Before(Error::Unsupported));
        }
        Ok(())
    }

    async fn send_operator(
        self: &Arc<Self>,
        scope: &Scope,
        caller: &CallerGrant,
        http: Request<Body>,
        exchange: &Exchange,
        project_read_lease: Option<ProjectReadLease>,
    ) -> std::result::Result<super::Reply, OperatorFailure> {
        use OperatorFailure::{Before, Unconfirmed};

        let observer = self
            .enqueue(
                scope.clone(),
                caller.clone(),
                http,
                exchange.clone(),
                project_read_lease,
            )
            .map_err(Before)?;
        match observer.await {
            Ok(Ok(reply)) => Ok(reply),
            Ok(Err(Failure::Before(reason))) => Err(Before(reason)),
            Ok(Err(Failure::Unconfirmed)) | Err(_) => Err(Unconfirmed),
        }
    }
}

fn operator_http(
    path: &'static str,
    body: String,
) -> std::result::Result<Request<Body>, OperatorFailure> {
    Request::post(path)
        .header(header::HOST, "machine.invalid")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CONTENT_LENGTH, body.len())
        .header(header::CONNECTION, "close")
        .body(Body::from(body))
        .map_err(|_| OperatorFailure::Before(Error::Internal))
}

fn operator_body(
    reply: super::Reply,
    mutates: bool,
    file_operation: bool,
) -> std::result::Result<Bytes, OperatorFailure> {
    use OperatorFailure::{Refused, Unconfirmed};

    let error = match reply.status {
        StatusCode::OK => return Ok(reply.body),
        StatusCode::PAYLOAD_TOO_LARGE if file_operation => Error::ResourceLimit,
        StatusCode::BAD_REQUEST | StatusCode::PAYLOAD_TOO_LARGE => Error::InvalidInput,
        StatusCode::UNAUTHORIZED => Error::Unauthorized,
        StatusCode::NOT_FOUND => Error::NotFound,
        StatusCode::CONFLICT => Error::Conflict,
        StatusCode::TOO_MANY_REQUESTS => Error::Busy,
        StatusCode::SERVICE_UNAVAILABLE if !mutates => Error::Unavailable,
        _ => return Err(Unconfirmed),
    };
    Err(Refused(error))
}
