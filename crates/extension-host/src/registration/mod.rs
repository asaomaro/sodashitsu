//! Native registration values. Parsing grants no permission to load or execute.
mod edit;
mod package;
mod wire;
pub use crate::launch::Scope;
pub use edit::{EditError, RegistrationEdit, RegistrationEditKind};
pub use package::PackageRef;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use sodashitsu_protocol::json::{self as native, Limits};
use std::{collections::BTreeSet, fmt, path::Path};
pub const FILE_BYTES: usize = 64 * 1024;
pub const ENTRIES_MAX: usize = 16;
pub const VIEWS_MAX: usize = 16;
pub const ARGS_MAX: usize = 64;
pub const ARG_BYTES: usize = 8192;
pub const ARGS_BYTES: usize = 32768;
pub const PATH_BYTES: usize = 4096;
fn limits() -> Limits {
    Limits {
        input_bytes: FILE_BYTES,
        output_bytes: FILE_BYTES,
        max_depth: 8,
        max_nodes: 4096,
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidJson,
    Shape,
    Version,
    Limit,
    Value,
    Scope,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidJson => "invalid registration JSON",
            Self::Shape => "invalid registration shape",
            Self::Version => "unsupported registration schema",
            Self::Limit => "registration exceeds resource limits",
            Self::Value => "invalid registration value",
            Self::Scope => "registration is not allowed in this scope",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
fn json_error(e: native::Error) -> Error {
    match e {
        native::Error::InputLimit
        | native::Error::OutputLimit
        | native::Error::DepthLimit
        | native::Error::NodeLimit
        | native::Error::Allocation => Error::Limit,
        _ => Error::InvalidJson,
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Execution {
    Native {
        program: String,
        #[serde(default)]
        args: Vec<String>,
    },
    Javascript {
        script: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        node: Option<String>,
    },
}
impl Execution {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Native { .. } => "native",
            Self::Javascript { .. } => "javascript",
        }
    }
    fn validate(&self) -> Result<()> {
        let args = match self {
            Self::Native { program, args } => {
                path(program)?;
                args
            }
            Self::Javascript { script, args, node } => {
                path(script)?;
                if let Some(node) = node {
                    path(node)?;
                }
                args
            }
        };
        if args.len() > ARGS_MAX {
            return Err(Error::Limit);
        }
        let mut total = 0usize;
        for arg in args {
            if arg.len() > ARG_BYTES {
                return Err(Error::Limit);
            }
            if arg.contains('\0') {
                return Err(Error::Value);
            }
            total += arg.len();
            if total > ARGS_BYTES {
                return Err(Error::Limit);
            }
        }
        Ok(())
    }
}
impl fmt::Debug for Execution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let args = match self {
            Self::Native { args, .. } | Self::Javascript { args, .. } => args.len(),
        };
        f.debug_struct("Execution")
            .field("kind", &self.kind())
            .field("args", &args)
            .finish_non_exhaustive()
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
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
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unresponsive {
    #[default]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Placement {
    Right,
    Left,
    Top,
    Bottom,
    Float,
    BandTop,
    BandBottom,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Tab,
    Pane,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TerminalFormat {
    Text,
    Markdown,
    Html,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MainView {
    pub title: String,
    pub display: String,
    #[serde(default)]
    pub mobile_display: Option<String>,
    #[serde(default)]
    pub terminal_display: Option<String>,
    #[serde(default)]
    pub requires_project: bool,
}
impl fmt::Debug for MainView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MainView")
            .field("title_bytes", &self.title.len())
            .finish_non_exhaustive()
    }
}
fn targets() -> Vec<Target> {
    vec![Target::Tab, Target::Pane]
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub id: String,
    pub title: String,
    pub placements: Vec<Placement>,
    #[serde(default = "targets")]
    pub targets: Vec<Target>,
    #[serde(default)]
    pub assistant: bool,
    #[serde(default)]
    pub requires_project: bool,
    #[serde(default)]
    pub terminal: Option<TerminalFormat>,
}
impl fmt::Debug for View {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("View")
            .field("title_bytes", &self.title.len())
            .field("placements", &self.placements.len())
            .field("targets", &self.targets.len())
            .finish_non_exhaustive()
    }
}
/// Current author-supplied extension identifier; distinct from entity UUIDs.
pub fn identifier(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
}
fn display(text: &str) -> bool {
    (1..=32).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
fn text(value: &str, min: usize, max: usize) -> Result<()> {
    if value.len() > max * 4 || value.chars().count() > max {
        return Err(Error::Limit);
    }
    if value.chars().count() < min || value.chars().any(char::is_control) {
        return Err(Error::Value);
    }
    Ok(())
}
fn path(value: &str) -> Result<()> {
    if value.len() > PATH_BYTES {
        return Err(Error::Limit);
    }
    if value.is_empty() || value.chars().any(char::is_control) || !Path::new(value).is_absolute() {
        return Err(Error::Value);
    }
    Ok(())
}
fn unique<T: Ord>(values: &[T], max: usize) -> Result<()> {
    if values.is_empty() || values.len() > max {
        return Err(Error::Limit);
    }
    if values.iter().collect::<BTreeSet<_>>().len() != values.len() {
        return Err(Error::Value);
    }
    Ok(())
}
/// Validated, immutable registration. Deserialize is intentionally not implemented.
///
/// ```compile_fail
/// use sodashitsu_extension_host::registration::Entry;
/// let _: Entry = serde_json::from_str("{}").unwrap();
/// ```
///
/// ```compile_fail
/// use sodashitsu_extension_host::registration::{Entry, Execution, Scope};
/// let entry = Entry::parse(b"{}", Scope::User).unwrap();
/// if let Execution::Native { program, .. } = entry.execution() { program.clear(); }
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    data: wire::EntryData,
    scope: Scope,
}
impl Entry {
    fn finish(mut data: wire::EntryData, scope: Scope) -> Result<Self> {
        if let Some(package) = &data.package {
            package.validate()?;
        }
        if !identifier(&data.id) {
            return Err(Error::Value);
        }
        data.execution.validate()?;
        if let Some(description) = &data.description {
            text(description, 0, 200)?;
        }
        if let Some(cwd) = &data.cwd {
            if scope == Scope::Project {
                return Err(Error::Scope);
            }
            path(cwd)?;
        }
        if data.allow.len() > 3 {
            return Err(Error::Limit);
        }
        if data.allow.iter().collect::<BTreeSet<_>>().len() != data.allow.len() {
            return Err(Error::Value);
        }
        data.allow.sort_by_key(|a| a.as_str());
        if let Some(view) = &data.main_view {
            text(&view.title, 1, 80)?;
            if !display(&view.display)
                || view.mobile_display.as_deref().is_some_and(|s| !display(s))
                || view
                    .terminal_display
                    .as_deref()
                    .is_some_and(|s| !display(s))
            {
                return Err(Error::Value);
            }
        }
        if data.views.len() > VIEWS_MAX {
            return Err(Error::Limit);
        }
        let mut ids = BTreeSet::new();
        for view in &data.views {
            if !identifier(&view.id) || !ids.insert(&view.id) {
                return Err(Error::Value);
            }
            text(&view.title, 1, 80)?;
            unique(&view.placements, 7)?;
            unique(&view.targets, 2)?;
        }
        let entry = Self { data, scope };
        entry.to_json()?;
        Ok(entry)
    }
    pub fn parse(bytes: &[u8], scope: Scope) -> Result<Self> {
        let value = native::parse(bytes, limits()).map_err(json_error)?;
        Self::from_value(value, scope)
    }
    pub fn from_value(value: Value, scope: Scope) -> Result<Self> {
        native::encode(&value, limits()).map_err(json_error)?;
        let data = serde_json::from_value(value).map_err(|_| Error::Shape)?;
        Self::finish(data, scope)
    }
    pub fn id(&self) -> &str {
        &self.data.id
    }
    pub fn execution(&self) -> &Execution {
        &self.data.execution
    }
    pub fn description(&self) -> Option<&str> {
        self.data.description.as_deref()
    }
    pub fn enabled(&self) -> bool {
        self.data.enabled
    }
    pub fn allow(&self) -> &[Allow] {
        &self.data.allow
    }
    pub fn main_view(&self) -> Option<&MainView> {
        self.data.main_view.as_ref()
    }
    pub fn views(&self) -> &[View] {
        &self.data.views
    }
    pub fn on_unresponsive(&self) -> Unresponsive {
        self.data.on_unresponsive
    }
    pub fn cwd(&self) -> Option<&str> {
        self.data.cwd.as_deref()
    }
    pub fn scope(&self) -> Scope {
        self.scope
    }
    pub fn to_value(&self) -> Value {
        serde_json::to_value(&self.data).expect("registration serialization")
    }
    pub fn to_json(&self) -> Result<String> {
        native::encode(&self.to_value(), limits()).map_err(json_error)
    }
}
impl Serialize for Entry {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        self.data.serialize(serializer)
    }
}
impl fmt::Debug for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Entry")
            .field("kind", &self.data.execution.kind())
            .field("views", &self.data.views.len())
            .finish_non_exhaustive()
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct Document {
    entries: Vec<Entry>,
}
impl Document {
    pub fn parse(bytes: &[u8], scope: Scope) -> Result<Self> {
        let value = native::parse(bytes, limits()).map_err(json_error)?;
        let wire: wire::Document = serde_json::from_value(value).map_err(|_| Error::Shape)?;
        if wire.schema_version != 1 {
            return Err(Error::Version);
        }
        if wire.extensions.len() > ENTRIES_MAX {
            return Err(Error::Limit);
        }
        let mut ids = BTreeSet::new();
        let mut entries = Vec::with_capacity(wire.extensions.len());
        for data in wire.extensions {
            if !ids.insert(data.id.clone()) {
                return Err(Error::Value);
            }
            entries.push(Entry::finish(data, scope)?);
        }
        let document = Self { entries };
        document.to_json()?;
        Ok(document)
    }
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
    pub fn to_value(&self) -> Value {
        serde_json::to_value(wire::DocumentRef {
            schema_version: 1,
            extensions: &self.entries,
        })
        .expect("registration document serialization")
    }
    pub fn to_json(&self) -> Result<String> {
        native::encode(&self.to_value(), limits()).map_err(json_error)
    }
}
impl Serialize for Document {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        wire::DocumentRef {
            schema_version: 1,
            extensions: &self.entries,
        }
        .serialize(serializer)
    }
}
impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegistrationDocument")
            .field("entries", &self.entries.len())
            .finish()
    }
}
