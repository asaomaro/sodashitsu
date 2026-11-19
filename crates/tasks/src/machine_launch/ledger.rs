use super::{Receipt, State, Target};
use crate::{Error, Id, Result, operator::Activation};
use std::{collections::BTreeMap, sync::Arc};

const MAX_RECEIPTS: usize = 100;
const MAX_STARTING: usize = 2;
const DEADLINE_MS: u64 = 30_000;
const RETAIN_MS: u64 = 10 * 60 * 1000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Owner {
    session: [u8; 32],
    screen: Id,
}

impl Owner {
    pub fn new(session: [u8; 32], screen: Id) -> Self {
        Self { session, screen }
    }
}

#[derive(Clone, Debug)]
pub struct Ticket {
    operation_id: Id,
    identity: Arc<()>,
    deadline_ms: u64,
}

impl Ticket {
    pub fn deadline_ms(&self) -> u64 {
        self.deadline_ms
    }
}

#[derive(Debug)]
pub enum Admission {
    Accepted(Receipt, Ticket),
    Known(Receipt),
}

struct Entry {
    ticket: Ticket,
    owner: Owner,
    peer: Id,
    target: Target,
    state: State,
    claimed: bool,
    retain_until: Option<u64>,
}

impl Entry {
    fn receipt(&self) -> Receipt {
        Receipt {
            operation_id: self.ticket.operation_id,
            request_id: self.target.request_id,
            state: self.state,
        }
    }

    fn reserves_target(&self) -> bool {
        self.claimed || !matches!(self.state, State::Settled(Activation::Failed(_)))
    }
}

#[derive(Default)]
pub struct Ledger {
    entries: BTreeMap<Id, Entry>,
}

impl Ledger {
    fn prune(&mut self, now_ms: u64) {
        self.entries
            .retain(|_, entry| entry.retain_until.is_none_or(|until| now_ms < until));
    }

    pub fn begin(
        &mut self,
        now_ms: u64,
        owner: Owner,
        peer: Id,
        operation_id: Id,
        target: Target,
    ) -> Result<Admission> {
        self.prune(now_ms);
        if let Some(entry) = self.entries.get(&operation_id) {
            return if entry.owner == owner && entry.peer == peer && entry.target == target {
                Ok(Admission::Known(entry.receipt()))
            } else {
                Err(Error::Changed)
            };
        }
        let mut active = 0;
        for entry in self.entries.values() {
            if entry.retain_until.is_none() {
                active += 1;
            }
            if entry.peer == peer
                && entry.target.workspace_id == target.workspace_id
                && entry.target.request_id == target.request_id
                && entry.reserves_target()
            {
                return Err(Error::Changed);
            }
        }
        if active >= MAX_STARTING || self.entries.len() >= MAX_RECEIPTS {
            return Err(Error::Busy);
        }
        let deadline_ms = now_ms.checked_add(DEADLINE_MS).ok_or(Error::Limit)?;
        let ticket = Ticket {
            operation_id,
            identity: Arc::new(()),
            deadline_ms,
        };
        let entry = Entry {
            ticket: ticket.clone(),
            owner,
            peer,
            target,
            state: State::Accepted,
            claimed: false,
            retain_until: None,
        };
        let receipt = entry.receipt();
        self.entries.insert(operation_id, entry);
        Ok(Admission::Accepted(receipt, ticket))
    }

    pub fn status(&mut self, now_ms: u64, owner: Owner, operation_id: Id) -> Option<Receipt> {
        self.prune(now_ms);
        let entry = self.entries.get(&operation_id)?;
        (entry.owner == owner).then(|| entry.receipt())
    }

    fn entry(&mut self, ticket: &Ticket) -> Result<&mut Entry> {
        self.entries
            .get_mut(&ticket.operation_id)
            .filter(|entry| Arc::ptr_eq(&entry.ticket.identity, &ticket.identity))
            .ok_or(Error::Changed)
    }

    /// Record that B handed off its instruction. A can still fail before starting.
    pub fn starting(&mut self, ticket: &Ticket) -> Result<Receipt> {
        let entry = self.entry(ticket)?;
        if entry.state != State::Accepted {
            return Err(Error::Changed);
        }
        entry.claimed = true;
        entry.state = State::Starting;
        Ok(entry.receipt())
    }

    pub fn complete(
        &mut self,
        now_ms: u64,
        ticket: &Ticket,
        activation: Activation,
    ) -> Result<Receipt> {
        let entry = self.entry(ticket)?;
        let settled = State::Settled(activation);
        if entry.state == settled {
            return Ok(entry.receipt());
        }
        if matches!(entry.state, State::Settled(_))
            || matches!(activation, Activation::Launched(_)) && !entry.claimed
        {
            return Err(Error::Changed);
        }
        entry.state = settled;
        entry.retain_until = Some(now_ms.saturating_add(RETAIN_MS));
        Ok(entry.receipt())
    }
}
