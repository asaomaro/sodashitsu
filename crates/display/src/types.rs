use crate::{Error, Result, limits};
use serde::{Serialize, Serializer};
use serde_json::{Map, Value};
use sodashitsu_protocol::json::{self as native, Limits};
use std::{collections::BTreeMap, fmt, io::Write, sync::Arc};
use uuid::Uuid;

/// Canonical non-nil identity. Unchecked serde construction is unavailable.
/// ```
/// let id = sodashitsu_display::Id::parse("11111111-1111-4111-8111-111111111111").unwrap();
/// assert_eq!(id.to_string().len(), 36);
/// ```
/// ```compile_fail
/// let _: sodashitsu_display::Id = serde_json::from_str("\"00000000-0000-0000-0000-000000000000\"").unwrap();
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Id(Uuid);
impl Id {
    pub fn new() -> Result<Self> {
        Self::from_uuid(sodashitsu_domain::new_id().map_err(|_| Error::Entropy)?)
    }
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() != 36 {
            return Err(Error::Invalid);
        }
        let value = Uuid::parse_str(text).map_err(|_| Error::Invalid)?;
        if value.to_string() != text {
            return Err(Error::Invalid);
        }
        Self::from_uuid(value)
    }
    pub fn from_uuid(value: Uuid) -> Result<Self> {
        if value.is_nil() {
            Err(Error::Invalid)
        } else {
            Ok(Self(value))
        }
    }
    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}
impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct Name(String);
impl Name {
    pub fn parse(text: &str) -> Result<Self> {
        if text.is_empty()
            || text.len() > limits::NAME_BYTES
            || !text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        {
            return Err(Error::Invalid);
        }
        Ok(Self(text.into()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
fn forbidden_label(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Title(String);
impl Title {
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() > limits::TITLE_SCALARS * 4 {
            return Err(Error::Limit);
        }
        if text.chars().any(forbidden_label) {
            return Err(Error::Invalid);
        }
        if text.chars().count() > limits::TITLE_SCALARS {
            return Err(Error::Limit);
        }
        Ok(Self(text.into()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl fmt::Debug for Title {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Title")
            .field("bytes", &self.0.len())
            .finish()
    }
}
#[derive(Clone)]
pub struct Content(Arc<str>);
impl Content {
    pub fn new(text: &str) -> Result<Self> {
        if text.len() > limits::CONTENT_BYTES {
            return Err(Error::Limit);
        }
        Ok(Self(text.into()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn bytes(&self) -> usize {
        self.0.len()
    }
}
impl fmt::Debug for Content {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Content")
            .field("bytes", &self.bytes())
            .finish()
    }
}
impl Serialize for Content {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Panel,
    Band,
}
impl Kind {
    pub(crate) fn parse(text: &str) -> Result<Self> {
        match text {
            "panel" => Ok(Self::Panel),
            "band" => Ok(Self::Band),
            _ => Err(Error::Invalid),
        }
    }
    pub fn size(self, value: Option<u64>) -> Result<u16> {
        let (min, max, default) = match self {
            Self::Panel => (160, 800, 320),
            Self::Band => (24, 96, 32),
        };
        let size = value.unwrap_or(default);
        if !(min..=max).contains(&size) {
            return Err(Error::Invalid);
        }
        Ok(size as u16)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Dock {
    Right,
    Left,
    Top,
    Bottom,
    Float,
}
impl Dock {
    pub(crate) fn parse(text: &str) -> Result<Self> {
        match text {
            "right" => Ok(Self::Right),
            "left" => Ok(Self::Left),
            "top" => Ok(Self::Top),
            "bottom" => Ok(Self::Bottom),
            "float" => Ok(Self::Float),
            _ => Err(Error::Invalid),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Top,
    Bottom,
}
impl Edge {
    pub(crate) fn parse(text: &str) -> Result<Self> {
        match text {
            "top" => Ok(Self::Top),
            "bottom" => Ok(Self::Bottom),
            _ => Err(Error::Invalid),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Format {
    Text,
    Markdown,
    Html,
    ScriptHtml,
}
impl Format {
    pub(crate) fn parse(text: &str) -> Result<Self> {
        match text {
            "text" => Ok(Self::Text),
            "markdown" => Ok(Self::Markdown),
            "html" => Ok(Self::Html),
            "script-html" => Ok(Self::ScriptHtml),
            _ => Err(Error::Invalid),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Target {
    pane_id: Id,
    id: Id,
    version: Id,
}
impl Target {
    pub fn new(pane_id: Id, id: Id, version: Id) -> Self {
        Self {
            pane_id,
            id,
            version,
        }
    }
    pub fn pane(self) -> Id {
        self.pane_id
    }
    pub fn id(self) -> Id {
        self.id
    }
    pub fn version(self) -> Id {
        self.version
    }
    pub fn from_value(value: &Value) -> Result<Self> {
        let fields = object(
            value,
            &["pane_id", "id", "version"],
            &["pane_id", "id", "version"],
        )?;
        Ok(Self::new(
            id(fields, "pane_id")?,
            id(fields, "id")?,
            id(fields, "version")?,
        ))
    }
}
pub(crate) fn object<'a>(
    value: &'a Value,
    allowed: &[&str],
    required: &[&str],
) -> Result<&'a Map<String, Value>> {
    let fields = value.as_object().ok_or(Error::Invalid)?;
    if fields.len() > allowed.len()
        || fields.keys().any(|k| !allowed.contains(&k.as_str()))
        || required.iter().any(|k| !fields.contains_key(*k))
    {
        return Err(Error::Invalid);
    }
    Ok(fields)
}
pub(crate) fn text<'a>(fields: &'a Map<String, Value>, key: &str) -> Result<&'a str> {
    fields
        .get(key)
        .and_then(Value::as_str)
        .ok_or(Error::Invalid)
}
pub(crate) fn id(fields: &Map<String, Value>, key: &str) -> Result<Id> {
    Id::parse(text(fields, key)?)
}
pub(crate) fn unsigned(fields: &Map<String, Value>, key: &str) -> Result<Option<u64>> {
    fields
        .get(key)
        .map(|v| v.as_u64().ok_or(Error::Invalid))
        .transpose()
}
pub(crate) fn boolean(fields: &Map<String, Value>, key: &str, default: bool) -> Result<bool> {
    fields
        .get(key)
        .map(|v| v.as_bool().ok_or(Error::Invalid))
        .unwrap_or(Ok(default))
}
/// Check structure and encoded bytes without allocating an encoded copy.
pub(crate) fn bounded(value: &Value, maximum: usize, depth: usize, nodes: usize) -> Result<usize> {
    native::validate(
        value,
        Limits {
            input_bytes: maximum,
            output_bytes: maximum,
            max_depth: depth,
            max_nodes: nodes,
        },
    )
    .map_err(crate::json_error)?;
    struct Count {
        bytes: usize,
        maximum: usize,
    }
    impl Write for Count {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            if data.len() > self.maximum - self.bytes {
                return Err(std::io::Error::other("display budget"));
            }
            self.bytes += data.len();
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count { bytes: 0, maximum };
    serde_json::to_writer(&mut count, value).map_err(|_| Error::Limit)?;
    Ok(count.bytes)
}
#[derive(Clone)]
pub struct Data {
    value: Value,
    bytes: usize,
}
impl Data {
    pub fn from_value(value: &Value) -> Result<Self> {
        let bytes = bounded(
            value,
            limits::SEND_BYTES,
            limits::DATA_DEPTH,
            limits::DATA_NODES,
        )?;
        Ok(Self {
            value: value.clone(),
            bytes,
        })
    }
    pub fn value(&self) -> &Value {
        &self.value
    }
    pub fn bytes(&self) -> usize {
        self.bytes
    }
    pub fn to_json(&self) -> Result<String> {
        native::encode(
            &self.value,
            Limits {
                input_bytes: limits::SEND_BYTES,
                output_bytes: limits::SEND_BYTES,
                max_depth: limits::DATA_DEPTH,
                max_nodes: limits::DATA_NODES,
            },
        )
        .map_err(crate::json_error)
    }
}
impl fmt::Debug for Data {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Data").field("bytes", &self.bytes).finish()
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct ActionName(String);
impl ActionName {
    pub fn parse(text: &str) -> Result<Self> {
        if text.is_empty()
            || text.len() > limits::ACTION_NAME_BYTES
            || !text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        {
            return Err(Error::Invalid);
        }
        Ok(Self(text.into()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
#[derive(Clone, Serialize)]
pub struct Action {
    action: ActionName,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<BTreeMap<String, String>>,
}
impl Action {
    pub fn from_value(value: &Value) -> Result<Self> {
        let fields = object(value, &["action", "data"], &["action"])?;
        let action = ActionName::parse(text(fields, "action")?)?;
        let data = fields
            .get("data")
            .map(|data| {
                let entries = data.as_object().ok_or(Error::Invalid)?;
                if entries.len() > limits::ACTION_FIELDS {
                    return Err(Error::Limit);
                }
                for (key, value) in entries {
                    if key.is_empty()
                        || key.len() > limits::ACTION_KEY_SCALARS * 4
                        || key.chars().count() > limits::ACTION_KEY_SCALARS
                        || !value.is_string()
                    {
                        return Err(Error::Invalid);
                    }
                }
                bounded(
                    data,
                    limits::ACTION_BYTES,
                    limits::DATA_DEPTH,
                    limits::DATA_NODES,
                )?;
                Ok(entries
                    .iter()
                    .map(|(k, v)| (k.clone(), v.as_str().expect("validated string").into()))
                    .collect())
            })
            .transpose()?;
        Ok(Self { action, data })
    }
    pub fn name(&self) -> &ActionName {
        &self.action
    }
    pub fn data(&self) -> Option<&BTreeMap<String, String>> {
        self.data.as_ref()
    }
}
impl fmt::Debug for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Action")
            .field("name", &self.action)
            .field("fields", &self.data.as_ref().map(BTreeMap::len))
            .finish()
    }
}
