use crate::{Result, new_id};
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;
// Option is nullable in the current wire, but its field is still required.
fn required_option<'de, D, T>(d: D) -> std::result::Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d)
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub saved_ms: u64,
    pub workspaces: Vec<Workspace>,
    pub groups: Vec<Group>,
    #[serde(deserialize_with = "required_option")]
    pub focus: Option<Focus>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub id: Uuid,
    pub label: String,
    pub cwd: String,
    #[serde(deserialize_with = "required_option")]
    pub group_id: Option<Uuid>,
    pub active_tab_id: Uuid,
    pub tabs: Vec<Tab>,
}
impl Workspace {
    pub fn single(cwd: String, shell: String) -> Result<Self> {
        let id = new_id()?;
        let tab = new_id()?;
        let pane = new_id()?;
        let workspace = Self {
            id,
            label: String::new(),
            cwd: cwd.clone(),
            group_id: None,
            active_tab_id: tab,
            tabs: vec![Tab {
                id: tab,
                label: String::new(),
                focused_pane_id: pane,
                zoomed_pane_id: None,
                layout: Layout::Pane { pane_id: pane },
                panes: vec![Pane {
                    id: pane,
                    label: None,
                    cwd,
                    shell,
                }],
            }],
        };
        crate::validate::snapshot(&Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace.clone()],
            groups: vec![],
            focus: None,
        })?;
        Ok(workspace)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tab {
    pub id: Uuid,
    pub label: String,
    pub focused_pane_id: Uuid,
    #[serde(deserialize_with = "required_option")]
    pub zoomed_pane_id: Option<Uuid>,
    pub layout: Layout,
    pub panes: Vec<Pane>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pane {
    pub id: Uuid,
    #[serde(deserialize_with = "required_option")]
    pub label: Option<String>,
    pub cwd: String,
    pub shell: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub id: Uuid,
    pub label: String,
    pub collapsed: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Focus {
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub pane_id: Uuid,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Layout {
    Pane {
        pane_id: Uuid,
    },
    Split {
        id: Uuid,
        direction: Direction,
        ratio: f64,
        first: Box<Layout>,
        second: Box<Layout>,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Right,
    Down,
}
// The public structs are builders. Only SessionDocument proves validity.
impl Snapshot {
    pub fn empty(saved_ms: u64) -> Self {
        Self {
            saved_ms,
            workspaces: vec![],
            groups: vec![],
            focus: None,
        }
    }
}
