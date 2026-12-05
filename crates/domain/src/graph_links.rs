//! Current local graph relationship settings. No process actions are owned here.
use super::{BoundedWriter, Error as SessionError, budget_depth, new_id};
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeSeq};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

mod arrangement;
mod fork_origins;
mod message;
mod movement;

pub use arrangement::Arrangement;
use fork_origins::ForkOrigin;
pub use fork_origins::ForkOrigins;
pub use movement::{MoveRequest, MovementError};
pub mod positions;
pub mod supervision;
pub mod trigger;

const SCHEMA: u16 = 1;
const MAX_LINKS: usize = 512;
const MAX_OPERATIONS: usize = 64;
const MAX_PROMPT_BYTES: usize = 8 * 1024;
const MAX_EXECUTIONS: u16 = 100;
const MAX_REVISION: u64 = (1 << 53) - 1;
const LINEAGE_LIMIT: u16 = 10;
const LINEAGE_APPROVAL_LINES: u16 = 40;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Error {
    Invalid,
    MissingLink,
    Conflict,
    Limit,
    Entropy,
}

type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Document {
    schema_version: u16,
    revision: u64,
    paused: bool,
    links: Vec<Link>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    positions: Vec<positions::Position>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    automatic_positions: Vec<positions::Position>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    fork_origins: Vec<ForkOrigin>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    schema_version: u16,
    revision: u64,
    paused: bool,
    links: Vec<Link>,
    #[serde(default)]
    positions: Vec<positions::Position>,
    #[serde(default)]
    automatic_positions: Vec<positions::Position>,
    #[serde(default)]
    fork_origins: Vec<ForkOrigin>,
}

#[derive(Serialize)]
pub struct View<'a> {
    revision: u64,
    paused: bool,
    #[serde(serialize_with = "serialize_public_links")]
    links: Vec<&'a Link>,
}

/// Compact graph-screen observation. It deliberately excludes rules and reservation IDs.
#[derive(Serialize)]
pub struct ScreenLink {
    pub id: Uuid,
    pub from: Uuid,
    pub to: Uuid,
    pub kind: &'static str,
    pub paused: bool,
    pub used: u16,
    pub limit: u16,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    id: Uuid,
    from: Uuid,
    to: Uuid,
    rule: Rule,
    limit: u16,
    paused: bool,
    #[serde(default, skip_serializing_if = "Usage::is_empty")]
    usage: Usage,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Usage {
    used: u16,
    last_slot: Option<Uuid>,
    #[serde(default)]
    epoch: u64,
}

impl Usage {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    // Compact JSON size reserved for the largest possible count and UUID.
    fn additional_bytes(self) -> usize {
        const FIELD: usize = br#","usage":{"used":,"last_slot":,"epoch":}"#.len();
        const SLOT_BYTES: usize = 2 + uuid::fmt::Hyphenated::LENGTH;
        const EPOCH_DIGITS: usize = MAX_REVISION.ilog10() as usize + 1;
        const MAX_BYTES: usize = FIELD + 3 + SLOT_BYTES + EPOCH_DIGITS;
        if self.is_empty() {
            return MAX_BYTES;
        }
        let digits = self.used.max(1).ilog10() as usize + 1;
        let slot = if self.last_slot.is_some() {
            SLOT_BYTES
        } else {
            4
        };
        let epoch = self.epoch.max(1).ilog10() as usize + 1;
        MAX_BYTES - (FIELD + digits + slot + epoch)
    }

    fn valid(self) -> bool {
        self.used <= MAX_EXECUTIONS
            && self.epoch <= MAX_REVISION
            && self
                .last_slot
                .is_none_or(|slot| self.used != 0 && !slot.is_nil())
    }
}

/// Identifies the exact durable slot charged before a possible PTY write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeliveryReservation {
    link: Uuid,
    slot: Uuid,
}

/// An existing line that reaches its cap after a settings edit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LoweredLimit {
    pub link_id: Uuid,
    pub limit: u16,
    /// The cap depends on this slot being used rather than refunded.
    pub awaiting: Option<DeliveryReservation>,
}

fn serialize_public_links<S: Serializer>(
    links: &[&Link],
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct PublicLink<'a> {
        id: Uuid,
        from: Uuid,
        to: Uuid,
        rule: &'a Rule,
        limit: u16,
        paused: bool,
        used: u16,
        user_paused: bool,
        limit_reached: bool,
    }

    let mut sequence = serializer.serialize_seq(Some(links.len()))?;
    for link in links {
        sequence.serialize_element(&PublicLink {
            id: link.id,
            from: link.from,
            to: link.to,
            rule: &link.rule,
            limit: link.limit,
            paused: link.paused || link.limit_reached(),
            used: link.usage.used,
            user_paused: link.paused,
            limit_reached: link.limit_reached(),
        })?;
    }
    sequence.end()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    base_revision: u64,
    operations: Vec<Operation>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    Add {
        from: Uuid,
        to: Uuid,
        rule: Rule,
        limit: u16,
    },
    Edit {
        id: Uuid,
        rule: Rule,
        limit: u16,
    },
    Remove {
        id: Uuid,
    },
    PauseLink {
        id: Uuid,
        paused: bool,
    },
    PauseAll {
        paused: bool,
    },
    MoveNode {
        pane_id: Uuid,
        x: positions::Coordinate,
        y: positions::Coordinate,
    },
    ClearPosition {
        pane_id: Uuid,
    },
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Kind {
    Trigger,
    Supervise,
    Approval,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Rule {
    Trigger {
        on: Transition,
        prompt: String,
        #[serde(deserialize_with = "explicit_lines")]
        output_lines: Option<u16>,
        when_busy: Busy,
    },
    Supervise {},
    Approval {
        mode: ApprovalMode,
        output_lines: u16,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Transition {
    Done,
    Blocked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Busy {
    Wait,
    Skip,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ApprovalMode {
    Notify,
    Delegate,
}

fn explicit_lines<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<u16>, D::Error> {
    Option::deserialize(deserializer)
}

impl Rule {
    fn kind(&self) -> Kind {
        match self {
            Self::Trigger { .. } => Kind::Trigger,
            Self::Supervise {} => Kind::Supervise,
            Self::Approval { .. } => Kind::Approval,
        }
    }

    fn validate(&self, limit: u16) -> Result<()> {
        fn lines(count: u16) -> bool {
            (1..=500).contains(&count)
        }
        if !(1..=MAX_EXECUTIONS).contains(&limit) {
            return Err(Error::Invalid);
        }
        match self {
            Self::Trigger {
                prompt,
                output_lines,
                ..
            } => {
                if prompt.len() > MAX_PROMPT_BYTES {
                    return Err(Error::Limit);
                }
                if output_lines.is_some_and(|count| !lines(count))
                    || (output_lines.is_none()
                        && prompt.split("{output}").all(|part| part.trim().is_empty()))
                {
                    return Err(Error::Invalid);
                }
            }
            Self::Approval { output_lines, .. } if !lines(*output_lines) => {
                return Err(Error::Invalid);
            }
            _ => {}
        }
        Ok(())
    }
}

impl Link {
    fn limit_reached(&self) -> bool {
        self.usage.used >= self.limit
    }

    fn present(&self, terminals: &HashSet<Uuid>) -> bool {
        terminals.contains(&self.from) && terminals.contains(&self.to)
    }
}

impl View<'_> {
    pub fn link_ids(&self) -> impl Iterator<Item = Uuid> + '_ {
        self.links.iter().map(|link| link.id)
    }

    /// Current local terminal endpoints eligible for graph observation.
    pub fn observation_panes(&self) -> HashSet<Uuid> {
        self.triggers()
            .filter(trigger::TriggerLink::delivery_configured)
            .flat_map(|link| [link.link.from, link.link.to])
            .collect()
    }

    pub fn delivery(&self, candidate: trigger::Candidate) -> Option<trigger::TriggerLink<'_>> {
        let kind = trigger::DeliveryKind::for_candidate(candidate)?;
        self.triggers().find(|link| {
            link.identity() == candidate.link
                && link.delivery_kind() == Some(kind)
                && link.enables_delivery()
        })
    }

    pub fn triggers(&self) -> impl Iterator<Item = trigger::TriggerLink<'_>> {
        self.links
            .iter()
            .filter_map(|link| trigger::TriggerLink::new(link, self.paused))
    }
}

impl Default for Document {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA,
            revision: 0,
            paused: false,
            links: Vec::new(),
            positions: Vec::new(),
            automatic_positions: Vec::new(),
            fork_origins: Vec::new(),
        }
    }
}

impl Document {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        budget_depth(bytes).map_err(|error| match error {
            SessionError::LimitExceeded => Error::Limit,
            _ => Error::Invalid,
        })?;
        let Wire {
            schema_version,
            revision,
            paused,
            links,
            mut positions,
            mut automatic_positions,
            mut fork_origins,
        } = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
        positions.sort_unstable_by_key(|position| position.pane_id);
        automatic_positions.sort_unstable_by_key(|position| position.pane_id);
        fork_origins.sort_unstable_by_key(ForkOrigin::child);
        let document = Self {
            schema_version,
            revision,
            paused,
            links,
            positions,
            automatic_positions,
            fork_origins,
        };
        document.validate()?;
        // Count the canonical replacement. Input may use a shorter UUID
        // spelling or whitespace that will not be retained.
        document.write_document(None)?;
        Ok(document)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn view(&self, terminals: &HashSet<Uuid>) -> View<'_> {
        View {
            revision: self.revision,
            paused: self.paused,
            links: self
                .links
                .iter()
                .filter(|link| link.present(terminals))
                .collect(),
        }
    }

    pub fn screen_links(&self, terminals: &HashSet<Uuid>) -> Vec<ScreenLink> {
        self.links
            .iter()
            .filter(|link| link.present(terminals))
            .map(|link| ScreenLink {
                id: link.id,
                from: link.from,
                to: link.to,
                kind: match &link.rule {
                    Rule::Trigger { .. } => "trigger",
                    Rule::Supervise { .. } => "supervise",
                    Rule::Approval { .. } => "approval",
                },
                paused: link.paused || link.limit_reached(),
                used: link.usage.used,
                limit: link.limit,
            })
            .collect()
    }

    /// Prepare a single child-to-supervisor relationship using the current revision.
    pub fn supervise_patch(&self, child: Uuid, supervisor: Uuid) -> Patch {
        Patch {
            base_revision: self.revision,
            operations: vec![Operation::Add {
                from: child,
                to: supervisor,
                rule: Rule::Supervise {},
                limit: LINEAGE_LIMIT,
            }],
        }
    }

    pub fn has_supervision(
        &self,
        child: Uuid,
        supervisor: Uuid,
        terminals: &HashSet<Uuid>,
    ) -> bool {
        self.links.iter().any(|link| {
            link.from == child
                && link.to == supervisor
                && matches!(&link.rule, Rule::Supervise { .. })
                && link.present(terminals)
        })
    }

    pub fn layout(&self, nodes: &HashSet<Uuid>) -> positions::Layout<'_> {
        positions::Layout {
            revision: self.revision,
            positions: self
                .positions
                .iter()
                .filter(|position| nodes.contains(&position.pane_id))
                .collect(),
        }
    }

    /// Prepare both the typed replacement and the bounded bytes to write.
    pub fn apply(&self, patch: Patch, terminals: &HashSet<Uuid>) -> Result<(Self, Vec<u8>)> {
        self.apply_for_nodes(patch, terminals, terminals)
    }

    /// Add the eligible child-to-parent lines in one revision of the current graph.
    pub fn apply_lineage(
        &self,
        child: Uuid,
        parent: Uuid,
        terminals: &HashSet<Uuid>,
        nodes: &HashSet<Uuid>,
    ) -> Result<Option<(Self, Vec<u8>)>> {
        if child == parent || !terminals.contains(&child) || !terminals.contains(&parent) {
            return Ok(None);
        }
        let rules = [
            Rule::Supervise {},
            Rule::Approval {
                mode: ApprovalMode::Notify,
                output_lines: LINEAGE_APPROVAL_LINES,
            },
        ];
        let operations = rules
            .into_iter()
            .filter(|rule| {
                !self.links.iter().any(|link| {
                    link.present(terminals)
                        && link.rule.kind() == rule.kind()
                        && (link.from == child || (link.from == parent && link.to == child))
                })
            })
            .map(|rule| Operation::Add {
                from: child,
                to: parent,
                rule,
                limit: LINEAGE_LIMIT,
            })
            .collect::<Vec<_>>();
        if operations.is_empty() {
            return Ok(None);
        }
        let patch = Patch {
            base_revision: self.revision,
            operations,
        };
        self.apply_for_nodes(patch, terminals, nodes).map(Some)
    }

    /// Terminals can be link endpoints while every current node can have a position.
    pub fn apply_for_nodes(
        &self,
        patch: Patch,
        terminals: &HashSet<Uuid>,
        nodes: &HashSet<Uuid>,
    ) -> Result<(Self, Vec<u8>)> {
        if patch.base_revision != self.revision {
            return Err(Error::Conflict);
        }
        if patch.operations.is_empty() || patch.operations.len() > MAX_OPERATIONS {
            return Err(Error::Limit);
        }
        if self.revision == MAX_REVISION {
            return Err(Error::Limit);
        }
        let mut used_ids = self.links.iter().map(|link| link.id).collect();
        let mut changed_positions = HashSet::new();
        let mut next = self.clone();
        next.links.retain(|link| link.present(terminals));
        next.positions
            .retain(|position| nodes.contains(&position.pane_id));
        next.automatic_positions
            .retain(|position| nodes.contains(&position.pane_id));
        next.fork_origins.retain(|origin| origin.present(terminals));
        for operation in patch.operations {
            next.edit(
                operation,
                terminals,
                &mut used_ids,
                nodes,
                &mut changed_positions,
            )?;
        }
        next.revision += 1;
        next.validate()?;
        let bytes = next.encode()?;
        Ok((next, bytes))
    }

    /// Compare an atomic edit with its prior document, discounting only a live reservation.
    pub fn lowered_limits_from(
        &self,
        previous: &Self,
        terminals: &HashSet<Uuid>,
        in_progress: Option<DeliveryReservation>,
    ) -> Vec<LoweredLimit> {
        let previous: HashMap<_, _> = previous.links.iter().map(|link| (link.id, link)).collect();
        let mut lowered = Vec::new();
        for link in &self.links {
            let Some(old) = previous.get(&link.id) else {
                continue;
            };
            if old.paused
                || link.paused
                || old.usage.epoch != link.usage.epoch
                || link.limit >= old.limit
                || !link.limit_reached()
                || !link.present(terminals)
            {
                continue;
            }
            let pending = in_progress.filter(|reservation| {
                reservation.link == link.id && Some(reservation.slot) == link.usage.last_slot
            });
            let confirmed = link.usage.used - u16::from(pending.is_some());
            if confirmed >= old.limit {
                continue;
            }
            let awaiting = if confirmed < link.limit {
                pending
            } else {
                None
            };
            if self.paused && awaiting.is_some() {
                continue;
            }
            lowered.push(LoweredLimit {
                link_id: link.id,
                limit: link.limit,
                awaiting,
            });
        }
        lowered
    }

    /// Charge one slot in the replacement document before starting any PTY write.
    /// The caller must install it only after durable publication has succeeded.
    pub fn reserve_delivery(
        &self,
        identity: trigger::LinkIdentity,
        kind: trigger::DeliveryKind,
        terminals: &HashSet<Uuid>,
    ) -> Result<(Self, Vec<u8>, DeliveryReservation)> {
        let position = self.link_index(identity.id)?;
        let link = &self.links[position];
        let current = trigger::TriggerLink::new(link, self.paused).ok_or(Error::Conflict)?;
        if !current.delivery_configured()
            || current.identity() != identity
            || current.delivery_kind() != Some(kind)
            || !link.present(terminals)
        {
            return Err(Error::Conflict);
        }
        if link.limit_reached() {
            return Err(Error::Limit);
        }
        let slot = new_id().map_err(|_| Error::Entropy)?;
        let mut next = self.clone();
        let usage = &mut next.links[position].usage;
        usage.used += 1;
        usage.last_slot = Some(slot);
        let bytes = next.encode()?;
        Ok((
            next,
            bytes,
            DeliveryReservation {
                link: identity.id,
                slot,
            },
        ))
    }

    /// Check the final charged slot of a delivery against the current saved settings.
    pub fn limit_for_reservation(
        &self,
        reservation: DeliveryReservation,
        terminals: &HashSet<Uuid>,
    ) -> Option<u16> {
        let link = self.links.iter().find(|link| link.id == reservation.link)?;
        (!self.paused
            && !link.paused
            && link.usage.last_slot == Some(reservation.slot)
            && link.limit_reached()
            && link.present(terminals))
        .then_some(link.limit)
    }

    /// Refund only an exactly matching slot after the PTY has confirmed zero
    /// writes. A removed, reset or superseded reservation has no effect.
    pub fn release_unwritten(
        &self,
        reservation: DeliveryReservation,
    ) -> Result<Option<(Self, Vec<u8>)>> {
        let Some(position) = self.links.iter().position(|link| {
            link.id == reservation.link && link.usage.last_slot == Some(reservation.slot)
        }) else {
            return Ok(None);
        };
        let mut next = self.clone();
        let usage = &mut next.links[position].usage;
        usage.used -= 1;
        usage.last_slot = None;
        let bytes = next.encode()?;
        Ok(Some((next, bytes)))
    }

    fn edit(
        &mut self,
        operation: Operation,
        terminals: &HashSet<Uuid>,
        used_ids: &mut HashSet<Uuid>,
        nodes: &HashSet<Uuid>,
        changed_positions: &mut HashSet<Uuid>,
    ) -> Result<()> {
        match operation {
            Operation::Add {
                from,
                to,
                rule,
                limit,
            } => {
                if from == to
                    || from.is_nil()
                    || to.is_nil()
                    || !terminals.contains(&from)
                    || !terminals.contains(&to)
                {
                    return Err(Error::Invalid);
                }
                rule.validate(limit)?;
                let id = new_id().map_err(|_| Error::Entropy)?;
                if !used_ids.insert(id) {
                    return Err(Error::Entropy);
                }
                self.links.push(Link {
                    id,
                    from,
                    to,
                    rule,
                    limit,
                    paused: false,
                    usage: Usage::default(),
                });
            }
            Operation::Edit { id, rule, limit } => {
                rule.validate(limit)?;
                let position = self.link_index(id)?;
                let link = &mut self.links[position];
                if link.rule.kind() != rule.kind() {
                    return Err(Error::Invalid);
                }
                link.rule = rule;
                link.limit = limit;
            }
            Operation::Remove { id } => {
                self.links.remove(self.link_index(id)?);
            }
            Operation::PauseLink { id, paused } => {
                let position = self.link_index(id)?;
                let link = &mut self.links[position];
                if !paused
                    && (link.paused || link.limit_reached())
                    && link.rule.kind() != Kind::Supervise
                {
                    link.usage = Usage {
                        epoch: self.revision + 1,
                        ..Usage::default()
                    };
                }
                link.paused = paused;
            }
            Operation::PauseAll { paused } => self.paused = paused,
            Operation::MoveNode { pane_id, x, y } => {
                positions::edit(
                    &mut self.positions,
                    pane_id,
                    Some((x, y)),
                    nodes,
                    changed_positions,
                )?;
                positions::remove(&mut self.automatic_positions, pane_id);
            }
            Operation::ClearPosition { pane_id } => {
                positions::edit(&mut self.positions, pane_id, None, nodes, changed_positions)?;
                positions::remove(&mut self.automatic_positions, pane_id);
            }
        }
        Ok(())
    }

    fn link_index(&self, id: Uuid) -> Result<usize> {
        if id.is_nil() {
            return Err(Error::Invalid);
        }
        self.links
            .iter()
            .position(|link| link.id == id)
            .ok_or(Error::MissingLink)
    }

    fn validate(&self) -> Result<()> {
        if self.schema_version != SCHEMA || self.revision > MAX_REVISION {
            return Err(Error::Invalid);
        }
        if self.links.len() > MAX_LINKS {
            return Err(Error::Limit);
        }
        positions::validate(&self.positions, &self.automatic_positions)?;
        fork_origins::validate(&self.fork_origins)?;
        let mut ids = HashSet::new();
        let mut directions = HashSet::new();
        let mut supervisors = HashSet::new();
        for link in &self.links {
            let kind = link.rule.kind();
            if link.id.is_nil()
                || link.from.is_nil()
                || link.to.is_nil()
                || link.from == link.to
                || !ids.insert(link.id)
                || !directions.insert((link.from, link.to, kind))
                || !link.usage.valid()
                || link.usage.epoch > self.revision
                || (kind == Kind::Supervise && !link.usage.is_empty())
                || (kind != Kind::Trigger && !supervisors.insert((link.from, kind)))
            {
                return Err(Error::Invalid);
            }
            link.rule.validate(link.limit)?;
        }
        Ok(())
    }

    fn usage_headroom(&self) -> usize {
        self.links
            .iter()
            .filter(|link| link.rule.kind() != Kind::Supervise)
            .map(|link| link.usage.additional_bytes())
            .sum()
    }

    fn encode(&self) -> Result<Vec<u8>> {
        let writer = self.write_document(Some(Vec::new()))?;
        Ok(writer.data.expect("bounded writer collects a document"))
    }

    fn write_document(&self, data: Option<Vec<u8>>) -> Result<BoundedWriter> {
        let mut writer = BoundedWriter {
            data,
            len: self.usage_headroom(),
        };
        serde_json::to_writer(&mut writer, self).map_err(|error| {
            if error.is_io() {
                Error::Limit
            } else {
                Error::Invalid
            }
        })?;
        Ok(writer)
    }
}

#[cfg(test)]
mod tests;
