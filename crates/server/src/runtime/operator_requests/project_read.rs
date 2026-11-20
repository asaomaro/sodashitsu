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
use sodashitsu_protocol::{pane_invocation::Target as PaneTarget, work_memory::Action};
use sodashitsu_tasks::{
    Id,
    machine_operator::{
        self as wire, project_edit as edit, project_exec as exec,
        project_git_commit_diff as commit_diff, project_git_history as git_history,
        project_git_status as git_status, project_git_worktree_diff as git_diff,
        project_list as list, project_memory as memory, project_read as read,
        project_search as search, project_skill as skill,
    },
    operator::Location,
};
use sodashitsu_workspace_files::{
    operator_search::Filter, pane_edit, pane_exec,
    pane_git_commit_diff::Selection as CommitSelection, pane_git_worktree_diff::Selection,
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
    skill_publication: Arc<tokio::sync::Semaphore>,
}

impl Scope {
    fn check(&self) -> Result<()> {
        if Instant::now() >= self.expires || !self.run.is_current() {
            return Err(Error::Closed);
        }
        self.registration.pin.check_held(&self.registration.caller)
    }
}

pub(in crate::runtime) enum FileRequest {
    Read(read::Path),
    List(list::Path),
    Search(Filter),
}

impl FileRequest {
    fn into_wire(self, registration: &Registration, read_id: Id) -> Result<wire::Request> {
        let claim = wire::Claim::new(*registration.claim.bytes()).map_err(|_| Error::Internal)?;
        let workspace_id = registration.workspace;
        let request_id = registration.request;
        let run_id = registration.location.run;
        Ok(match self {
            Self::Read(path) => wire::Request::ProjectRead(read::Request {
                query: read::Query {
                    workspace_id,
                    request_id,
                    run_id,
                    read_id,
                    path,
                },
                claim,
            }),
            Self::Search(filter) => wire::Request::ProjectSearch(search::Request {
                query: search::Query {
                    workspace_id,
                    request_id,
                    run_id,
                    read_id,
                    filter,
                },
                claim,
            }),
            Self::List(path) => wire::Request::ProjectList(list::Request {
                query: list::Query {
                    workspace_id,
                    request_id,
                    run_id,
                    read_id,
                    path,
                },
                claim,
            }),
        })
    }
}

pub(in crate::runtime) struct Access {
    scope: Arc<Scope>,
    slot: Arc<tokio::sync::OwnedSemaphorePermit>,
}

impl Access {
    pub(in crate::runtime) fn admit_skill(&self) -> Result<tokio::sync::OwnedSemaphorePermit> {
        Arc::clone(&self.scope.skill_publication)
            .try_acquire_owned()
            .map_err(|_| Error::Busy)
    }

    pub(in crate::runtime) async fn exec(
        &self,
        broker: &Broker,
        input: &pane_exec::Request,
        deadline: tokio::time::Instant,
    ) -> std::result::Result<exec::Reply, OperatorFailure> {
        use OperatorFailure::{Before, Unconfirmed};

        let deadline = deadline.min(self.scope.expires.into());
        if tokio::time::Instant::now() >= deadline {
            return Err(Before(Error::Unavailable));
        }
        tokio::time::timeout_at(deadline, self.validate(broker))
            .await
            .map_err(|_| Before(Error::Unavailable))?
            .map_err(Before)?;
        let registration = &self.scope.registration;
        let claim =
            wire::Claim::new(*registration.claim.bytes()).map_err(|_| Before(Error::Internal))?;
        let exec_id =
            Id::parse(&input.exec_id.to_string()).map_err(|_| Before(Error::InvalidInput))?;
        let operation = match &input.operation {
            pane_exec::Operation::Start {
                command,
                directory,
                timeout,
            } => exec::Operation::Start {
                command: command.clone(),
                directory: directory.clone(),
                timeout: *timeout,
            },
            pane_exec::Operation::Status => exec::Operation::Status,
            pane_exec::Operation::Cancel => exec::Operation::Cancel,
        };
        let request = exec::Request {
            scope: edit::Scope {
                workspace_id: registration.workspace,
                request_id: registration.request,
                run_id: registration.location.run,
            },
            claim,
            exec_id,
            operation,
            expected_input: input.expected_input.clone(),
        };
        let reply = registration
            .relay
            .operator_project_exec(
                &registration.pin,
                &registration.caller,
                request,
                Arc::clone(&self.slot),
                deadline,
                Arc::clone(&self.scope.run),
            )
            .await;
        if !matches!(reply, Ok(_) | Err(OperatorFailure::Refused(_))) {
            return reply;
        }
        tokio::time::timeout_at(deadline, self.validate(broker))
            .await
            .map_err(|_| Unconfirmed)?
            .map_err(|_| Unconfirmed)?;
        reply
    }

    pub(in crate::runtime) async fn memory(
        &self,
        broker: &Broker,
        action: Arc<Action>,
        deadline: tokio::time::Instant,
    ) -> std::result::Result<memory::ResultBody, OperatorFailure> {
        use OperatorFailure::{Before, Unconfirmed};

        let deadline = deadline.min(self.scope.expires.into());
        if tokio::time::Instant::now() >= deadline {
            return Err(Before(Error::Unavailable));
        }
        tokio::time::timeout_at(deadline, self.validate(broker))
            .await
            .map_err(|_| Before(Error::Unavailable))?
            .map_err(Before)?;
        let registration = &self.scope.registration;
        let claim =
            wire::Claim::new(*registration.claim.bytes()).map_err(|_| Before(Error::Internal))?;
        let id = sodashitsu_domain::new_id().map_err(|_| Before(Error::Internal))?;
        let operation_id = Id::parse(&id.to_string()).map_err(|_| Before(Error::Internal))?;
        let request = memory::Request {
            scope: edit::Scope {
                workspace_id: registration.workspace,
                request_id: registration.request,
                run_id: registration.location.run,
            },
            operation_id,
            claim,
            action,
        };
        let result = registration
            .relay
            .operator_project_memory(
                &registration.pin,
                &registration.caller,
                request,
                Arc::clone(&self.slot),
                deadline,
                Arc::clone(&self.scope.run),
            )
            .await;
        if matches!(&result, Ok(_) | Err(OperatorFailure::Refused(_))) {
            tokio::time::timeout_at(deadline, self.validate(broker))
                .await
                .map_err(|_| Unconfirmed)?
                .map_err(|_| Unconfirmed)?;
        }
        result
    }

    pub(in crate::runtime) async fn edit(
        &self,
        broker: &Broker,
        input: &pane_edit::Request,
        deadline: tokio::time::Instant,
    ) -> std::result::Result<edit::Reply, OperatorFailure> {
        use OperatorFailure::{Before, Unconfirmed};

        let deadline = deadline.min(self.scope.expires.into());
        if tokio::time::Instant::now() >= deadline {
            return Err(Before(Error::Unavailable));
        }
        tokio::time::timeout_at(deadline, self.validate(broker))
            .await
            .map_err(|_| Before(Error::Unavailable))?
            .map_err(Before)?;
        let registration = &self.scope.registration;
        let claim =
            wire::Claim::new(*registration.claim.bytes()).map_err(|_| Before(Error::Internal))?;
        let operation = match input {
            pane_edit::Request::Read(path) => {
                let id = sodashitsu_domain::new_id().map_err(|_| Before(Error::Internal))?;
                let read_id = Id::parse(&id.to_string()).map_err(|_| Before(Error::Internal))?;
                edit::Operation::Read {
                    read_id,
                    path: path.clone(),
                }
            }
            pane_edit::Request::Save {
                path,
                document_id,
                version,
                text,
            } => edit::Operation::Save {
                document_id: *document_id,
                path: path.clone(),
                version: version.clone(),
                text: text.clone(),
            },
            pane_edit::Request::Status { path, document_id } => edit::Operation::Status {
                document_id: *document_id,
                path: path.clone(),
            },
        };
        let request = edit::Request {
            scope: edit::Scope {
                workspace_id: registration.workspace,
                request_id: registration.request,
                run_id: registration.location.run,
            },
            claim,
            operation,
        };
        let reply = registration
            .relay
            .operator_project_edit(
                &registration.pin,
                &registration.caller,
                request,
                Arc::clone(&self.slot),
                deadline,
                Arc::clone(&self.scope.run),
            )
            .await?;
        // The Relay classifies failures after joining its physical send fence.
        // Suppressing a successful reply after authority is lost cannot undo a save.
        tokio::time::timeout_at(deadline, self.validate(broker))
            .await
            .map_err(|_| Unconfirmed)?
            .map_err(|_| Unconfirmed)?;
        Ok(reply)
    }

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

    pub(in crate::runtime) fn publish_project<T>(&self, write: impl FnOnce() -> T) -> Option<T> {
        let registration = &self.scope.registration;
        let expires = registration.pin.expires_at().min(self.scope.expires.into());
        registration
            .pin
            .with_held_connection(&registration.caller, || {
                // The physical mux also takes the run gate after its own lock.
                self.while_run_open(|| (tokio::time::Instant::now() < expires).then(write))
                    .flatten()
            })
    }

    pub(in crate::runtime) async fn ended(&self) {
        self.scope.run.ended().await;
    }

    pub(in crate::runtime) async fn read(
        &self,
        broker: &Broker,
        file: FileRequest,
        deadline: tokio::time::Instant,
    ) -> Result<wire::Reply> {
        self.observe(
            broker,
            deadline,
            async move |registration, read_id, deadline| {
                let request = file
                    .into_wire(registration, read_id)
                    .map_err(OperatorFailure::Before)?;
                registration
                    .relay
                    .operator_project_files(
                        &registration.pin,
                        &registration.caller,
                        request,
                        Arc::clone(&self.slot),
                        deadline,
                        Arc::clone(&self.scope.run),
                    )
                    .await
            },
        )
        .await
    }

    pub(in crate::runtime) async fn git_history(
        &self,
        broker: &Broker,
        deadline: tokio::time::Instant,
    ) -> Result<git_history::Reply> {
        self.observe(broker, deadline, async |registration, read_id, deadline| {
            let claim = wire::Claim::new(*registration.claim.bytes())
                .map_err(|_| OperatorFailure::Before(Error::Internal))?;
            let request = git_history::Request {
                query: git_history::Query {
                    workspace_id: registration.workspace,
                    request_id: registration.request,
                    run_id: registration.location.run,
                    read_id,
                },
                claim,
            };
            registration
                .relay
                .operator_project_git_history(
                    &registration.pin,
                    &registration.caller,
                    request,
                    Arc::clone(&self.slot),
                    deadline,
                    Arc::clone(&self.scope.run),
                )
                .await
        })
        .await
    }

    pub(in crate::runtime) async fn git_status(
        &self,
        broker: &Broker,
        deadline: tokio::time::Instant,
    ) -> Result<git_status::Reply> {
        self.observe(broker, deadline, async |registration, read_id, deadline| {
            let claim = wire::Claim::new(*registration.claim.bytes())
                .map_err(|_| OperatorFailure::Before(Error::Internal))?;
            let request = git_status::Request {
                query: git_status::Query {
                    workspace_id: registration.workspace,
                    request_id: registration.request,
                    run_id: registration.location.run,
                    read_id,
                },
                claim,
            };
            registration
                .relay
                .operator_project_git_status(
                    &registration.pin,
                    &registration.caller,
                    request,
                    Arc::clone(&self.slot),
                    deadline,
                    Arc::clone(&self.scope.run),
                )
                .await
        })
        .await
    }

    pub(in crate::runtime) async fn git_commit_diff(
        &self,
        broker: &Broker,
        selection: &CommitSelection,
        deadline: tokio::time::Instant,
    ) -> Result<commit_diff::Reply> {
        self.observe(broker, deadline, async |registration, read_id, deadline| {
            let claim = wire::Claim::new(*registration.claim.bytes())
                .map_err(|_| OperatorFailure::Before(Error::Internal))?;
            let request = commit_diff::Request {
                query: commit_diff::Query {
                    scope: git_status::Query {
                        workspace_id: registration.workspace,
                        request_id: registration.request,
                        run_id: registration.location.run,
                        read_id,
                    },
                    commit_id: selection.commit_id.clone(),
                    path: selection.path.clone(),
                },
                claim,
            };
            registration
                .relay
                .operator_project_git_commit_diff(
                    &registration.pin,
                    &registration.caller,
                    request,
                    Arc::clone(&self.slot),
                    deadline,
                    Arc::clone(&self.scope.run),
                )
                .await
        })
        .await
    }

    pub(in crate::runtime) async fn git_worktree_diff(
        &self,
        broker: &Broker,
        selection: &Selection,
        deadline: tokio::time::Instant,
    ) -> Result<git_diff::Reply> {
        self.observe(broker, deadline, async |registration, read_id, deadline| {
            let claim = wire::Claim::new(*registration.claim.bytes())
                .map_err(|_| OperatorFailure::Before(Error::Internal))?;
            let request = git_diff::Request {
                query: git_diff::Query {
                    workspace_id: registration.workspace,
                    request_id: registration.request,
                    run_id: registration.location.run,
                    read_id,
                    mode: selection.mode,
                    path: selection.path.clone(),
                },
                claim,
            };
            registration
                .relay
                .operator_project_git_worktree_diff(
                    &registration.pin,
                    &registration.caller,
                    request,
                    Arc::clone(&self.slot),
                    deadline,
                    Arc::clone(&self.scope.run),
                )
                .await
        })
        .await
    }

    pub(in crate::runtime) async fn skill(
        &self,
        broker: &Broker,
        input: &skill::Operation,
        deadline: tokio::time::Instant,
    ) -> Result<skill::Reply> {
        self.observe(broker, deadline, async |registration, read_id, deadline| {
            let claim = wire::Claim::new(*registration.claim.bytes())
                .map_err(|_| OperatorFailure::Before(Error::Internal))?;
            let request = skill::Request {
                query: skill::Query {
                    workspace_id: registration.workspace,
                    request_id: registration.request,
                    run_id: registration.location.run,
                    read_id,
                },
                claim,
                operation: input.clone(),
            };
            registration
                .relay
                .operator_project_skill(
                    &registration.pin,
                    &registration.caller,
                    request,
                    Arc::clone(&self.slot),
                    deadline,
                    Arc::clone(&self.scope.run),
                )
                .await
        })
        .await
    }

    async fn observe<T>(
        &self,
        broker: &Broker,
        deadline: tokio::time::Instant,
        send: impl AsyncFnOnce(
            &Registration,
            Id,
            tokio::time::Instant,
        ) -> std::result::Result<T, OperatorFailure>,
    ) -> Result<T> {
        let deadline = deadline.min(self.scope.expires.into());
        let read = async {
            self.validate(broker).await?;
            let id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
            let read_id = Id::parse(&id.to_string()).map_err(|_| Error::Internal)?;
            // The Relay job holds the slot through physical channel retirement.
            let reply = send(&self.scope.registration, read_id, deadline)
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
            skill_publication: Arc::new(tokio::sync::Semaphore::new(1)),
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
        let reply = self
            .project_access(pane)?
            .read(self, FileRequest::Read(path), deadline)
            .await?;
        match reply {
            wire::Reply::ProjectRead(reply) => Ok(reply),
            _ => Err(Error::Internal),
        }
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
