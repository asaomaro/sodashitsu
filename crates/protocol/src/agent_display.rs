//! Strict requests for the management connection's display-only observation.
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use uuid::Uuid;

/// Bounded WebSocket request frame budget for `agent_display_watch` up to `graph::MAX_PANES` (64).
pub const WATCH_REQUEST_BYTES: usize = 16 * 1024;

fn canonical(value: &str) -> Option<Uuid> {
    let id = Uuid::parse_str(value).ok()?;
    (!id.is_nil() && value == id.hyphenated().to_string()).then_some(id)
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Pane {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPane {
    workspace_id: String,
    pane_id: String,
    run_id: String,
}
impl RawPane {
    fn parse(self) -> Option<Pane> {
        let pane = Pane {
            workspace_id: canonical(&self.workspace_id)?,
            pane_id: canonical(&self.pane_id)?,
            run_id: canonical(&self.run_id)?,
        };
        (pane.workspace_id != pane.pane_id
            && pane.workspace_id != pane.run_id
            && pane.pane_id != pane.run_id)
            .then_some(pane)
    }
}

pub struct Watch {
    pub subscription_id: Uuid,
    pub panes: Vec<Pane>,
}
impl Watch {
    pub fn parse(value: Value) -> Option<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            subscription_id: String,
            panes: Vec<RawPane>,
        }
        let raw: Raw = serde_json::from_value(value).ok()?;
        if raw.panes.len() > crate::graph::MAX_PANES {
            return None;
        }
        let panes: Vec<_> = raw
            .panes
            .into_iter()
            .map(RawPane::parse)
            .collect::<Option<_>>()?;
        let mut unique = HashSet::new();
        if !panes.iter().all(|pane| unique.insert(pane.pane_id)) {
            return None;
        }
        Some(Self {
            subscription_id: canonical(&raw.subscription_id)?,
            panes,
        })
    }
}

pub struct Seen {
    pub pane: Pane,
    pub instance_id: Uuid,
    pub completion_seq: u64,
}
impl Seen {
    pub fn parse(value: Value) -> Option<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            workspace_id: String,
            pane_id: String,
            run_id: String,
            instance_id: String,
            completion_seq: u64,
        }
        let raw: Raw = serde_json::from_value(value).ok()?;
        if raw.completion_seq > crate::session_tools::MAX_SAFE_INTEGER {
            return None;
        }
        let pane = RawPane {
            workspace_id: raw.workspace_id,
            pane_id: raw.pane_id,
            run_id: raw.run_id,
        }
        .parse()?;
        let instance_id = canonical(&raw.instance_id)?;
        if [pane.workspace_id, pane.pane_id, pane.run_id].contains(&instance_id) {
            return None;
        }
        Some(Self {
            pane,
            instance_id,
            completion_seq: raw.completion_seq,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn watch_rejects_duplicate_panes_noncanonical_ids_and_excess() {
        let sub = Uuid::from_u128(0xabcdef).to_string();
        let pane = json!({"workspace_id":Uuid::from_u128(1),"pane_id":Uuid::from_u128(2),"run_id":Uuid::from_u128(3)});
        assert!(Watch::parse(json!({"subscription_id":sub,"panes":[pane]})).is_some());
        assert!(Watch::parse(json!({"subscription_id":sub,"panes":[pane,pane]})).is_none());
        assert!(Watch::parse(json!({"subscription_id":sub.to_uppercase(),"panes":[]})).is_none());
        assert!(
            Watch::parse(
                json!({"subscription_id":sub,"panes":vec![pane; crate::graph::MAX_PANES + 1]})
            )
            .is_none()
        );
    }

    #[test]
    fn seen_requires_canonical_identity_and_safe_sequence() {
        let pane = json!({"workspace_id":Uuid::from_u128(1),"pane_id":Uuid::from_u128(2),"run_id":Uuid::from_u128(3),"instance_id":Uuid::from_u128(4),"completion_seq":crate::session_tools::MAX_SAFE_INTEGER});
        assert!(Seen::parse(pane.clone()).is_some());
        let mut future = pane.clone();
        future["completion_seq"] = json!(crate::session_tools::MAX_SAFE_INTEGER + 1);
        assert!(Seen::parse(future).is_none());
        let mut extra = pane;
        extra["extra"] = json!(true);
        assert!(Seen::parse(extra).is_none());
    }
}
