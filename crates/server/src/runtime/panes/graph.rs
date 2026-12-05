//! A local graph observation from one admitted Hub job.
use serde::Serialize;
use sodashitsu_domain::{PaneContent, SessionDocument};
use sodashitsu_protocol::{agent_report::State, subagent_report::Count};
use uuid::Uuid;

pub(super) struct Run {
    pub(super) id: Uuid,
    pub(super) agent: Option<&'static str>,
    pub(super) subagents: Option<Count>,
    pub(super) named_agent: Option<sodashitsu_protocol::graph::NamedAgent>,
}

impl Run {
    pub(super) fn from_report(
        id: Uuid,
        report: &sodashitsu_protocol::agent_report::Reports,
    ) -> Self {
        let agent = match report.parent() {
            State::Reported { engine, .. } => Some(engine.as_str()),
            State::Unreported | State::Ended => None,
        };
        Self {
            id,
            agent,
            subagents: report.child_count(),
            named_agent: None,
        }
    }
}

#[derive(Serialize)]
struct Pane<'a> {
    pane_id: Uuid,
    label: Option<&'a str>,
    kind: Kind,
    run_id: Option<Uuid>,
    agent: Option<&'static str>,
    subagents: Option<Count>,
    #[serde(skip_serializing_if = "Option::is_none")]
    named_agent: Option<sodashitsu_protocol::graph::NamedAgent>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Terminal,
    App,
}

#[derive(Serialize)]
struct Tab<'a> {
    tab_id: Uuid,
    label: &'a str,
    panes: Vec<Pane<'a>>,
}

#[derive(Serialize)]
struct Workspace<'a> {
    workspace_id: Uuid,
    label: &'a str,
    group_id: Option<Uuid>,
    tabs: Vec<Tab<'a>>,
}

#[derive(Serialize)]
pub(super) struct Observation<'a> {
    workspaces: Vec<Workspace<'a>>,
}

impl Observation<'_> {
    pub(super) fn exclude_panes(&mut self, excluded: &std::collections::BTreeSet<Uuid>) {
        for workspace in &mut self.workspaces {
            for tab in &mut workspace.tabs {
                tab.panes.retain(|pane| !excluded.contains(&pane.pane_id));
            }
        }
    }
    pub(super) fn screen_panes(&self) -> Vec<serde_json::Value> {
        self.workspaces
            .iter()
            .flat_map(|workspace| {
                workspace.tabs.iter().flat_map(move |tab| {
                    tab.panes.iter().map(move |pane| {
                        let mut value = serde_json::json!({
                            "workspace_id": workspace.workspace_id,
                            "tab_id": tab.tab_id,
                            "pane_id": pane.pane_id,
                            "kind": pane.kind,
                            "run_id": pane.run_id,
                            "agent": pane.agent,
                            "subagents": pane.subagents,
                        });
                        if let Some(named) = pane.named_agent {
                            value["named_agent"] = serde_json::json!(named);
                        }
                        value
                    })
                })
            })
            .collect()
    }
}

#[derive(Serialize)]
pub(super) struct ArrangementObservation<'a> {
    #[serde(flatten)]
    pub(super) observation: Observation<'a>,
    #[serde(flatten)]
    pub(super) placement: sodashitsu_domain::graph_links::Arrangement<'a>,
}

pub(super) fn observe(
    current: &SessionDocument,
    mut terminal_run: impl FnMut(Uuid) -> Option<Run>,
) -> Observation<'_> {
    let workspaces = current
        .snapshot()
        .workspaces
        .iter()
        .map(|workspace| Workspace {
            workspace_id: workspace.id,
            label: &workspace.label,
            group_id: workspace.group_id,
            tabs: workspace
                .tabs
                .iter()
                .map(|tab| Tab {
                    tab_id: tab.id,
                    label: &tab.label,
                    panes: tab
                        .panes
                        .iter()
                        .map(|pane| {
                            let (kind, run) = match &pane.content {
                                PaneContent::Terminal { .. } => {
                                    (Kind::Terminal, terminal_run(pane.id))
                                }
                                PaneContent::App { .. } => (Kind::App, None),
                            };
                            Pane {
                                pane_id: pane.id,
                                label: pane.label.as_deref(),
                                kind,
                                run_id: run.as_ref().map(|run| run.id),
                                agent: run.as_ref().and_then(|run| run.agent),
                                subagents: run.as_ref().and_then(|run| run.subagents),
                                named_agent: run.and_then(|run| run.named_agent),
                            }
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    Observation { workspaces }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use sodashitsu_domain::{AppBinding, Snapshot, Workspace};

    fn fixture() -> Workspace {
        Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap()
    }

    fn snapshot(workspaces: Vec<Workspace>) -> Snapshot {
        Snapshot {
            saved_ms: 0,
            workspaces,
            groups: vec![],
            focus: None,
        }
    }

    #[test]
    fn graph_preserves_groups_and_terminal_order_without_using_app_reports() {
        let first = fixture();
        let first_pane = first.tabs[0].panes[0].id;
        let mut next_tab = fixture().tabs.remove(0);
        next_tab.label = "アプリのタブ".into();
        next_tab.panes[0].content = PaneContent::App {
            binding: AppBinding {
                id: sodashitsu_domain::new_id().unwrap(),
                extension_key: "user:graph-fixture".into(),
            },
        };
        let app = next_tab.panes[0].id;
        let app_tab = next_tab.id;
        let mut second = fixture();
        let stopped = second.tabs[0].panes[0].id;
        second.tabs.push(next_tab);
        let second_id = second.id;
        let run = sodashitsu_domain::new_id().unwrap();
        let state = SessionDocument::new(snapshot(vec![first, second])).unwrap();
        let result = observe(&state, |pane| {
            assert_ne!(pane, app);
            (pane == first_pane).then_some(Run {
                id: run,
                agent: Some("claude"),
                named_agent: None,
                subagents: Some(Count {
                    count: 0,
                    count_incomplete: false,
                }),
            })
        });
        let result = serde_json::to_value(result).unwrap();
        let workspaces = result["workspaces"].as_array().unwrap();
        assert_eq!(
            workspaces[0]["tabs"][0]["panes"][0],
            json!({
                "pane_id": first_pane, "label": null, "kind": "terminal",
                "run_id": run, "agent": "claude", "subagents": {"count":0,"count_incomplete":false},
            })
        );
        assert_eq!(workspaces[1]["workspace_id"], json!(second_id));
        assert_eq!(
            workspaces[1]["tabs"][0]["panes"][0]["pane_id"],
            json!(stopped)
        );
        assert_eq!(workspaces[1]["tabs"][0]["panes"][0]["run_id"], Value::Null);
        assert_eq!(workspaces[1]["tabs"][1]["tab_id"], json!(app_tab));
        assert_eq!(
            workspaces[1]["tabs"][1]["panes"][0],
            json!({
                "pane_id": app, "label": null, "kind": "app", "run_id":null,
                "agent":null, "subagents":null,
            })
        );
    }

    #[test]
    fn every_valid_local_pane_is_returned_at_the_session_limit() {
        let workspaces: Vec<_> = (0..sodashitsu_domain::MAX_PANES)
            .map(|_| fixture())
            .collect();
        let state = SessionDocument::new(snapshot(workspaces.clone())).unwrap();
        let observed = observe(&state, |_| None);
        assert_eq!(observed.workspaces.len(), sodashitsu_domain::MAX_PANES);
        assert!(
            observed
                .workspaces
                .iter()
                .all(|row| row.tabs[0].panes.len() == 1)
        );
        let mut overflow = workspaces;
        overflow.push(fixture());
        assert!(SessionDocument::new(snapshot(overflow)).is_err());
    }
}
