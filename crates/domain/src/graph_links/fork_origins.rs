//! Display-only relationships between a forked terminal and its origin.
use super::{Document, Error, MAX_REVISION, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

const MAX_ORIGINS: usize = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ForkOrigin {
    source_pane_id: Uuid,
    child_pane_id: Uuid,
}

impl ForkOrigin {
    pub(super) fn child(&self) -> Uuid {
        self.child_pane_id
    }

    pub(super) fn present(&self, terminals: &HashSet<Uuid>) -> bool {
        terminals.contains(&self.source_pane_id) && terminals.contains(&self.child_pane_id)
    }

    fn valid(&self) -> bool {
        !self.source_pane_id.is_nil()
            && !self.child_pane_id.is_nil()
            && self.source_pane_id != self.child_pane_id
    }
}

#[derive(Serialize)]
pub struct ForkOrigins<'a> {
    revision: u64,
    origins: Vec<&'a ForkOrigin>,
}

impl Document {
    pub fn same_settings_except_fork_origins(&self, other: &Self) -> bool {
        self.schema_version == other.schema_version
            && self.paused == other.paused
            && self.links == other.links
            && self.positions == other.positions
            && self.automatic_positions == other.automatic_positions
    }

    pub fn fork_origins(&self, terminals: &HashSet<Uuid>) -> ForkOrigins<'_> {
        ForkOrigins {
            revision: self.revision,
            origins: self
                .fork_origins
                .iter()
                .filter(|origin| origin.present(terminals))
                .collect(),
        }
    }

    pub fn apply_fork_origin(
        &self,
        source_pane_id: Uuid,
        child_pane_id: Uuid,
        terminals: &HashSet<Uuid>,
    ) -> Result<Option<(Self, Vec<u8>)>> {
        let annotation = ForkOrigin {
            source_pane_id,
            child_pane_id,
        };
        if !annotation.valid() || !annotation.present(terminals) {
            return Ok(None);
        }
        let mut next = self.clone();
        next.fork_origins.retain(|origin| origin.present(terminals));
        let Err(position) = next
            .fork_origins
            .binary_search_by_key(&child_pane_id, ForkOrigin::child)
        else {
            return Ok(None);
        };
        if next.fork_origins.len() >= MAX_ORIGINS || next.revision >= MAX_REVISION {
            return Err(Error::Limit);
        }
        next.fork_origins.insert(position, annotation);
        next.revision += 1;
        let bytes = next.encode()?;
        Ok(Some((next, bytes)))
    }
}

pub(super) fn validate(origins: &[ForkOrigin]) -> Result<()> {
    if origins.len() > MAX_ORIGINS {
        return Err(Error::Limit);
    }
    if origins.iter().any(|origin| !origin.valid())
        || origins
            .windows(2)
            .any(|pair| pair[0].child() >= pair[1].child())
    {
        return Err(Error::Invalid);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn confirmed_origins_roundtrip_once_without_delivery_rules() {
        let source = Uuid::from_u128(1);
        let child = Uuid::from_u128(2);
        let other = Uuid::from_u128(3);
        let current = HashSet::from([source, child, other]);
        let (next, bytes) = Document::default()
            .apply_fork_origin(source, child, &current)
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::to_value(next.view(&current)).unwrap()["links"],
            json!([])
        );
        assert!(
            next.apply_fork_origin(source, child, &current)
                .unwrap()
                .is_none()
        );
        assert!(
            next.apply_fork_origin(other, child, &current)
                .unwrap()
                .is_none()
        );
        let read = Document::parse(&bytes).unwrap();
        assert_eq!(read, next);
        assert_eq!(
            serde_json::to_value(read.fork_origins(&current)).unwrap(),
            json!({
                "revision":1,"origins":[{"source_pane_id":source,"child_pane_id":child}],
            })
        );
        assert_eq!(
            serde_json::to_value(read.fork_origins(&HashSet::from([source]))).unwrap(),
            json!({
                "revision":1,"origins":[],
            })
        );
    }

    #[test]
    fn rejects_bad_and_excess_origins_before_changing_the_graph() {
        let source = Uuid::from_u128(1);
        let child = Uuid::from_u128(2);
        let duplicate = ForkOrigin {
            source_pane_id: source,
            child_pane_id: child,
        };
        assert_eq!(validate(&[duplicate, duplicate]), Err(Error::Invalid));
        assert_eq!(
            validate(&[ForkOrigin {
                source_pane_id: Uuid::nil(),
                child_pane_id: child
            }]),
            Err(Error::Invalid)
        );
        assert_eq!(
            validate(&[ForkOrigin {
                source_pane_id: child,
                child_pane_id: child
            }]),
            Err(Error::Invalid)
        );
        let document = Document {
            fork_origins: (2..=MAX_ORIGINS + 1)
                .map(|index| ForkOrigin {
                    source_pane_id: source,
                    child_pane_id: Uuid::from_u128(index as u128),
                })
                .collect(),
            ..Document::default()
        };
        let additional = Uuid::from_u128((MAX_ORIGINS + 2) as u128);
        let terminals = document
            .fork_origins
            .iter()
            .map(ForkOrigin::child)
            .chain([source, additional])
            .collect();
        assert_eq!(
            document.apply_fork_origin(source, additional, &terminals),
            Err(Error::Limit)
        );
        assert_eq!(document.revision(), 0);
    }
}
