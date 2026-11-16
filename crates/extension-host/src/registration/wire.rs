use super::{Allow, Entry, Execution, MainView, Unresponsive, View};
use serde::{Deserialize, Serialize};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Document {
    pub schema_version: u32,
    pub extensions: Vec<EntryData>,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EntryData {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<super::PackageRef>,
    pub execution: Execution,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default = "enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub allow: Vec<Allow>,
    #[serde(default)]
    pub main_view: Option<MainView>,
    #[serde(default)]
    pub views: Vec<View>,
    #[serde(default)]
    pub on_unresponsive: Unresponsive,
    #[serde(default)]
    pub cwd: Option<String>,
}
fn enabled() -> bool {
    true
}
#[derive(Serialize)]
pub(super) struct DocumentRef<'a> {
    pub schema_version: u32,
    pub extensions: &'a [Entry],
}
