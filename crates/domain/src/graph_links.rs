//! Current local graph relationship settings. No process actions are owned here.
use super::{BoundedWriter, Error as SessionError, budget_depth, new_id};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

mod message;
pub mod trigger;

const SCHEMA: u16 = 1;
const MAX_LINKS: usize = 512;
const MAX_OPERATIONS: usize = 64;
const MAX_PROMPT_BYTES: usize = 8 * 1024;
const MAX_REVISION: u64 = (1 << 53) - 1;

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
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    schema_version: u16,
    revision: u64,
    paused: bool,
    links: Vec<Link>,
}

#[derive(Serialize)]
pub struct View<'a> {
    revision: u64,
    paused: bool,
    links: Vec<&'a Link>,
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
        if !(1..=100).contains(&limit) {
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
    fn present(&self, terminals: &HashSet<Uuid>) -> bool {
        terminals.contains(&self.from) && terminals.contains(&self.to)
    }
}

impl View<'_> {
    /// Current local terminal endpoints eligible for graph observation.
    pub fn observation_panes(&self) -> HashSet<Uuid> {
        if self.paused {
            return HashSet::new();
        }
        self.triggers()
            .filter(|link| !link.link.paused)
            .flat_map(|link| [link.link.from, link.link.to])
            .collect()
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
        } = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
        let document = Self {
            schema_version,
            revision,
            paused,
            links,
        };
        document.validate()?;
        Ok(document)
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

    /// Prepare both the typed replacement and the bounded bytes to write.
    pub fn apply(&self, patch: Patch, terminals: &HashSet<Uuid>) -> Result<(Self, Vec<u8>)> {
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
        let mut next = self.clone();
        next.links.retain(|link| link.present(terminals));
        for operation in patch.operations {
            next.edit(operation, terminals, &mut used_ids)?;
        }
        next.revision += 1;
        next.validate()?;
        let bytes = next.encode()?;
        Ok((next, bytes))
    }

    fn edit(
        &mut self,
        operation: Operation,
        terminals: &HashSet<Uuid>,
        used_ids: &mut HashSet<Uuid>,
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
                self.links[position].paused = paused;
            }
            Operation::PauseAll { paused } => self.paused = paused,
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
                || (kind != Kind::Trigger && !supervisors.insert((link.from, kind)))
            {
                return Err(Error::Invalid);
            }
            link.rule.validate(link.limit)?;
        }
        Ok(())
    }

    fn encode(&self) -> Result<Vec<u8>> {
        let mut writer = BoundedWriter {
            data: Some(Vec::new()),
            len: 0,
        };
        serde_json::to_writer(&mut writer, self).map_err(|error| {
            if error.is_io() {
                Error::Limit
            } else {
                Error::Invalid
            }
        })?;
        Ok(writer.data.expect("bounded writer collects a document"))
    }
}

#[cfg(test)]
mod tests;
