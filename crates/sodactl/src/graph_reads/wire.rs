use super::IdSelector;
use crate::Failure;
use serde::{Deserialize, Deserializer, Serialize, de::Error};
use serde_json::Value;
use sodashitsu_agent_observation::Request as AgentRequest;
use sodashitsu_domain::MAX_PANES;
use sodashitsu_protocol::pane_invocation::parse_id;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub(super) const MAX_HISTORY: usize = 6400;
const MAX_DATE_MS: u64 = 8_640_000_000_000_000;
const MAX_LABEL_BYTES: usize = 16 * 1024;
const MAX_LINKS: usize = 512;
const MAX_RUNS_PER_LINK: usize = 50;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Deserialize, Serialize)]
#[serde(transparent)]
pub(super) struct Id(#[serde(deserialize_with = "uuid")] pub(super) Uuid);

fn uuid<'de, D: Deserializer<'de>>(decoder: D) -> Result<Uuid, D::Error> {
    let value = String::deserialize(decoder)?;
    parse_id(&value).ok_or_else(|| D::Error::custom("invalid graph UUID"))
}

fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    decoder: D,
) -> Result<Option<T>, D::Error> {
    Option::deserialize(decoder)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Projection {
    pub(super) workspaces: Vec<Workspace>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Workspace {
    pub(super) workspace_id: Id,
    pub(super) label: String,
    #[serde(deserialize_with = "nullable")]
    group_id: Option<Id>,
    pub(super) tabs: Vec<Tab>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Tab {
    pub(super) tab_id: Id,
    pub(super) label: String,
    pub(super) panes: Vec<Pane>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pane {
    pub(super) pane_id: Id,
    #[serde(deserialize_with = "nullable")]
    pub(super) label: Option<String>,
    pub(super) kind: PaneKind,
    #[serde(deserialize_with = "nullable")]
    pub(super) run_id: Option<Id>,
    #[serde(deserialize_with = "nullable")]
    pub(super) agent: Option<Agent>,
    #[serde(deserialize_with = "nullable")]
    subagents: Option<Subagents>,
    #[serde(
        default,
        deserialize_with = "present_named",
        skip_serializing_if = "Option::is_none"
    )]
    named_agent: Option<sodashitsu_protocol::graph::NamedAgent>,
}

fn present_named<'de, D: Deserializer<'de>>(
    decoder: D,
) -> Result<Option<sodashitsu_protocol::graph::NamedAgent>, D::Error> {
    sodashitsu_protocol::graph::NamedAgent::deserialize(decoder).map(Some)
}

#[derive(Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum PaneKind {
    Terminal,
    App,
}

#[derive(Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Agent {
    Claude,
    Codex,
    Copilot,
    Agy,
    Muse,
}

impl Agent {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Copilot => "copilot",
            Self::Agy => "agy",
            Self::Muse => "muse",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Subagents {
    count: u16,
    count_incomplete: bool,
}

#[derive(Clone, Copy)]
pub(super) enum PaneSelection {
    Terminals,
    AllPanes,
}

// The ordinary management projection has the same shape and limits as the Vue graph.
impl Projection {
    pub(super) fn decode(value: Value) -> Option<Self> {
        let projection: Self = serde_json::from_value(value).ok()?;
        let mut ids = HashSet::new();
        let mut groups = HashSet::new();
        let mut panes = 0;
        for workspace in &projection.workspaces {
            groups.extend(workspace.group_id);
            if !ids.insert(workspace.workspace_id)
                || workspace.label.len() > MAX_LABEL_BYTES
                || workspace.tabs.is_empty()
            {
                return None;
            }
            for tab in &workspace.tabs {
                if !ids.insert(tab.tab_id)
                    || tab.label.len() > MAX_LABEL_BYTES
                    || tab.panes.is_empty()
                {
                    return None;
                }
                for pane in &tab.panes {
                    panes += 1;
                    if panes > MAX_PANES
                        || !ids.insert(pane.pane_id)
                        || !pane.valid()
                        || pane.named_agent.is_some_and(|a| {
                            let ids = [
                                workspace.workspace_id.0,
                                pane.pane_id.0,
                                pane.run_id.map(|r| r.0).unwrap_or(Uuid::nil()),
                                a.id,
                            ];
                            ids.iter().any(Uuid::is_nil)
                                || (0..ids.len())
                                    .any(|i| (i + 1..ids.len()).any(|j| ids[i] == ids[j]))
                        })
                    {
                        return None;
                    }
                }
            }
        }
        ids.is_disjoint(&groups).then_some(projection)
    }

    pub(super) fn terminal(
        &self,
        selector: &IdSelector,
        selection: PaneSelection,
    ) -> Result<AgentRequest, Failure> {
        let mut matches = self.workspaces.iter().flat_map(|workspace| {
            workspace
                .tabs
                .iter()
                .flat_map(|tab| &tab.panes)
                .filter(|pane| {
                    (matches!(selection, PaneSelection::AllPanes)
                        || pane.kind == PaneKind::Terminal)
                        && selector.matches(pane.pane_id.0)
                })
                .map(|pane| (workspace.workspace_id, pane))
        });
        let error = |name, message: &str| Failure {
            name,
            message: message.into(),
            code: 1,
        };
        let (workspace, pane) = matches.next().ok_or_else(|| {
            error(
                "AgentTargetUnavailable",
                "no current local terminal matches TARGET",
            )
        })?;
        if matches.next().is_some() {
            return Err(error(
                "AgentTargetAmbiguous",
                match selection {
                    PaneSelection::Terminals => {
                        "more than one current local terminal matches TARGET"
                    }
                    PaneSelection::AllPanes => "more than one current local pane matches TARGET",
                },
            ));
        }
        if pane.kind != PaneKind::Terminal {
            return Err(error(
                "AgentTargetUnavailable",
                "the selected pane is not a terminal",
            ));
        }
        let run = pane
            .run_id
            .ok_or_else(|| error("AgentTargetUnavailable", "the selected terminal is stopped"))?;
        AgentRequest::new(workspace.0, pane.pane_id.0, run.0).map_err(|_| super::invalid_reply())
    }
}

impl Pane {
    fn valid(&self) -> bool {
        self.label
            .as_ref()
            .is_none_or(|label| label.len() <= MAX_LABEL_BYTES)
            && (self.kind == PaneKind::Terminal || self.run_id.is_none())
            && (self.run_id.is_some() || self.agent.is_none() && self.subagents.is_none())
            && self.named_agent.is_none_or(|a| {
                self.kind == PaneKind::Terminal
                    && self.run_id.is_some()
                    && a.expires_at > 0
                    && a.expires_at < (1 << 53)
                    && (1..=5000).contains(&a.fresh_for_ms)
            })
            && self
                .subagents
                .as_ref()
                .is_none_or(|report| self.agent == Some(Agent::Claude) && report.count <= 256)
    }
}

const MAX_REMOTE_NODES: usize = 64;
const COORDINATE_LIMIT: f64 = 1_000_000.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Endpoint {
    Local(Id),
    Remote { machine_id: Id, pane_id: Id },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RemoteEndpoint {
    machine_id: Id,
    pane_id: Id,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawEndpoint {
    Local(Id),
    Remote(RemoteEndpoint),
}

impl<'de> serde::Deserialize<'de> for Endpoint {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match RawEndpoint::deserialize(deserializer)? {
            RawEndpoint::Local(id) => Ok(Self::Local(id)),
            RawEndpoint::Remote(r) => Ok(Self::Remote {
                machine_id: r.machine_id,
                pane_id: r.pane_id,
            }),
        }
    }
}

impl serde::Serialize for Endpoint {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match *self {
            Self::Local(id) => id.serialize(serializer),
            Self::Remote {
                machine_id,
                pane_id,
            } => RemoteEndpoint {
                machine_id,
                pane_id,
            }
            .serialize(serializer),
        }
    }
}

impl Endpoint {
    pub(super) fn display_label(&self) -> String {
        match self {
            Self::Local(id) => id.0.to_string(),
            Self::Remote {
                machine_id,
                pane_id,
            } => format!(
                "{}:{}",
                &machine_id.0.to_string()[..8],
                &pane_id.0.to_string()[..8]
            ),
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RemoteNode {
    pub(super) key: Endpoint,
    x: f64,
    y: f64,
}

impl RemoteNode {
    fn valid(&self) -> bool {
        matches!(self.key, Endpoint::Remote { .. })
            && self.x.is_finite()
            && self.y.is_finite()
            && self.x.abs() <= COORDINATE_LIMIT
            && self.y.abs() <= COORDINATE_LIMIT
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Settings {
    pub(super) revision: u64,
    pub(super) paused: bool,
    pub(super) links: Vec<Link>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) remote_nodes: Vec<RemoteNode>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Link {
    pub(super) id: Id,
    pub(super) from: Endpoint,
    pub(super) to: Endpoint,
    rule: Rule,
    pub(super) limit: u16,
    pub(super) paused: bool,
    pub(super) used: u16,
    pub(super) user_paused: bool,
    pub(super) limit_reached: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Rule {
    Trigger {
        on: Transition,
        prompt: String,
        #[serde(deserialize_with = "nullable")]
        output_lines: Option<u16>,
        when_busy: Busy,
    },
    Supervise {},
    Approval {
        mode: ApprovalMode,
        output_lines: u16,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Transition {
    Done,
    Blocked,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Busy {
    Wait,
    Skip,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum ApprovalMode {
    Notify,
    Delegate,
}

impl Link {
    pub(super) fn kind(&self) -> &'static str {
        match self.rule {
            Rule::Trigger { .. } => "trigger",
            Rule::Supervise { .. } => "supervise",
            Rule::Approval { .. } => "approval",
        }
    }
}

impl Rule {
    fn valid(&self) -> bool {
        let lines = |count: u16| (1..=500).contains(&count);
        match self {
            Self::Trigger {
                prompt,
                output_lines,
                ..
            } => {
                prompt.len() <= 8 * 1024
                    && output_lines.map_or_else(
                        || prompt.split("{output}").any(|part| !part.trim().is_empty()),
                        lines,
                    )
            }
            Self::Supervise {} => true,
            Self::Approval { output_lines, .. } => lines(*output_lines),
        }
    }
}

pub(super) fn valid_rule(value: Value) -> bool {
    serde_json::from_value::<Rule>(value).is_ok_and(|rule| rule.valid())
}

impl Settings {
    pub(super) fn decode(value: Value) -> Option<Self> {
        let settings: Self = serde_json::from_value(value).ok()?;
        if settings.revision >= 1 << 53
            || settings.links.len() > MAX_LINKS
            || settings.remote_nodes.len() > MAX_REMOTE_NODES
        {
            return None;
        }
        let mut remote_keys = HashSet::new();
        for node in &settings.remote_nodes {
            if !node.valid() || !remote_keys.insert(node.key) {
                return None;
            }
        }
        let mut ids = HashSet::new();
        let mut directions = HashSet::new();
        let mut supervisors = HashSet::new();
        for link in &settings.links {
            let kind = link.kind();
            if link.from == link.to
                || !ids.insert(link.id)
                || !directions.insert((link.from, link.to, kind))
                || (kind != "trigger" && !supervisors.insert((link.from, kind)))
                || !(1..=100).contains(&link.limit)
                || link.used > 100
                || link.limit_reached != (link.used >= link.limit)
                || link.paused != (link.user_paused || link.limit_reached)
                || !link.rule.valid()
            {
                return None;
            }
        }
        Some(settings)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct History {
    pub(super) runs: Vec<Run>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Run {
    pub(super) link_id: Id,
    pub(super) at_ms: u64,
    pub(super) result: Outcome,
    #[serde(
        default,
        deserialize_with = "defined",
        skip_serializing_if = "Option::is_none"
    )]
    pub(super) reason: Option<String>,
    #[serde(
        default,
        deserialize_with = "defined",
        skip_serializing_if = "Option::is_none"
    )]
    pub(super) text: Option<String>,
}

fn defined<'de, D: Deserializer<'de>>(decoder: D) -> Result<Option<String>, D::Error> {
    String::deserialize(decoder).map(Some)
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Outcome {
    Sent,
    Waiting,
    Skipped,
    Failed,
}

impl Outcome {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::Waiting => "waiting",
            Self::Skipped => "skipped",
            Self::Failed => "failed",
        }
    }
}

impl Run {
    fn valid(&self) -> bool {
        match (&self.result, self.reason.as_deref(), self.text.as_deref()) {
            (Outcome::Waiting, None, None) => true,
            (Outcome::Sent, None, Some(text)) => text.chars().take(201).count() <= 200,
            (Outcome::Skipped, Some(reason), None) => matches!(
                reason,
                "paused"
                    | "limit"
                    | "source_changed"
                    | "target_changed"
                    | "target_absent"
                    | "blocked"
                    | "busy"
                    | "busy_timeout"
                    | "resolved"
                    | "policy_changed"
                    | "cancelled"
            ),
            (Outcome::Failed, Some(reason), None) => matches!(
                reason,
                "revoked"
                    | "reservation_failed"
                    | "reservation_unknown"
                    | "unwritten"
                    | "partial"
                    | "write_unknown"
            ),
            _ => false,
        }
    }
}

impl History {
    pub(super) fn decode(value: Value, link: Option<Id>, limit: usize) -> Option<Self> {
        let history: Self = serde_json::from_value(value).ok()?;
        if history.runs.len() > limit {
            return None;
        }
        let mut latest = MAX_DATE_MS;
        let mut counts = HashMap::new();
        for run in &history.runs {
            let count = counts.entry(run.link_id).or_insert(0);
            *count += 1;
            if *count > MAX_RUNS_PER_LINK
                || link.is_some_and(|id| run.link_id != id)
                || run.at_ms > latest
                || !run.valid()
            {
                return None;
            }
            latest = run.at_ms;
        }
        Some(history)
    }
}

#[cfg(test)]
mod named_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn muse_projection_rejects_subagents() {
        let mut value = json!({"workspaces":[{"workspace_id":"11111111-1111-4111-8111-111111111111","label":"w","group_id":null,"tabs":[{"tab_id":"22222222-2222-4222-8222-222222222222","label":"t","panes":[{"pane_id":"33333333-3333-4333-8333-333333333333","label":null,"kind":"terminal","run_id":"44444444-4444-4444-8444-444444444444","agent":"muse","subagents":null}]}]}]});
        assert!(Projection::decode(value.clone()).is_some());
        value["workspaces"][0]["tabs"][0]["panes"][0]["subagents"] =
            json!({"count":0,"count_incomplete":false});
        assert!(Projection::decode(value).is_none());
    }

    #[test]
    fn agy_projection_accepts_report_but_not_subagent_count() {
        let mut value = json!({"workspaces":[{"workspace_id":"11111111-1111-4111-8111-111111111111","label":"w","group_id":null,"tabs":[{"tab_id":"22222222-2222-4222-8222-222222222222","label":"t","panes":[{"pane_id":"33333333-3333-4333-8333-333333333333","label":null,"kind":"terminal","run_id":"44444444-4444-4444-8444-444444444444","agent":"agy","subagents":null}]}]}]});
        assert!(Projection::decode(value.clone()).is_some());
        value["workspaces"][0]["tabs"][0]["panes"][0]["subagents"] =
            json!({"count":0,"count_incomplete":false});
        assert!(Projection::decode(value).is_none());
    }

    #[test]
    fn named_projection_requires_current_distinct_identity_and_bounded_metadata() {
        let mut value = json!({"workspaces":[{"workspace_id":"11111111-1111-4111-8111-111111111111","label":"w","group_id":null,"tabs":[{"tab_id":"22222222-2222-4222-8222-222222222222","label":"t","panes":[{"pane_id":"33333333-3333-4333-8333-333333333333","label":null,"kind":"terminal","run_id":"44444444-4444-4444-8444-444444444444","agent":null,"subagents":null,"named_agent":{"id":"55555555-5555-4555-8555-555555555555","kind":"muse","name":"worker","expires_at":42,"fresh_for_ms":10}}]}]}]});
        assert!(Projection::decode(value.clone()).is_some());
        for bad in [
            json!(null),
            json!({"id":"33333333-3333-4333-8333-333333333333","kind":"muse","name":"worker","expires_at":42,"fresh_for_ms":10}),
            json!({"id":"55555555-5555-4555-8555-555555555555","kind":"muse","name":"BAD","expires_at":42,"fresh_for_ms":10}),
            json!({"id":"55555555-5555-4555-8555-555555555555","kind":"muse","name":"worker","expires_at":42,"fresh_for_ms":0}),
        ] {
            value["workspaces"][0]["tabs"][0]["panes"][0]["named_agent"] = bad;
            assert!(Projection::decode(value.clone()).is_none());
        }
    }

    #[test]
    fn settings_decodes_remote_nodes_and_remote_link_endpoints() {
        let machine = "11111111-1111-4111-8111-111111111111";
        let remote_pane = "22222222-2222-4222-8222-222222222222";
        let local_pane = "33333333-3333-4333-8333-333333333333";
        let link_id = "44444444-4444-4444-8444-444444444444";
        let value = json!({
            "revision": 3,
            "paused": false,
            "remote_nodes": [
                {"key": {"machine_id": machine, "pane_id": remote_pane}, "x": 120.0, "y": 40.0}
            ],
            "links": [{
                "id": link_id,
                "from": local_pane,
                "to": {"machine_id": machine, "pane_id": remote_pane},
                "rule": {"kind": "trigger", "on": "done", "prompt": "go", "output_lines": null, "when_busy": "wait"},
                "limit": 5,
                "used": 0,
                "user_paused": false,
                "limit_reached": false,
                "paused": false
            }]
        });
        let decoded = Settings::decode(value).expect("valid remote graph settings");
        assert_eq!(decoded.remote_nodes.len(), 1);
        assert_eq!(decoded.links.len(), 1);
        assert_eq!(decoded.links[0].to.display_label(), "11111111:22222222");

        // Local key inside remote_nodes or unknown field inside remote endpoint must be rejected
        let bad_local_key = json!({
            "revision": 3,
            "paused": false,
            "remote_nodes": [{"key": local_pane, "x": 0.0, "y": 0.0}],
            "links": []
        });
        assert!(Settings::decode(bad_local_key).is_none());
        let bad_extra_field = json!({
            "revision": 3,
            "paused": false,
            "remote_nodes": [{"key": {"machine_id": machine, "pane_id": remote_pane, "extra": 1}, "x": 0.0, "y": 0.0}],
            "links": []
        });
        assert!(Settings::decode(bad_extra_field).is_none());
    }
}
