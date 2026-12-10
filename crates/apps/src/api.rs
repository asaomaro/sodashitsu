//! Strict current HTTP values. A parsed request is never an admission token.
use crate::{Error, ExtensionKey, Id, OperationName, Result, Selector, limits, types::*};
use serde::Serialize;
use serde_json::{Map, Value};
use sodashitsu_domain::{AppPerspective, ViewPlacement, ViewTarget};
use sodashitsu_protocol::json as native;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct SourceRevision(u64);
impl SourceRevision {
    pub fn new(value: u64) -> Result<Self> {
        if (1..=limits::SOURCE_REVISION_MAX).contains(&value) {
            Ok(Self(value))
        } else {
            Err(Error::Invalid)
        }
    }
    pub fn get(self) -> u64 {
        self.0
    }
}
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Selection {
    extension_key: ExtensionKey,
    run_id: Id,
    digest: String,
}
impl Selection {
    fn from_value(value: Value) -> Result<Self> {
        let mut map = object(value)?;
        keys(&map, &["extension_key", "run_id", "digest"])?;
        let extension_key = ExtensionKey::parse(&text(map.remove("extension_key"))?)?;
        let run_id = take_id(&mut map, "run_id")?;
        let digest = text(map.remove("digest"))?;
        if digest.len() != 64
            || !digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(Error::Invalid);
        }
        Ok(Self {
            extension_key,
            run_id,
            digest,
        })
    }
    pub fn extension_key(&self) -> &ExtensionKey {
        &self.extension_key
    }
    pub fn run_id(&self) -> Id {
        self.run_id
    }
    pub fn digest(&self) -> &str {
        &self.digest
    }
}
impl fmt::Debug for Selection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Selection")
            .field("run_id", &self.run_id)
            .field("key", &self.extension_key)
            .finish_non_exhaustive()
    }
}
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConfigChange {
    CreateBuiltin {
        workspace_id: Id,
        label: String,
    },
    AddBuiltinView {
        tab_id: Id,
        pane_id: Id,
        view_id: String,
        placement: ViewPlacement,
    },
    MoveBuiltinView {
        instance_id: Id,
        placement: ViewPlacement,
    },
    Create {
        workspace_id: Id,
        label: String,
        selection: Selection,
    },
    SetPerspective {
        tab_id: Id,
        perspective: AppPerspective,
    },
    AddView {
        tab_id: Id,
        pane_id: Id,
        view_id: String,
        target: ViewTarget,
        placement: ViewPlacement,
        selection: Selection,
    },
    RemoveView {
        instance_id: Id,
    },
    MoveView {
        instance_id: Id,
        placement: ViewPlacement,
        selection: Selection,
    },
    SetProject {
        workspace_id: Id,
        project_dir: Option<String>,
    },
    ClosePane {
        pane_id: Id,
    },
    CloseTab {
        tab_id: Id,
    },
}
impl ConfigChange {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::CreateBuiltin { .. } => "create_builtin",
            Self::AddBuiltinView { .. } => "add_builtin_view",
            Self::MoveBuiltinView { .. } => "move_builtin_view",
            Self::Create { .. } => "create",
            Self::SetPerspective { .. } => "set_perspective",
            Self::AddView { .. } => "add_view",
            Self::RemoveView { .. } => "remove_view",
            Self::MoveView { .. } => "move_view",
            Self::SetProject { .. } => "set_project",
            Self::ClosePane { .. } => "close_pane",
            Self::CloseTab { .. } => "close_tab",
        }
    }
}
impl fmt::Debug for ConfigChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ConfigChange").field(&self.kind()).finish()
    }
}
/// No unchecked Deserialize constructor.
/// ```compile_fail
/// let _: sodashitsu_apps::ConfigRequest = serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct ConfigRequest {
    operation_id: Id,
    expected_revision: SourceRevision,
    change: ConfigChange,
}
impl ConfigRequest {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(
            native::parse(bytes, budget(limits::CONFIG_BYTES, 8, 512))
                .map_err(crate::json_error)?,
        )
    }
    pub fn from_value(value: Value) -> Result<Self> {
        bounded(&value, budget(limits::CONFIG_BYTES, 8, 512))?;
        let mut map = object(value)?;
        keys(&map, &["operation_id", "expected_revision", "change"])?;
        let operation_id = take_id(&mut map, "operation_id")?;
        let expected_revision = SourceRevision::new(
            map.remove("expected_revision")
                .and_then(|v| v.as_u64())
                .ok_or(Error::Invalid)?,
        )?;
        let mut c = object(map.remove("change").ok_or(Error::Invalid)?)?;
        let kind = text(c.remove("kind"))?;
        let change = match kind.as_str() {
            "create_builtin" => {
                keys(&c, &["workspace_id", "label"])?;
                let label = text(c.remove("label"))?;
                if label.len() > sodashitsu_domain::MAX_TEXT_BYTES || label.contains('\0') {
                    return Err(Error::Invalid);
                }
                ConfigChange::CreateBuiltin {
                    workspace_id: take_id(&mut c, "workspace_id")?,
                    label,
                }
            }
            "add_builtin_view" => {
                keys(&c, &["tab_id", "pane_id", "view_id", "placement"])?;
                let view_id = text(c.remove("view_id"))?;
                if !matches!(
                    view_id.as_str(),
                    "files" | "file" | "git-graph" | "git-diff"
                ) {
                    return Err(Error::Invalid);
                }
                ConfigChange::AddBuiltinView {
                    tab_id: take_id(&mut c, "tab_id")?,
                    pane_id: take_id(&mut c, "pane_id")?,
                    view_id,
                    placement: placement(&mut c)?,
                }
            }
            "move_builtin_view" => {
                keys(&c, &["instance_id", "placement"])?;
                ConfigChange::MoveBuiltinView {
                    instance_id: take_id(&mut c, "instance_id")?,
                    placement: placement(&mut c)?,
                }
            }
            "create" => {
                keys(&c, &["workspace_id", "label", "selection"])?;
                let label = text(c.remove("label"))?;
                if label.len() > sodashitsu_domain::MAX_TEXT_BYTES || label.contains('\0') {
                    return Err(Error::Invalid);
                }
                ConfigChange::Create {
                    workspace_id: take_id(&mut c, "workspace_id")?,
                    label,
                    selection: Selection::from_value(c.remove("selection").ok_or(Error::Invalid)?)?,
                }
            }
            "set_perspective" => {
                keys(&c, &["tab_id", "perspective"])?;
                ConfigChange::SetPerspective {
                    tab_id: take_id(&mut c, "tab_id")?,
                    perspective: serde_json::from_value(
                        c.remove("perspective").ok_or(Error::Invalid)?,
                    )
                    .map_err(|_| Error::Invalid)?,
                }
            }
            "add_view" => {
                keys(
                    &c,
                    &[
                        "tab_id",
                        "pane_id",
                        "view_id",
                        "target",
                        "placement",
                        "selection",
                    ],
                )?;
                let view_id = text(c.remove("view_id"))?;
                if !(1..=64).contains(&view_id.len())
                    || !view_id
                        .bytes()
                        .next()
                        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                    || !view_id
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
                {
                    return Err(Error::Invalid);
                }
                ConfigChange::AddView {
                    tab_id: take_id(&mut c, "tab_id")?,
                    pane_id: take_id(&mut c, "pane_id")?,
                    view_id,
                    target: serde_json::from_value(c.remove("target").ok_or(Error::Invalid)?)
                        .map_err(|_| Error::Invalid)?,
                    placement: placement(&mut c)?,
                    selection: Selection::from_value(c.remove("selection").ok_or(Error::Invalid)?)?,
                }
            }
            "remove_view" => {
                keys(&c, &["instance_id"])?;
                ConfigChange::RemoveView {
                    instance_id: take_id(&mut c, "instance_id")?,
                }
            }
            "move_view" => {
                keys(&c, &["instance_id", "placement", "selection"])?;
                ConfigChange::MoveView {
                    instance_id: take_id(&mut c, "instance_id")?,
                    placement: placement(&mut c)?,
                    selection: Selection::from_value(c.remove("selection").ok_or(Error::Invalid)?)?,
                }
            }
            "set_project" => {
                keys(&c, &["workspace_id", "project_dir"])?;
                let workspace_id = take_id(&mut c, "workspace_id")?;
                let project_dir = match c.remove("project_dir") {
                    Some(Value::Null) => None,
                    Some(Value::String(p)) => {
                        if p.len() > sodashitsu_domain::MAX_PROJECT_BYTES {
                            return Err(Error::Limit);
                        }
                        if p.chars().any(char::is_control)
                            || !std::path::Path::new(&p).is_absolute()
                        {
                            return Err(Error::Invalid);
                        }
                        Some(p)
                    }
                    _ => return Err(Error::Invalid),
                };
                ConfigChange::SetProject {
                    workspace_id,
                    project_dir,
                }
            }
            "close_pane" => {
                keys(&c, &["pane_id"])?;
                ConfigChange::ClosePane {
                    pane_id: take_id(&mut c, "pane_id")?,
                }
            }
            "close_tab" => {
                keys(&c, &["tab_id"])?;
                ConfigChange::CloseTab {
                    tab_id: take_id(&mut c, "tab_id")?,
                }
            }
            _ => return Err(Error::Invalid),
        };
        Ok(Self {
            operation_id,
            expected_revision,
            change,
        })
    }
    pub fn operation_id(&self) -> Id {
        self.operation_id
    }
    pub fn expected_revision(&self) -> SourceRevision {
        self.expected_revision
    }
    pub fn change(&self) -> &ConfigChange {
        &self.change
    }
}
impl fmt::Debug for ConfigRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfigRequest")
            .field("operation_id", &self.operation_id)
            .field("revision", &self.expected_revision)
            .field("change", &self.change)
            .finish()
    }
}
fn take_id(map: &mut Map<String, Value>, key: &str) -> Result<Id> {
    Id::parse(&text(map.remove(key))?)
}
fn placement(map: &mut Map<String, Value>) -> Result<ViewPlacement> {
    serde_json::from_value(map.remove("placement").ok_or(Error::Invalid)?)
        .map_err(|_| Error::Invalid)
}
/// Immutable user intent. Target resolution and permission remain runtime work.
/// ```compile_fail
/// let _: sodashitsu_apps::CallRequest = serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone, PartialEq, Serialize)]
pub struct CallRequest {
    call_id: Id,
    extension_key: ExtensionKey,
    target: Selector,
    operation: OperationName,
    params: Value,
}
impl CallRequest {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(
            native::parse(
                bytes,
                budget(
                    limits::API_CALL_BYTES,
                    limits::API_CALL_DEPTH,
                    limits::API_CALL_NODES,
                ),
            )
            .map_err(crate::json_error)?,
        )
    }
    pub fn from_value(value: Value) -> Result<Self> {
        bounded(
            &value,
            budget(
                limits::API_CALL_BYTES,
                limits::API_CALL_DEPTH,
                limits::API_CALL_NODES,
            ),
        )?;
        let mut map = object(value)?;
        keys(
            &map,
            &["call_id", "extension_key", "target", "operation", "params"],
        )?;
        let call_id = take_id(&mut map, "call_id")?;
        let extension_key = ExtensionKey::parse(&text(map.remove("extension_key"))?)?;
        let target = Selector::from_value(map.remove("target").ok_or(Error::Invalid)?)?;
        let operation = OperationName::parse(&text(map.remove("operation"))?)?;
        let params = map
            .remove("params")
            .filter(Value::is_object)
            .ok_or(Error::Invalid)?;
        bounded(
            &params,
            budget(
                limits::PARAMS_BYTES,
                limits::PARAMS_DEPTH,
                limits::PARAMS_NODES,
            ),
        )?;
        Ok(Self {
            call_id,
            extension_key,
            target,
            operation,
            params,
        })
    }
    pub fn extension_key(&self) -> &ExtensionKey {
        &self.extension_key
    }
    pub fn call_id(&self) -> Id {
        self.call_id
    }
    pub fn target(&self) -> &Selector {
        &self.target
    }
    pub fn operation(&self) -> &OperationName {
        &self.operation
    }
    pub fn params(&self) -> &Value {
        &self.params
    }
}
impl fmt::Debug for CallRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CallRequest")
            .field("call_id", &self.call_id)
            .field("operation", &self.operation)
            .finish_non_exhaustive()
    }
}

/// Exact JSON carried as an outer string, so consumers need not coerce author
/// integers through a JavaScript Number. Not executable schema or HTML.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct JsonText(String);
impl JsonText {
    pub fn result(value: &Value) -> Result<Self> {
        Self::encode(
            value,
            limits::RESULT_BYTES,
            limits::RESULT_DEPTH,
            limits::RESULT_NODES,
        )
    }
    pub fn schema(value: &Value) -> Result<Self> {
        if !value.is_object() {
            return Err(Error::Invalid);
        }
        Self::encode(
            value,
            limits::SCHEMA_BYTES,
            limits::REGISTER_DEPTH,
            limits::REGISTER_NODES,
        )
    }
    fn encode(value: &Value, bytes: usize, depth: usize, nodes: usize) -> Result<Self> {
        bounded(value, budget(bytes, depth, nodes))?;
        Ok(Self(
            serde_json::to_string(value).map_err(|_| Error::Invalid)?,
        ))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl fmt::Debug for JsonText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JsonText")
            .field("bytes", &self.0.len())
            .finish()
    }
}
#[derive(Clone, Serialize)]
pub struct PublicOperation {
    name: OperationName,
    description: String,
    input_schema_json: JsonText,
}
impl PublicOperation {
    pub fn from_definition(definition: &crate::Definition) -> Result<Self> {
        Ok(Self {
            name: definition.name().clone(),
            description: definition.description().to_owned(),
            input_schema_json: JsonText::schema(definition.input_schema())?,
        })
    }
    pub fn name(&self) -> &OperationName {
        &self.name
    }
    pub fn description(&self) -> &str {
        &self.description
    }
    pub fn input_schema_json(&self) -> &JsonText {
        &self.input_schema_json
    }
}
impl fmt::Debug for PublicOperation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PublicOperation")
            .field("name", &self.name)
            .field("schema", &self.input_schema_json)
            .finish_non_exhaustive()
    }
}
