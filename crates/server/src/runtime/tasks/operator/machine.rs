use super::{Broker, Error, Id, PathBuf, ProjectCheck, Record, Result, State};
use crate::runtime::bridge::realm::{Actor, WeakActor};
use sha2::{Digest, Sha256};
use sodashitsu_machines::control::Role;
use sodashitsu_tasks::machine_operator::{Claim, Reply, Request};
use subtle::ConstantTimeEq;

pub(super) struct Accepted {
    actor: WeakActor,
    verifier: [u8; 32],
}

impl Record {
    pub(super) fn retire_actor(&mut self) {
        if self
            .claimed
            .as_ref()
            .is_some_and(|claim| !claim.actor.current())
        {
            self.invalidate_project();
        }
    }

    fn check_claim(&self, actor: &Actor, verifier: Option<&[u8; 32]>) -> Result<()> {
        if let Some(verifier) = verifier {
            if self.summary.state == State::Claimed
                && self.claimed.as_ref().is_some_and(|claim| {
                    claim.actor.belongs_to(actor) && bool::from(claim.verifier.ct_eq(verifier))
                })
            {
                return Ok(());
            }
            return Err(Error::NotFound);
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
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "専用の受け口を次のタスクで接続する")
    )]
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
                self.transfer_operator(actor, *workspace_id, *request_id, None)
                    .await
            }
            Request::Check {
                workspace_id,
                request_id,
                claim,
            } => {
                self.transfer_operator(actor, *workspace_id, *request_id, Some(verifier(claim)))
                    .await
            }
        }
    }

    async fn transfer_operator(
        self: &std::sync::Arc<Self>,
        actor: &Actor,
        workspace_id: Id,
        id: Id,
        existing: Option<[u8; 32]>,
    ) -> Result<Reply> {
        authorize(actor)?;
        let target = {
            let records = self.records.lock().map_err(|_| Error::Internal)?;
            let record = records.operators.get(&id).ok_or(Error::NotFound)?;
            if record.summary.workspace_id != workspace_id || record.expires <= self.now() {
                return Err(Error::NotFound);
            }
            record.target.clone()
        };
        let check = self.with_target(&target, |records| {
            authorize(actor)?;
            let record = records.operators.get_mut(&id).ok_or(Error::NotFound)?;
            if !record.target.same(&target) || record.expires <= self.now() {
                return Err(Error::NotFound);
            }
            record.retire_actor();
            record.check_claim(actor, existing.as_ref())?;
            Ok(ProjectCheck {
                id,
                target: target.clone(),
                project: record.project.clone().ok_or(Error::Conflict)?,
            })
        })?;
        let observed = self
            .operator_project(PathBuf::from(&target.binding.project), vec![check.clone()])
            .await?;
        let new_claim = if existing.is_none() {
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
        self.with_target(&target, |records| {
            authorize(actor)?;
            let record = records.operators.get_mut(&id).ok_or(Error::NotFound)?;
            if record.expires <= self.now() || !record.target.same(&target) {
                return Err(Error::NotFound);
            }
            if !check.matches(record) || observed.as_ref() != Some(&check.project) {
                return Err(Error::Conflict);
            }
            record.check_claim(actor, existing.as_ref())?;
            if let Some((claim, accepted)) = new_claim {
                let request = record.summary.clone();
                let instruction = record.prepared.take().ok_or(Error::Internal)?;
                record.claimed = Some(accepted);
                record.summary.state = State::Claimed;
                Ok(Reply::Claimed {
                    request,
                    instruction,
                    claim,
                })
            } else {
                Ok(Reply::Current {
                    workspace_id,
                    request_id: id,
                })
            }
        })
    }
}
