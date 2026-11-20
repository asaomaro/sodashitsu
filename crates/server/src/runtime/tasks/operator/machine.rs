use super::{Broker, Error, Id, PathBuf, ProjectCheck, Record, Records, Result, State};
use crate::runtime::bridge::realm::{Actor, WeakActor};
use sha2::{Digest, Sha256};
use sodashitsu_machines::control::Role;
use sodashitsu_tasks::{
    extension_operator::PromptOutcome,
    machine_operator::{Claim, PromptRunId, Reply, Request},
    operator::Activation,
};
use subtle::ConstantTimeEq;

pub(super) mod project_edit;
pub(in crate::runtime::tasks) mod project_exec;
mod project_git_commit_diff;
mod project_git_history;
mod project_git_status;
mod project_git_worktree_diff;
mod project_memory;
mod project_read;
pub(super) mod project_skill;

pub(super) struct Accepted {
    actor: WeakActor,
    verifier: [u8; 32],
}

#[derive(Clone, Copy)]
enum Action {
    Claim,
    Check([u8; 32]),
    Finish {
        verifier: [u8; 32],
        result: Activation,
    },
    TakePrompt {
        verifier: [u8; 32],
        run_id: PromptRunId,
    },
    CheckPrompt {
        verifier: [u8; 32],
        run_id: PromptRunId,
        instruction_id: Id,
    },
    FinishPrompt {
        verifier: [u8; 32],
        run_id: PromptRunId,
        instruction_id: Id,
        result: PromptOutcome,
    },
}

impl Action {
    fn proof(&self) -> Option<&[u8; 32]> {
        match self {
            Self::Claim => None,
            Self::Check(verifier)
            | Self::Finish { verifier, .. }
            | Self::TakePrompt { verifier, .. }
            | Self::CheckPrompt { verifier, .. }
            | Self::FinishPrompt { verifier, .. } => Some(verifier),
        }
    }
}

impl Record {
    #[cfg(test)]
    pub(in crate::runtime::tasks) fn activation_for_test(&self) -> Option<Activation> {
        self.activation
    }

    pub(super) fn retire_actor(&mut self) {
        if let Some(claim) = &self.claimed
            && !claim.actor.current()
        {
            if self.activation.is_some() {
                self.claimed = None;
                self.prompts.retire_on_disconnect();
                self.edits.clear();
                self.executions.clear();
                self.skill_catalogue = None;
            } else {
                self.invalidate_project();
            }
        }
    }

    pub(super) fn has_current_launch(&self) -> bool {
        matches!(self.activation, Some(Activation::Launched(_)))
            && self
                .claimed
                .as_ref()
                .is_some_and(|claim| claim.actor.current())
    }

    fn check_claim(&self, actor: &Actor, verifier: &[u8; 32]) -> Result<()> {
        self.claimed
            .as_ref()
            .filter(|claim| {
                claim.actor.belongs_to(actor) && bool::from(claim.verifier.ct_eq(verifier))
            })
            .map(|_| ())
            .ok_or(Error::NotFound)
    }

    fn check_launched_run(&self, run: Id) -> Result<()> {
        if matches!(self.activation, Some(Activation::Launched(location)) if location.run == run) {
            Ok(())
        } else {
            Err(Error::NotFound)
        }
    }

    fn check_action(&self, actor: &Actor, action: &Action) -> Result<()> {
        if let Some(verifier) = action.proof() {
            self.check_claim(actor, verifier)?;
            if let Action::TakePrompt { run_id, .. }
            | Action::CheckPrompt { run_id, .. }
            | Action::FinishPrompt { run_id, .. } = action
            {
                self.check_launched_run(run_id.0)?;
                if let Action::CheckPrompt { instruction_id, .. } = action {
                    self.prompts.check_delivery(*instruction_id)?;
                }
                return Ok(());
            }
            if self.activation.is_some() {
                return Err(Error::Conflict);
            }
            return if self.summary.state == State::Claimed {
                Ok(())
            } else {
                Err(Error::NotFound)
            };
        }
        if self.summary.state != State::Pending {
            return Err(Error::Conflict);
        }
        Ok(())
    }
}

fn authorize(actor: &Actor) -> Result<()> {
    if !actor.current() || actor.role() != Role::TerminalClient {
        return Err(Error::Unauthorized);
    }
    Ok(())
}

fn verifier(claim: &Claim) -> [u8; 32] {
    Sha256::digest(claim.bytes()).into()
}

impl Broker {
    pub(in crate::runtime) async fn machine_operator(
        self: &std::sync::Arc<Self>,
        actor: &Actor,
        request: &Request,
    ) -> Result<Reply> {
        match request {
            Request::List {
                workspace_id,
                after_request_id,
            } => {
                let (requests, more) = self
                    .operator_rows(*workspace_id, *after_request_id, || authorize(actor))
                    .await?;
                let next_after_request_id =
                    requests.last().filter(|_| more).map(|row| row.request_id);
                Ok(Reply::Listed {
                    workspace_id: *workspace_id,
                    requests,
                    next_after_request_id,
                })
            }
            Request::Claim {
                workspace_id,
                request_id,
            } => {
                #[cfg(test)]
                let probe = self
                    .operator_claim_probe
                    .lock()
                    .unwrap()
                    .as_ref()
                    .filter(|probe| probe.id == *request_id)
                    .cloned();
                #[cfg(test)]
                if let Some(probe) = &probe {
                    probe
                        .attempts
                        .fetch_add(1, std::sync::atomic::Ordering::Release);
                }
                let result = self
                    .transfer_operator(actor, *workspace_id, *request_id, Action::Claim)
                    .await;
                #[cfg(test)]
                if let Some(probe) = probe
                    && matches!(result, Ok(Reply::Claimed { .. }))
                {
                    let response = probe.response.lock().unwrap().take();
                    if let Some(response) = response {
                        let (state, retained) = {
                            let records = self.records.lock().unwrap();
                            let item = &records.operators[request_id];
                            (item.summary.state, item.prepared.is_some())
                        };
                        let _ = response.committed.send((state, retained));
                        let _ = response.release.await;
                    }
                }
                result
            }
            Request::Check {
                workspace_id,
                request_id,
                claim,
            } => {
                self.transfer_operator(
                    actor,
                    *workspace_id,
                    *request_id,
                    Action::Check(verifier(claim)),
                )
                .await
            }
            Request::Finish {
                workspace_id,
                request_id,
                claim,
                result,
            } => {
                #[cfg(test)]
                let probe = self
                    .operator_result_probe
                    .lock()
                    .unwrap()
                    .as_ref()
                    .filter(|probe| probe.id == *request_id)
                    .cloned();
                #[cfg(test)]
                if let Some(probe) = &probe {
                    probe
                        .attempts
                        .fetch_add(1, std::sync::atomic::Ordering::Release);
                }
                let replied = self
                    .transfer_operator(
                        actor,
                        *workspace_id,
                        *request_id,
                        Action::Finish {
                            verifier: verifier(claim),
                            result: *result,
                        },
                    )
                    .await;
                #[cfg(test)]
                if let Some(probe) = probe
                    && replied.is_ok()
                {
                    let response = probe.response.lock().unwrap().take();
                    if let Some(response) = response {
                        let _ = response.committed.send(*result);
                        let _ = response.release.await;
                    }
                }
                replied
            }
            Request::TakePrompt {
                workspace_id,
                request_id,
                run_id,
                claim,
            } => {
                self.transfer_operator(
                    actor,
                    *workspace_id,
                    *request_id,
                    Action::TakePrompt {
                        verifier: verifier(claim),
                        run_id: *run_id,
                    },
                )
                .await
            }
            Request::CheckPrompt {
                workspace_id,
                request_id,
                run_id,
                instruction_id,
                claim,
            } => {
                self.transfer_operator(
                    actor,
                    *workspace_id,
                    *request_id,
                    Action::CheckPrompt {
                        verifier: verifier(claim),
                        run_id: *run_id,
                        instruction_id: *instruction_id,
                    },
                )
                .await
            }
            Request::FinishPrompt {
                workspace_id,
                request_id,
                run_id,
                instruction_id,
                claim,
                result,
            } => {
                self.transfer_operator(
                    actor,
                    *workspace_id,
                    *request_id,
                    Action::FinishPrompt {
                        verifier: verifier(claim),
                        run_id: *run_id,
                        instruction_id: *instruction_id,
                        result: *result,
                    },
                )
                .await
            }
            Request::ProjectRead(request) => self.read_operator_project_file(actor, request).await,
            Request::ProjectSearch(request) => {
                self.search_operator_project_files(actor, request).await
            }
            Request::ProjectList(request) => {
                self.list_operator_project_directory(actor, request).await
            }
        }
    }

    fn operator_project_check(
        &self,
        actor: &Actor,
        workspace_id: Id,
        id: Id,
        validate: impl FnOnce(&Record) -> Result<()>,
    ) -> Result<ProjectCheck> {
        authorize(actor)?;
        let target = {
            let records = self.records.lock().map_err(|_| Error::Internal)?;
            let record = records.operators.get(&id).ok_or(Error::NotFound)?;
            if record.summary.workspace_id != workspace_id || record.expires <= self.now() {
                return Err(Error::NotFound);
            }
            record.target.clone()
        };
        self.with_target(&target, |records| {
            authorize(actor)?;
            let record = records.operators.get_mut(&id).ok_or(Error::NotFound)?;
            if !record.target.same(&target) || record.expires <= self.now() {
                return Err(Error::NotFound);
            }
            record.retire_actor();
            validate(record)?;
            Ok(ProjectCheck {
                id,
                target: target.clone(),
                project: record.project.clone().ok_or(Error::Conflict)?,
            })
        })
    }

    async fn transfer_operator(
        self: &std::sync::Arc<Self>,
        actor: &Actor,
        workspace_id: Id,
        id: Id,
        action: Action,
    ) -> Result<Reply> {
        let check = self.operator_project_check(actor, workspace_id, id, |record| {
            record.check_action(actor, &action)
        })?;
        let target = check.target.clone();
        let root = &target.binding.project;
        let observed = self
            .operator_project(PathBuf::from(root), vec![check.clone()])
            .await?;
        if observed.as_ref() != Some(&check.project) {
            return Err(Error::Conflict);
        }
        let new_claim = if matches!(action, Action::Claim) {
            let mut bytes = [0; 32];
            getrandom::fill(&mut bytes).map_err(|_| Error::Internal)?;
            let claim = Claim::new(bytes).map_err(|_| Error::Internal)?;
            let accepted = Accepted {
                actor: actor.downgrade(),
                verifier: verifier(&claim),
            };
            Some((claim, accepted))
        } else {
            None
        };
        let apply_after_observation = matches!(
            action,
            Action::CheckPrompt { .. } | Action::FinishPrompt { .. }
        );
        let actor_at_commit = actor.clone();
        let apply = move |broker: &Broker, check: &ProjectCheck, records: &mut Records| {
            authorize(&actor_at_commit)?;
            let record = records.operators.get_mut(&id).ok_or(Error::NotFound)?;
            if record.expires <= broker.now() || !record.target.same(&check.target) {
                return Err(Error::NotFound);
            }
            if !check.matches(record) {
                return Err(Error::Conflict);
            }
            record.check_action(&actor_at_commit, &action)?;
            match action {
                Action::Claim => {
                    let (claim, accepted) = new_claim.ok_or(Error::Internal)?;
                    let request = record.summary.clone();
                    let instruction = record.prepared.take().ok_or(Error::Internal)?;
                    record.claimed = Some(accepted);
                    record.summary.state = State::Claimed;
                    Ok(Reply::Claimed {
                        request,
                        instruction,
                        claim,
                    })
                }
                Action::Check(_) => Ok(Reply::Current {
                    workspace_id,
                    request_id: id,
                }),
                Action::Finish { result, .. } => {
                    record.activation = Some(result);
                    record.summary.state = match result {
                        Activation::Launched(_) => State::Launched,
                        Activation::Failed(reason) => State::LaunchFailed(reason),
                        Activation::Unknown => State::Unknown,
                    };
                    Ok(Reply::Finished {
                        workspace_id,
                        request_id: id,
                    })
                }
                Action::TakePrompt { run_id, .. } => Ok(Reply::Prompt {
                    workspace_id,
                    request_id: id,
                    run_id,
                    delivery: record.prompts.take_delivery(),
                }),
                Action::CheckPrompt {
                    run_id,
                    instruction_id,
                    ..
                } => Ok(Reply::PromptCurrent {
                    workspace_id,
                    request_id: id,
                    run_id,
                    instruction_id,
                }),
                Action::FinishPrompt {
                    run_id,
                    instruction_id,
                    result,
                    ..
                } => {
                    record.prompts.finish(instruction_id, result)?;
                    Ok(Reply::PromptFinished {
                        workspace_id,
                        request_id: id,
                        run_id,
                        instruction_id,
                    })
                }
            }
        };
        let reply = if apply_after_observation {
            self.in_current_operator_project(
                check.clone(),
                Error::Conflict,
                super::IO_TIME,
                super::ProjectVerification::InRecord(
                    |_: &sodashitsu_persist::operation::Context,
                     _: &sodashitsu_persist::file::ParentDir<'_>| Ok(()),
                ),
                move |broker, check, records, _| apply(broker, check, records),
            )
            .await?
        } else {
            self.with_target(&check.target, |records| apply(self, &check, records))?
        };
        // The exchange now owns the only copy. Confirm the project and the
        // current grant again before letting that exchange publish the body.
        if matches!(
            &reply,
            Reply::Prompt {
                delivery: Some(_),
                ..
            }
        ) {
            let observed = self
                .operator_project(PathBuf::from(root), vec![check.clone()])
                .await?;
            if observed.as_ref() != Some(&check.project) {
                return Err(Error::Conflict);
            }
            self.with_target(&target, |records| {
                authorize(actor)?;
                let record = records.operators.get(&id).ok_or(Error::NotFound)?;
                if !check.matches(record) || record.expires <= self.now() {
                    return Err(Error::NotFound);
                }
                record.check_action(actor, &action)
            })?;
        }
        Ok(reply)
    }
}
