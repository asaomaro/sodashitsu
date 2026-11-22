//! Preview calls from a dedicated logical connection in this runtime.
use super::*;
use crate::runtime::{lifecycle::ConnectionGrant, panes::PreviewHelperProof};
use sodashitsu_preview_helper::{CallError, PreviewMethod, Rpc};
use tokio::sync::watch;

impl From<PreviewMethod> for Method {
    fn from(method: PreviewMethod) -> Self {
        match method {
            PreviewMethod::Attach => Self::Helper(helper::Method::Attach),
            PreviewMethod::Renew => Self::Helper(helper::Method::Renew),
            PreviewMethod::Work => Self::Preparation(preparations::Method::Work),
            PreviewMethod::Active => Self::Preparation(preparations::Method::Active),
            PreviewMethod::Ready => Self::Offer(offers::Method::Ready),
            PreviewMethod::Readiness => Self::Offer(offers::Method::HelperReadiness),
            PreviewMethod::Http(method) => Self::Http(method),
            PreviewMethod::AppSocket(method) => Self::AppSocket(method),
        }
    }
}

pub(in crate::runtime) struct LocalRpc {
    shared: Arc<Shared>,
    lease: Arc<ClientLease>,
    connection: ConnectionGrant,
    viewer: ManagedPreviewViewer,
    next: u32,
    reusable: bool,
    assignment: Option<PreviewHelperProof>,
    ready_proof: Option<watch::Sender<Option<PreviewHelperProof>>>,
}

impl LocalRpc {
    pub(in crate::runtime) fn new(
        shared: Arc<Shared>,
        lease: Arc<ClientLease>,
        viewer: ManagedPreviewViewer,
    ) -> Result<Self, CallError> {
        let connection = lease.grant(&shared.auth).map_err(|_| CallError::Unsent)?;
        let owner = viewer.owner();
        if shared.actor.is_some()
            || !connection.is_normal_for(&shared.clients)
            || !owner.same_session(&connection)
            || owner.id() == connection.id()
        {
            return Err(CallError::Unsent);
        }
        Ok(Self {
            shared,
            lease,
            connection,
            viewer,
            next: 1,
            reusable: true,
            assignment: None,
            ready_proof: None,
        })
    }

    pub(super) fn with_ready_proof(
        mut self,
        proof: watch::Sender<Option<PreviewHelperProof>>,
    ) -> Self {
        self.ready_proof = Some(proof);
        self
    }

    pub(super) fn connection(&self) -> &ConnectionGrant {
        &self.connection
    }
}

impl Drop for LocalRpc {
    fn drop(&mut self) {
        self.lease.close_preview_lease();
    }
}

struct InFlight<'a> {
    lease: &'a ClientLease,
    reusable: &'a mut bool,
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        if !*self.reusable {
            self.lease.close_preview_lease();
        }
    }
}

impl Rpc for LocalRpc {
    async fn call_with_start(
        &mut self,
        method: PreviewMethod,
        params: Value,
        start_by: tokio::time::Instant,
        reply_by: tokio::time::Instant,
    ) -> Result<Option<Value>, CallError> {
        if !self.reusable {
            return Err(CallError::Transport);
        }
        if tokio::time::Instant::now() >= start_by.min(reply_by) {
            return Ok(None);
        }
        let id = self.next;
        let next_id = id.checked_add(1).ok_or(CallError::Unsent)?;
        let command = Method::from(method);
        let maximum = command.request_bytes().ok_or(CallError::Unsent)?;
        // Apply the management WS's entire request budget, including the envelope.
        let mut envelope = json!({"id":id,"method":method.request_name(),"params":params});
        wire::encode(
            &envelope,
            Limits {
                input_bytes: maximum,
                output_bytes: maximum,
                max_depth: 12,
                max_nodes: 4096,
            },
        )
        .map_err(|_| CallError::Unsent)?;
        let pending = match start_operation(
            id,
            command,
            envelope["params"].take(),
            &self.shared,
            &self.lease,
            Admission {
                viewer: Some(&self.viewer),
                start_by: Some(start_by.into_std()),
                reply_by: Some(reply_by.into_std()),
                origin: None,
            },
        ) {
            Ok(pending) => pending,
            Err((_, failure)) => {
                let error = rejected(failure);
                if error == CallError::Transport {
                    self.reusable = false;
                    self.lease.close_preview_lease();
                }
                return Err(error);
            }
        };
        let Some(pending) = pending else {
            return Ok(None);
        };
        self.next = next_id;
        self.reusable = false;
        let in_flight = InFlight {
            lease: &self.lease,
            reusable: &mut self.reusable,
        };
        let deadline = pending.deadline;
        let owner = self.viewer.owner();
        let readiness = if matches!(method, PreviewMethod::Attach) {
            self.ready_proof.take()
        } else {
            None
        };
        let result = tokio::select! {
            biased;
            _ = owner.preview_ended() => Err(CallError::Transport),
            _ = self.connection.preview_ended() => Err(CallError::Transport),
            _ = tokio::time::sleep_until(deadline.into()) => Err(CallError::Transport),
            result = receive(pending, &self.shared, owner, &self.connection, &mut self.assignment, readiness) => result,
        };
        *in_flight.reusable = matches!(result, Ok(Some(_)) | Err(CallError::Rejected(_)));
        result
    }
}

async fn receive(
    pending: Pending,
    _shared: &Shared,
    owner: &ConnectionGrant,
    connection: &ConnectionGrant,
    assignment: &mut Option<PreviewHelperProof>,
    readiness: Option<watch::Sender<Option<PreviewHelperProof>>>,
) -> Result<Option<Value>, CallError> {
    let deadline = pending.deadline;
    let reply = next(&mut Some(pending)).await;
    let publish_unprotected = |result| {
        ConnectionGrant::publish_preview_owners(&[(owner, None), (connection, None)], || {
            if Instant::now() >= deadline {
                Err(CallError::Transport)
            } else {
                result
            }
        })
        .map_err(|_| CallError::Transport)?
    };
    let prepared = match reply.result {
        Ok(prepared) => prepared,
        Err(error) => return publish_unprotected(Err(rejected(error))),
    };
    let mut response: Value =
        serde_json::from_str(&prepared.encoded).map_err(|_| CallError::InvalidReply)?;
    let result = if let Some(value) = response.get_mut("result") {
        Ok(Some(value.take()))
    } else {
        let value = response.get("error").ok_or(CallError::InvalidReply)?;
        Err(CallError::Rejected(
            value
                .get("code")
                .and_then(Value::as_str)
                .ok_or(CallError::InvalidReply)?
                .to_owned(),
        ))
    };
    let Some(authority) = prepared.authority else {
        if result.is_ok() {
            #[cfg(test)]
            if _shared
                .panes
                .pause_preview(
                    crate::runtime::panes::PreviewTestPoint::BeforePublication,
                    None,
                    None,
                    None,
                )
                .await
            {
                return Err(CallError::Transport);
            }
            let proof = assignment.as_ref().ok_or(CallError::Transport)?;
            return proof
                .publish_lease(|| {
                    if Instant::now() >= deadline {
                        return Err(Failure::Cancelled);
                    }
                    Ok(result)
                })
                .map_err(|_| CallError::Transport)?;
        }
        return publish_unprotected(result);
    };
    #[cfg(test)]
    if pause_publication(
        &prepared.encoded,
        prepared.stream_data,
        &authority,
        reply.id,
        _shared,
    )
    .await
    {
        return Err(CallError::Transport);
    }
    match authority.publish(|| result) {
        Ok(result) => {
            if let publication::Subject::PreviewHelper(proof) = authority.subject {
                if let Some(readiness) = readiness {
                    readiness.send_replace(Some(proof.clone()));
                }
                *assignment = Some(proof);
            }
            result
        }
        Err(Failure::Changed) if view_closed(&authority)() => {
            publish_unprotected(Err(rejected(Failure::Changed)))
        }
        Err(error) if !requires_preview_owners(&authority) => {
            publish_unprotected(Err(rejected(error)))
        }
        Err(_) => Err(CallError::Transport),
    }
}

fn rejected(failure: Failure) -> CallError {
    match failure {
        Failure::Unauthorized | Failure::Internal | Failure::Cancelled => CallError::Transport,
        _ => CallError::Rejected(failure_code(failure).to_owned()),
    }
}
