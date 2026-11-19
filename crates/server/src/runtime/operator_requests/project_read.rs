//! Current A-side authority for reading one file in the launched B project.
use super::Broker;
use crate::runtime::{
    Error, Result,
    caller::CallerGrant,
    lifecycle::Status,
    machines::{
        proxy::{OperatorFailure, Relay},
        scope::Pin,
    },
    panes::BindingRun,
};
use sodashitsu_protocol::pane_invocation::Target as PaneTarget;
use sodashitsu_tasks::{
    Id,
    machine_operator::{self as wire, project_read as read},
    operator::Location,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use tokio::sync::watch;

pub(super) const ACTIVE_READS: usize = 2;
const MAX_REGISTRATIONS: usize = 32;
const REGISTER_TIME: Duration = Duration::from_secs(10 * 60);

#[derive(Clone)]
pub(in crate::runtime) enum Readiness {
    Starting,
    Installed(Arc<BindingRun>),
    Confirmed(Result<()>),
}

pub(in crate::runtime) async fn wait_for_confirmation(
    mut ready: watch::Receiver<Readiness>,
) -> Result<()> {
    loop {
        let current = ready.borrow_and_update().clone();
        match current {
            Readiness::Starting => ready.changed().await.map_err(|_| Error::Unavailable)?,
            Readiness::Installed(run) => tokio::select! { biased;
                _ = run.ended() => return Err(Error::Closed),
                change = ready.changed() => change.map_err(|_| Error::Unavailable)?,
            },
            Readiness::Confirmed(result) => return result,
        }
    }
}

pub(super) struct Registration {
    pub relay: Arc<Relay>,
    pub caller: CallerGrant,
    pub pin: Pin,
    pub workspace: Id,
    pub request: Id,
    pub claim: wire::Claim,
    pub location: Location,
}

pub(super) struct Scope {
    registration: Registration,
    run: Arc<BindingRun>,
    expires: Instant,
}

impl Scope {
    fn check(&self) -> Result<()> {
        if Instant::now() >= self.expires || !self.run.is_current() {
            return Err(Error::Closed);
        }
        self.registration.pin.check_held(&self.registration.caller)
    }
}

pub(in crate::runtime) struct Access {
    scope: Arc<Scope>,
    slot: Arc<tokio::sync::OwnedSemaphorePermit>,
}

impl Access {
    pub(in crate::runtime) async fn validate(&self, broker: &Broker) -> Result<()> {
        broker
            .panes
            .operator_binding_run(self.scope.registration.location)
            .await?;
        self.authorize()
    }

    pub(in crate::runtime) fn authorize(&self) -> Result<()> {
        self.scope.check()
    }

    pub(in crate::runtime) fn while_run_open<T>(&self, write: impl FnOnce() -> T) -> Option<T> {
        self.scope.run.send_gate.while_open(write)
    }

    pub(in crate::runtime) async fn ended(&self) {
        self.scope.run.ended().await;
    }

    pub(in crate::runtime) async fn read(
        &self,
        broker: &Broker,
        path: read::Path,
        deadline: tokio::time::Instant,
    ) -> Result<read::Reply> {
        let deadline = deadline.min(self.scope.expires.into());
        let read = async {
            self.validate(broker).await?;
            let id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
            let registration = &self.scope.registration;
            let request = read::Request {
                query: read::Query {
                    workspace_id: registration.workspace,
                    request_id: registration.request,
                    run_id: registration.location.run,
                    read_id: Id::parse(&id.to_string()).map_err(|_| Error::Internal)?,
                    path,
                },
                claim: wire::Claim::new(*registration.claim.bytes())
                    .map_err(|_| Error::Internal)?,
            };
            // Keep the slot in the Relay job through channel retirement, even
            // when the caller has already dropped its wait.
            let reply = registration
                .relay
                .read_operator_project(
                    &registration.pin,
                    &registration.caller,
                    request,
                    Arc::clone(&self.slot),
                    deadline,
                    self.scope.run.clone(),
                )
                .await
                .map_err(|error| match error {
                    OperatorFailure::Before(error) | OperatorFailure::Refused(error) => error,
                    OperatorFailure::Unconfirmed => Error::Unavailable,
                })?;
            self.validate(broker).await?;
            Ok(reply)
        };
        tokio::select! { biased;
            _ = self.ended() => Err(Error::Closed),
            response = tokio::time::timeout_at(deadline, read) => {
                response.map_err(|_| Error::Unavailable)?
            }
        }
    }
}

impl Broker {
    pub(super) async fn register_project_read(&self, registration: Registration) -> Result<()> {
        let run = self
            .panes
            .operator_binding_run(registration.location)
            .await?;
        let scope = Scope {
            registration,
            run: Arc::new(run),
            expires: Instant::now() + REGISTER_TIME,
        };
        let mut reads = self.project_reads.lock().map_err(|_| Error::Internal)?;
        if self.clients.status() != Status::Running
            || scope.registration.caller.session().is_bridge()
        {
            return Err(Error::Closed);
        }
        scope.check()?;
        reads.retain(|_, current| current.check().is_ok());
        if reads.len() >= MAX_REGISTRATIONS {
            return Err(Error::Busy);
        }
        let run_id = scope.registration.location.run.as_uuid();
        if reads.contains_key(&run_id) {
            return Err(Error::Conflict);
        }
        reads.insert(run_id, Arc::new(scope));
        Ok(())
    }

    pub(in crate::runtime) fn project_access(&self, pane: PaneTarget) -> Result<Access> {
        if self.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        let scope = {
            let mut reads = self.project_reads.lock().map_err(|_| Error::Internal)?;
            reads.retain(|_, current| current.check().is_ok());
            reads
                .get(&pane.run_id)
                .filter(|scope| scope.registration.location.pane.as_uuid() == pane.pane_id)
                .cloned()
                .ok_or(Error::NotFound)?
        };
        let slot = Arc::clone(&self.project_read_slots)
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        Ok(Access {
            scope,
            slot: Arc::new(slot),
        })
    }

    #[cfg(test)]
    pub(in crate::runtime) async fn read_operator_project(
        &self,
        pane: PaneTarget,
        path: read::Path,
    ) -> Result<read::Reply> {
        let deadline = tokio::time::Instant::now()
            + sodashitsu_protocol::pane_invocation::project_read::EXCHANGE_TIMEOUT;
        self.project_access(pane)?.read(self, path, deadline).await
    }

    pub(super) async fn drain_project_reads(&self) -> Result<()> {
        let _reads = self
            .project_read_slots
            .acquire_many(ACTIVE_READS as u32)
            .await
            .map_err(|_| Error::ShutdownIncomplete)?;
        self.project_read_slots.close();
        self.project_reads
            .lock()
            .map_err(|_| Error::Internal)?
            .clear();
        Ok(())
    }
}
