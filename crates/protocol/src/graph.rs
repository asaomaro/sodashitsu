//! Bounded, closed graph-screen observation shared by native clients.
use serde::{Deserialize, Deserializer, Serialize, de::Error};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub const MAX_PANES: usize = 512;
pub const MAX_LINKS: usize = 512;
pub const MAX_ORIGINS: usize = 512;
pub const MAX_BYTES: usize = 1024 * 1024;

fn id<'de, D: Deserializer<'de>>(d: D) -> Result<Uuid, D::Error> {
    let s = String::deserialize(d)?;
    crate::pane_invocation::parse_id(&s).ok_or_else(|| D::Error::custom("invalid graph id"))
}
fn optional_id<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Uuid>, D::Error> {
    let s = Option::<String>::deserialize(d)?;
    s.map(|s| {
        crate::pane_invocation::parse_id(&s).ok_or_else(|| D::Error::custom("invalid graph id"))
    })
    .transpose()
}
fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    Option::deserialize(d)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphScreen {
    pub revision: u64,
    pub paused: bool,
    pub panes: Vec<Pane>,
    pub links: Vec<Link>,
    pub origins: Vec<Origin>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pane {
    #[serde(deserialize_with = "id")]
    pub workspace_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub tab_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub pane_id: Uuid,
    pub kind: PaneKind,
    #[serde(deserialize_with = "optional_id")]
    pub run_id: Option<Uuid>,
    #[serde(deserialize_with = "nullable")]
    pub agent: Option<Agent>,
    #[serde(deserialize_with = "nullable")]
    pub subagents: Option<Subagents>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_named_agent"
    )]
    pub named_agent: Option<NamedAgent>,
}
fn present_named_agent<'de, D: Deserializer<'de>>(d: D) -> Result<Option<NamedAgent>, D::Error> {
    NamedAgent::deserialize(d).map(Some)
}
pub use crate::agent_kind::AgentKind as NamedKind;
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedAgent {
    #[serde(deserialize_with = "id")]
    pub id: Uuid,
    pub kind: NamedKind,
    pub name: crate::agent_names::AgentName,
    pub expires_at: u64,
    pub fresh_for_ms: u16,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaneKind {
    Terminal,
    App,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Agent {
    Claude,
    Codex,
    Copilot,
    Agy,
    Muse,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subagents {
    pub count: u16,
    pub count_incomplete: bool,
}
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Trigger,
    Supervise,
    Approval,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    #[serde(deserialize_with = "id")]
    pub id: Uuid,
    #[serde(deserialize_with = "id")]
    pub from: Uuid,
    #[serde(deserialize_with = "id")]
    pub to: Uuid,
    pub kind: LinkKind,
    pub paused: bool,
    pub used: u16,
    pub limit: u16,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    #[serde(deserialize_with = "id")]
    pub source_pane_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub child_pane_id: Uuid,
}
impl GraphScreen {
    /// Parse and validate the complete observation before exposing any part of it.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_BYTES {
            return None;
        }
        let screen: Self = serde_json::from_slice(bytes).ok()?;
        screen.valid().then_some(screen)
    }
    pub fn valid(&self) -> bool {
        if self.revision >= 1 << 53
            || self.panes.len() > MAX_PANES
            || self.links.len() > MAX_LINKS
            || self.origins.len() > MAX_ORIGINS
        {
            return false;
        }
        let mut panes = HashMap::new();
        let mut tabs = HashMap::new();
        let mut workspaces = HashSet::new();
        let mut runs = HashSet::new();
        for pane in &self.panes {
            if pane.workspace_id.is_nil()
                || pane.tab_id.is_nil()
                || pane.pane_id.is_nil()
                || pane
                    .run_id
                    .is_some_and(|id| id.is_nil() || !runs.insert(id))
                || panes.insert(pane.pane_id, pane.kind).is_some()
                || tabs
                    .insert(pane.tab_id, pane.workspace_id)
                    .is_some_and(|id| id != pane.workspace_id)
                || (pane.kind == PaneKind::App && pane.run_id.is_some())
                || pane.named_agent.is_some_and(|a| {
                    pane.kind != PaneKind::Terminal
                        || pane.run_id.is_none()
                        || a.id.is_nil()
                        || [pane.workspace_id, pane.tab_id, pane.pane_id].contains(&a.id)
                        || pane.run_id == Some(a.id)
                        || a.expires_at == 0
                        || a.expires_at >= (1 << 53)
                        || !(1..=5000).contains(&a.fresh_for_ms)
                })
                || (pane.run_id.is_none() && (pane.agent.is_some() || pane.subagents.is_some()))
                || pane
                    .subagents
                    .as_ref()
                    .is_some_and(|s| pane.agent != Some(Agent::Claude) || s.count > 256)
            {
                return false;
            }
            workspaces.insert(pane.workspace_id);
        }
        if workspaces
            .iter()
            .any(|id| tabs.contains_key(id) || panes.contains_key(id))
            || tabs.keys().any(|id| panes.contains_key(id))
        {
            return false;
        }
        let mut ids = HashSet::new();
        let mut directions = HashSet::new();
        let mut exclusive = HashSet::new();
        for link in &self.links {
            if link.id.is_nil()
                || link.from == link.to
                || !ids.insert(link.id)
                || panes.get(&link.from) != Some(&PaneKind::Terminal)
                || panes.get(&link.to) != Some(&PaneKind::Terminal)
                || !directions.insert((link.from, link.to, link.kind))
                || (link.kind != LinkKind::Trigger && !exclusive.insert((link.from, link.kind)))
                || !(1..=100).contains(&link.limit)
                || link.used > 100
            {
                return false;
            }
        }
        let mut children = HashSet::new();
        for origin in &self.origins {
            if origin.source_pane_id == origin.child_pane_id
                || !children.insert(origin.child_pane_id)
                || panes.get(&origin.source_pane_id) != Some(&PaneKind::Terminal)
                || panes.get(&origin.child_pane_id) != Some(&PaneKind::Terminal)
            {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    #[test]
    fn muse_graph_screen_rejects_subagents() {
        let mut value = json!({"revision":0,"paused":false,"panes":[{"workspace_id":Uuid::from_u128(1),"tab_id":Uuid::from_u128(2),"pane_id":Uuid::from_u128(3),"kind":"terminal","run_id":Uuid::from_u128(4),"agent":"muse","subagents":null}],"links":[],"origins":[]});
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_some());
        value["panes"][0]["subagents"] = json!({"count":0,"count_incomplete":false});
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_none());
    }

    #[test]
    fn agy_graph_screen_accepts_report_but_not_subagent_count() {
        let mut value = json!({"revision":0,"paused":false,"panes":[{"workspace_id":Uuid::from_u128(1),"tab_id":Uuid::from_u128(2),"pane_id":Uuid::from_u128(3),"kind":"terminal","run_id":Uuid::from_u128(4),"agent":"agy","subagents":null}],"links":[],"origins":[]});
        let screen = GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(screen.panes[0].agent, Some(Agent::Agy));
        value["panes"][0]["subagents"] = json!({"count":0,"count_incomplete":false});
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_none());
    }

    #[test]
    fn closed_shape_and_canonical_ids_are_required() {
        let p = Uuid::from_u128(3);
        let mut value = json!({"revision":0,"paused":false,"panes":[{"workspace_id":Uuid::from_u128(1),"tab_id":Uuid::from_u128(2),"pane_id":p,"kind":"terminal","run_id":null,"agent":null,"subagents":null}],"links":[],"origins":[]});
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_some());
        value["panes"][0]["pane_id"] = json!(Uuid::from_u128(0xabcdef).to_string().to_uppercase());
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_none());
        value["panes"][0]["pane_id"] = json!("00000000000000000000000000000003");
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_none());
        value["panes"][0]["pane_id"] = json!(p);
        value["panes"][0]["extra"] = json!(true);
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_none());
    }

    #[test]
    fn named_agent_requires_live_run_and_bounded_freshness() {
        let mut value = json!({"revision":0,"paused":false,"panes":[{"workspace_id":Uuid::from_u128(1),"tab_id":Uuid::from_u128(2),"pane_id":Uuid::from_u128(3),"kind":"terminal","run_id":Uuid::from_u128(4),"agent":null,"subagents":null,"named_agent":{"id":Uuid::from_u128(5),"kind":"claude","name":"worker","expires_at":1000,"fresh_for_ms":1}}],"links":[],"origins":[]});
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_some());
        value["panes"][0]["named_agent"]["fresh_for_ms"] = json!(0);
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_none());
        value["panes"][0]["named_agent"] = Value::Null;
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_none());
    }

    #[test]
    fn named_agents_fit_in_maximum_graph() {
        let panes: Vec<_> = (0..64u128).map(|n| json!({"workspace_id":Uuid::from_u128(1000),"tab_id":Uuid::from_u128(1001),"pane_id":Uuid::from_u128(1+n),"kind":"terminal","run_id":Uuid::from_u128(200+n),"agent":null,"subagents":null,"named_agent":{"id":Uuid::from_u128(400+n),"kind":"claude","name":"abcdefghijklmnopqrstuvwxyz123456","expires_at":5000,"fresh_for_ms":5000}})).collect();
        let bytes = serde_json::to_vec(
            &json!({"revision":0,"paused":false,"panes":panes,"links":[],"origins":[]}),
        )
        .unwrap();
        assert!(bytes.len() < MAX_BYTES);
        assert!(GraphScreen::decode(&bytes).is_some());
    }

    #[test]
    fn limits_nullable_fields_and_relationships_are_checked() {
        let pane = |n: u128| json!({"workspace_id":Uuid::from_u128(1000),"tab_id":Uuid::from_u128(1001),"pane_id":Uuid::from_u128(n),"kind":"terminal","run_id":null,"agent":null,"subagents":null});
        let mut value = json!({"revision":0,"paused":false,"panes":(1..=64).map(pane).collect::<Vec<_>>(),"links":[],"origins":[]});
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_some());
        value["panes"].as_array_mut().unwrap().push(pane(65));
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_none());
        value["panes"].as_array_mut().unwrap().pop();
        value["panes"][0].as_object_mut().unwrap().remove("run_id");
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_none());
        value["panes"][0]["run_id"] = json!(null);
        value["links"] = json!((0..512).map(|n| json!({"id":Uuid::from_u128(2000+n),"from":Uuid::from_u128(1+n/63),"to":Uuid::from_u128(1+n%63 + u128::from(n%63 >= n/63)),"kind":"trigger","paused":false,"used":0,"limit":1})).collect::<Vec<_>>());
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_some());
        let extra = value["links"][0].clone();
        value["links"].as_array_mut().unwrap().push(extra);
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_none());
        value["links"] = json!([]);
        value["origins"] = json!((0..512).map(|n| json!({"source_pane_id":Uuid::from_u128(1),"child_pane_id":Uuid::from_u128(2+n)})).collect::<Vec<_>>());
        // Present endpoints and unique children are independently required.
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_none());
        value["origins"] =
            json!([{"source_pane_id":Uuid::from_u128(1),"child_pane_id":Uuid::from_u128(2)}]);
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_some());
        value["origins"][0]["child_pane_id"] = json!(Uuid::from_u128(1));
        assert!(GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).is_none());
    }
}
