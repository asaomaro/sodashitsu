//! Strict extension configuration. A ValidatedEntry proves only schema validity,
//! never project approval or permission to spawn. The host must recheck those.
pub(crate) mod fields;
mod schema;
pub mod unicode;
pub use crate::launch::Scope;
use sodashitsu_protocol::raw_json::Utf16String;
use std::fmt;
pub const FILE_BYTES: usize = 65_536;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathFlavor {
    Posix,
    Windows,
}
impl PathFlavor {
    pub fn is_absolute(self, path: &Utf16String) -> bool {
        let s = path.units();
        let slash = |u: u16| u == 47 || u == 92;
        match self {
            Self::Posix => s.first() == Some(&47),
            Self::Windows => {
                s.first().is_some_and(|&u| slash(u))
                    || (s.len() >= 3
                        && s[0] <= 127
                        && (s[0] as u8).is_ascii_alphabetic()
                        && s[1] == 58
                        && slash(s[2]))
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Allow {
    ScriptHtml,
    AgentStart,
    DesktopAgent,
}
impl Allow {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ScriptHtml => "script-html",
            Self::AgentStart => "agent-start",
            Self::DesktopAgent => "desktop-agent",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unresponsive {
    Pass,
    Block,
}
impl Unresponsive {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Block => "block",
        }
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct TabView {
    pub title: Utf16String,
    pub display: String,
    pub mobile_display: Option<String>,
    pub terminal_display: Option<String>,
    pub requires_project: Option<bool>,
}
#[derive(Clone, PartialEq, Eq)]
pub struct ViewDefinition {
    pub id: String,
    pub assistant: Option<bool>,
    pub title: Utf16String,
    pub placements: Vec<&'static str>,
    pub requires_project: Option<bool>,
    pub terminal: Option<&'static str>,
    pub targets: Option<Vec<&'static str>>,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub command: Utf16String,
    pub description: Option<Utf16String>,
    pub enabled: bool,
    pub allow: Vec<Allow>,
    pub tab_view: Option<TabView>,
    pub views: Option<Vec<ViewDefinition>>,
    pub on_unresponsive: Unresponsive,
    pub cwd: Option<Utf16String>,
}
impl fmt::Debug for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Entry")
            .field("id", &self.id)
            .field("enabled", &self.enabled)
            .field("allow", &self.allow)
            .finish_non_exhaustive()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedEntry(Entry);
impl ValidatedEntry {
    pub fn entry(&self) -> &Entry {
        &self.0
    }
    pub fn into_entry(self) -> Entry {
        self.0
    }
}
#[derive(Default, Debug)]
pub struct ConfigLoad {
    pub entries: Vec<ValidatedEntry>,
    pub problem: Option<String>,
    pub warning: Option<String>,
}
impl ConfigLoad {
    pub(crate) fn rejected(problem: impl fmt::Display) -> Self {
        Self {
            problem: Some(format!("extensions.json: {problem}")),
            ..Self::default()
        }
    }
}
pub fn parse_extensions_json(text: &str, flavor: PathFlavor, scope: Scope) -> ConfigLoad {
    if text.len() > FILE_BYTES {
        return ConfigLoad::rejected(format!("大きすぎます（{FILE_BYTES} バイトまで）"));
    }
    schema::parse(text, flavor, scope)
}
