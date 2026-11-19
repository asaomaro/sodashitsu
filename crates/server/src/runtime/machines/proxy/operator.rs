use super::{
    BindingRun, Body, CallerGrant, ConnectionGrant, Error, Exchange, Failure, Instant,
    OwnedSemaphorePermit, ProjectReadLease, Relay, Request, Scope, StatusCode, header,
};
use sodashitsu_machines::control::OPERATOR_REQUESTS_CAPABILITY;
use sodashitsu_tasks::machine_operator::{self as wire, Reply};
use std::sync::Arc;

#[derive(Debug, PartialEq, Eq)]
pub(in crate::runtime) enum OperatorFailure {
    Before(Error),
    Refused(Error),
    Unconfirmed,
}

impl Relay {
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
        use OperatorFailure::{Before, Refused, Unconfirmed};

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
        exchange.authorize(self, scope, caller).map_err(Before)?;
        if !scope
            .capabilities()
            .iter()
            .any(|capability| capability == OPERATOR_REQUESTS_CAPABILITY)
        {
            return Err(Before(Error::Unsupported));
        }
        // Form the sole upstream request. Only this typed path can supply the
        // channel kind, body budget and applicable local WebSocket.
        let body = request.encode().map_err(|_| Before(Error::InvalidInput))?;
        let http = Request::post(wire::PATH)
            .header(header::HOST, "machine.invalid")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::CONTENT_LENGTH, body.len())
            .header(header::CONNECTION, "close")
            .body(Body::from(body))
            .map_err(|_| Before(Error::Internal))?;
        let observer = self
            .enqueue(
                scope.clone(),
                caller.clone(),
                http,
                exchange.clone(),
                project_read_lease,
            )
            .map_err(Before)?;
        let reply = match observer.await {
            Ok(Ok(reply)) => reply,
            Ok(Err(Failure::Before(reason))) => return Err(Before(reason)),
            Ok(Err(Failure::Unconfirmed)) | Err(_) => return Err(Unconfirmed),
        };
        let data = match reply.status {
            StatusCode::OK => request.parse_reply(&reply.body).map_err(|_| Unconfirmed)?,
            StatusCode::PAYLOAD_TOO_LARGE
                if matches!(
                    request,
                    wire::Request::ProjectRead(_)
                        | wire::Request::ProjectList(_)
                        | wire::Request::ProjectSearch(_)
                ) =>
            {
                return Err(Refused(Error::ResourceLimit));
            }
            StatusCode::BAD_REQUEST | StatusCode::PAYLOAD_TOO_LARGE => {
                return Err(Refused(Error::InvalidInput));
            }
            StatusCode::UNAUTHORIZED => return Err(Refused(Error::Unauthorized)),
            StatusCode::NOT_FOUND => return Err(Refused(Error::NotFound)),
            StatusCode::CONFLICT => return Err(Refused(Error::Conflict)),
            StatusCode::TOO_MANY_REQUESTS => return Err(Refused(Error::Busy)),
            StatusCode::SERVICE_UNAVAILABLE if !mutates => return Err(Refused(Error::Unavailable)),
            _ => return Err(Unconfirmed),
        };
        exchange
            .authorize(self, scope, caller)
            .map_err(|_| Unconfirmed)?;
        Ok(data)
    }
}
