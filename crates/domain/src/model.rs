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
    pub project_dir: Option<String>,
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
            project_dir: None,
            group_id: None,
            active_tab_id: tab,
            tabs: vec![Tab {
                id: tab,
                label: String::new(),
                focused_pane_id: pane,
                zoomed_pane_id: None,
                layout: Layout::Pane { pane_id: pane },
                views: vec![],
                app_perspective: None,
                panes: vec![Pane {
                    id: pane,
                    label: None,
                    content: PaneContent::Terminal { cwd, shell },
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
    pub views: Vec<ViewBinding>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_perspective"
    )]
    pub app_perspective: Option<AppPerspective>,
}
fn present_perspective<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<AppPerspective>, D::Error> {
    AppPerspective::deserialize(d).map(Some)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppPerspective {
    App,
    Terminal,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pane {
    pub id: Uuid,
    #[serde(deserialize_with = "required_option")]
    pub label: Option<String>,
    pub content: PaneContent,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PaneContent {
    Terminal { cwd: String, shell: String },
    App { binding: AppBinding },
}
impl PaneContent {
    pub fn terminal(&self) -> Option<(&str, &str)> {
        match self {
            Self::Terminal { cwd, shell } => Some((cwd, shell)),
            Self::App { .. } => None,
        }
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppBinding {
    pub id: Uuid,
    pub extension_key: String,
}
impl std::fmt::Debug for AppBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppBinding")
            .field("id", &self.id)
            .field("key_bytes", &self.extension_key.len())
            .finish()
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewBinding {
    pub id: Uuid,
    pub extension_key: String,
    pub view_id: String,
    pub target: ViewTarget,
    pub pane_id: Uuid,
    pub placement: ViewPlacement,
}
impl ViewBinding {
    pub fn display_name(&self) -> String {
        self.id.simple().to_string()
    }
}
impl std::fmt::Debug for ViewBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewBinding")
            .field("id", &self.id)
            .field("key_bytes", &self.extension_key.len())
            .field("view_id_bytes", &self.view_id.len())
            .field("target", &self.target)
            .field("pane_id", &self.pane_id)
            .field("placement", &self.placement)
            .finish()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewTarget {
    Tab,
    Pane,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ViewPlacement {
    Left,
    Right,
    Top,
    Bottom,
    Float,
    BandTop,
    BandBottom,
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

/// Identify the terminal layout verified by both ends of a tab connection.
pub fn terminal_layout_digest(
    layout: &Layout,
    zoom: Option<Uuid>,
    terminals: impl IntoIterator<Item = Uuid>,
) -> Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    let ids: std::collections::BTreeSet<_> = terminals.into_iter().collect();
    let bytes =
        serde_json::to_vec(&(layout, zoom, ids)).map_err(|_| crate::Error::InvalidSession)?;
    Ok(Sha256::digest(bytes).into())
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
