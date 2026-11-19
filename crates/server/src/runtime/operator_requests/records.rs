use super::{Failure, Origin, Result};
use crate::auth::Verifier;
use sodashitsu_tasks::{
    Id,
    operator::{Claim, Create, MAX_REQUESTS, Reply, State, Summary, Transition},
};
use std::{collections::BTreeMap, sync::Arc};
use subtle::ConstantTimeEq;
use uuid::Uuid;

const PENDING_TTL_MS: u64 = 10 * 60 * 1000;
const LAUNCHED_TTL_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Default)]
pub(super) struct Records {
    values: BTreeMap<Id, Entry>,
}

pub(super) struct Actor {
    pub(super) owner: Verifier,
    pub(super) connection: Uuid,
}

struct Entry {
    origin: Arc<Origin>,
    summary: Summary,
    until: u64,
    claim: Option<Accepted>,
}

struct Accepted {
    actor: Actor,
    digest: [u8; 32],
}

impl Actor {
    fn same(&self, other: &Self) -> bool {
        self.owner == other.owner && self.connection == other.connection
    }
}

pub(super) enum Change {
    Claim {
        secret: Claim,
        digest: [u8; 32],
    },
    Reject,
    Finish {
        result: sodashitsu_tasks::operator::Finish,
        digest: [u8; 32],
    },
}

impl Records {
    pub(super) fn clear(&mut self) {
        self.values.clear();
    }

    fn expire(&mut self, now: u64) {
        self.values.retain(|_, value| now < value.until);
    }

    pub(super) fn origin(&self, id: Id, now: u64) -> Result<Arc<Origin>> {
        let entry = self.values.get(&id).ok_or(Failure::NotFound)?;
        if now >= entry.until {
            return Err(Failure::Changed);
        }
        Ok(entry.origin.clone())
    }

    pub(super) fn create(&mut self, now: u64, id: Id, origin: Arc<Origin>) -> Result<Summary> {
        self.expire(now);
        let input = origin.input;
        let owner = origin.caller.owner();
        if let Some(entry) = self.values.values().find(|entry| {
            entry.origin.caller.owner() == owner && entry.origin.input.operation == input.operation
        }) {
            return if entry.origin.input == input
                && entry.origin.epoch == origin.epoch
                && entry.origin.project == origin.project
            {
                Ok(entry.summary)
            } else {
                Err(Failure::Changed)
            };
        }
        let occupied = self.values.values().any(|entry| {
            entry.origin.input.target == input.target
                && entry.origin.epoch == origin.epoch
                && entry.origin.project == origin.project
                && entry.origin.caller.owner_current()
                && matches!(entry.summary.state, State::Pending | State::Claimed)
        });
        if occupied || self.values.len() == MAX_REQUESTS {
            return Err(Failure::Busy);
        }
        if self.values.contains_key(&id) {
            return Err(Failure::Internal);
        }
        let summary = summary(id, input);
        self.values.insert(
            id,
            Entry {
                origin,
                summary,
                until: now.saturating_add(PENDING_TTL_MS),
                claim: None,
            },
        );
        Ok(summary)
    }

    pub(super) fn list(
        &mut self,
        now: u64,
        workspace: Id,
        visible: impl Fn(&Origin) -> bool,
    ) -> Vec<Summary> {
        self.expire(now);
        self.values
            .values()
            .filter(|entry| entry.summary.target.workspace == workspace && visible(&entry.origin))
            .map(|entry| entry.summary)
            .collect()
    }

    pub(super) fn apply(
        &mut self,
        now: u64,
        id: Id,
        expected: &Arc<Origin>,
        actor: Actor,
        change: Change,
    ) -> Result<Reply> {
        let entry = self.values.get_mut(&id).ok_or(Failure::NotFound)?;
        if now >= entry.until || !Arc::ptr_eq(expected, &entry.origin) {
            return Err(Failure::Changed);
        }
        let transition = match &change {
            Change::Claim { .. } => Transition::Claim,
            Change::Reject => Transition::Reject,
            Change::Finish { result, digest } => {
                if !entry.claim.as_ref().is_some_and(|claim| {
                    claim.actor.same(&actor) && bool::from(claim.digest.ct_eq(digest))
                }) {
                    return Err(Failure::NotFound);
                }
                Transition::Finish(*result)
            }
        };
        let next = entry
            .summary
            .state
            .transition(transition)
            .ok_or(Failure::Changed)?;
        entry.summary.state = next;
        if next == State::Launched {
            entry.until = now.saturating_add(LAUNCHED_TTL_MS);
        }
        match change {
            Change::Claim { secret, digest } => {
                entry.claim = Some(Accepted { actor, digest });
                Ok(Reply::Claimed {
                    summary: entry.summary,
                    claim: secret,
                })
            }
            Change::Reject | Change::Finish { .. } => {
                entry.claim = None;
                Ok(Reply::Single(entry.summary))
            }
        }
    }
}

fn summary(id: Id, input: Create) -> Summary {
    Summary {
        request: id,
        target: input.target,
        engine: input.engine,
        state: State::Pending,
        activation: None,
    }
}
