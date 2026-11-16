//! Directional byte limits and current host envelopes. No IO or authorization.
use crate::{Error, ErrorKind, Result, ServiceError};
use serde_json::{Map, Value, json};
use sodashitsu_protocol::json::{self as native, Limits};
use std::fmt;
use uuid::Uuid;
pub const READ_BYTES: usize = 8 * 1024 * 1024 - 1;
pub const WRITE_BYTES: usize = 4 * 1024 * 1024;
pub const CHUNK_BYTES: usize = 8192;

fn protocol() -> Error {
    Error::new(ErrorKind::Protocol)
}
fn mapped(error: native::Error) -> Error {
    Error::new(match error {
        native::Error::InputLimit
        | native::Error::OutputLimit
        | native::Error::DepthLimit
        | native::Error::NodeLimit
        | native::Error::Allocation => ErrorKind::ObservationLimit,
        _ => ErrorKind::Protocol,
    })
}
fn object(value: Value) -> Result<Map<String, Value>> {
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(protocol()),
    }
}
fn keys(map: &Map<String, Value>, required: &[&str], optional: &[&str]) -> Result<()> {
    if required.iter().any(|name| !map.contains_key(*name))
        || map
            .keys()
            .any(|name| !required.contains(&name.as_str()) && !optional.contains(&name.as_str()))
    {
        return Err(protocol());
    }
    Ok(())
}
fn string(value: Option<Value>) -> Result<String> {
    match value {
        Some(Value::String(text)) => Ok(text),
        _ => Err(protocol()),
    }
}
fn identifier(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.:-".contains(&byte))
}
fn extension_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_-".contains(&byte))
}
fn uuid(value: Option<Value>) -> Result<Uuid> {
    let text = string(value)?;
    let id = Uuid::parse_str(&text).map_err(|_| protocol())?;
    if id.is_nil() || id.to_string() != text {
        return Err(protocol());
    }
    Ok(id)
}
fn names(value: Option<Value>, maximum: usize) -> Result<Vec<String>> {
    let Some(Value::Array(values)) = value else {
        return Err(protocol());
    };
    if values.len() > maximum {
        return Err(protocol());
    }
    values
        .into_iter()
        .map(|value| {
            let text = string(Some(value))?;
            if !identifier(&text) {
                return Err(protocol());
            }
            Ok(text)
        })
        .collect()
}

#[derive(Clone)]
pub enum Extension {
    User { id: String },
    Project { id: String, root: String },
}
impl Extension {
    pub fn id(&self) -> &str {
        match self {
            Self::User { id } | Self::Project { id, .. } => id,
        }
    }
    pub fn root(&self) -> Option<&str> {
        match self {
            Self::User { .. } => None,
            Self::Project { root, .. } => Some(root),
        }
    }
}
impl fmt::Debug for Extension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Extension([redacted])")
    }
}
#[derive(Clone)]
pub struct Hello {
    run_id: Uuid,
    extension: Extension,
    allow: Vec<String>,
    on_unresponsive: String,
    methods: Vec<String>,
    events: Vec<String>,
    display: Value,
    limits: Value,
}
impl Hello {
    pub fn run_id(&self) -> Uuid {
        self.run_id
    }
    pub fn extension(&self) -> &Extension {
        &self.extension
    }
    pub fn allow(&self) -> &[String] {
        &self.allow
    }
    pub fn on_unresponsive(&self) -> &str {
        &self.on_unresponsive
    }
    pub fn methods(&self) -> &[String] {
        &self.methods
    }
    pub fn events(&self) -> &[String] {
        &self.events
    }
    pub fn display(&self) -> &Value {
        &self.display
    }
    pub fn limits(&self) -> &Value {
        &self.limits
    }
    pub fn supports(&self, method: &str) -> bool {
        self.methods.iter().any(|name| name == method)
    }
    pub fn advertises(&self, event: &str) -> bool {
        self.events.iter().any(|name| name == event)
    }
}
impl fmt::Debug for Hello {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Hello([redacted])")
    }
}
pub struct Reply {
    id: Uuid,
    result: Result<Option<Value>>,
}
impl Reply {
    pub fn id(&self) -> Uuid {
        self.id
    }
    pub fn into_result(self) -> Result<Option<Value>> {
        self.result
    }
}
impl fmt::Debug for Reply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Reply([redacted])")
    }
}
pub struct Event {
    kind: String,
    value: Value,
}
impl Event {
    pub fn kind(&self) -> &str {
        &self.kind
    }
    pub fn value(&self) -> &Value {
        &self.value
    }
    /// A current value DTO, never a permission grant.
    pub fn app_call(&self) -> Result<Option<crate::AppCall>> {
        if self.kind != "app.call" {
            return Ok(None);
        }
        crate::AppCall::from_value(self.value.clone())
            .map(Some)
            .map_err(|_| protocol())
    }
    pub fn into_value(self) -> Value {
        self.value
    }
}
impl fmt::Debug for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Event([redacted])")
    }
}
#[derive(Debug)]
pub enum Message {
    Hello(Hello),
    Reply(Reply),
    Event(Event),
}

fn hello(mut map: Map<String, Value>) -> Result<Hello> {
    keys(
        &map,
        &[
            "v",
            "runId",
            "extension",
            "allow",
            "onUnresponsive",
            "methods",
            "events",
            "display",
            "limits",
        ],
        &[],
    )?;
    if map.remove("v") != Some(json!(1)) {
        return Err(protocol());
    }
    let run_id = uuid(map.remove("runId"))?;
    let mut ext = object(map.remove("extension").ok_or_else(protocol)?)?;
    let scope = string(ext.remove("scope"))?;
    keys(
        &ext,
        &["id"],
        if scope == "project" { &["root"] } else { &[] },
    )?;
    let id = string(ext.remove("id"))?;
    if !extension_id(&id) {
        return Err(protocol());
    }
    let extension = match scope.as_str() {
        "user" => Extension::User { id },
        "project" => {
            let root = string(ext.remove("root"))?;
            if root.is_empty() || root.len() > 4096 || root.chars().any(char::is_control) {
                return Err(protocol());
            }
            Extension::Project { id, root }
        }
        _ => return Err(protocol()),
    };
    let allow = names(map.remove("allow"), 3)?;
    if allow
        .iter()
        .any(|name| !["script-html", "agent-start", "desktop-agent"].contains(&name.as_str()))
        || allow
            .iter()
            .enumerate()
            .any(|(i, name)| allow[..i].contains(name))
    {
        return Err(protocol());
    }
    let on_unresponsive = string(map.remove("onUnresponsive"))?;
    if !["pass", "block"].contains(&on_unresponsive.as_str()) {
        return Err(protocol());
    }
    let methods = names(map.remove("methods"), 64)?;
    if !methods.iter().any(|name| name == "ext.features")
        || !methods.iter().any(|name| name == "ext.panes")
    {
        return Err(protocol());
    }
    let events = names(map.remove("events"), 8)?;
    let display = map.remove("display").ok_or_else(protocol)?;
    let data = display.as_object().ok_or_else(protocol)?;
    keys(data, &["features", "scriptEnabled", "limits"], &[])?;
    if !data["features"].is_array()
        || !data["scriptEnabled"].is_boolean()
        || !data["limits"].is_object()
    {
        return Err(protocol());
    }
    let limits = map.remove("limits").ok_or_else(protocol)?;
    let data = limits.as_object().ok_or_else(protocol)?;
    keys(
        data,
        &[
            "lineBytes",
            "requestsPerSec",
            "inputBytesPerSec",
            "outQueueLines",
            "displays",
            "displayBytes",
        ],
        &[],
    )?;
    if data
        .values()
        .any(|value| value.as_u64().is_none_or(|number| number == 0))
    {
        return Err(protocol());
    }
    Ok(Hello {
        run_id,
        extension,
        allow,
        on_unresponsive,
        methods,
        events,
        display,
        limits,
    })
}
fn reply(mut map: Map<String, Value>) -> Result<Reply> {
    let success = map
        .get("ok")
        .and_then(Value::as_bool)
        .ok_or_else(protocol)?;
    keys(
        &map,
        if success {
            &["id", "ok"]
        } else {
            &["id", "ok", "error"]
        },
        if success { &["result"] } else { &[] },
    )?;
    let id = uuid(map.remove("id"))?;
    let result = if success {
        Ok(map.remove("result"))
    } else {
        let mut error = object(map.remove("error").ok_or_else(protocol)?)?;
        keys(&error, &["code", "message"], &[])?;
        Err(Error::business(ServiceError {
            code: string(error.remove("code"))?,
            message: string(error.remove("message"))?,
        }))
    };
    Ok(Reply { id, result })
}
fn display_event(kind: &str, map: &Map<String, Value>) -> Result<()> {
    if kind == "display.closed" {
        keys(
            map,
            &["paneId", "displayId", "version", "name", "reason", "at"],
            &[],
        )?;
        if !matches!(
            map["reason"].as_str(),
            Some(
                "closed"
                    | "dismissed"
                    | "ttl"
                    | "pane_closed"
                    | "out_of_scope"
                    | "run_stopped"
                    | "script_disabled"
                    | "render_failed"
                    | "navigated"
                    | "unresponsive"
                    | "focus_steal"
            )
        ) {
            return Err(protocol());
        }
    } else {
        keys(
            map,
            &[
                "paneId",
                "displayId",
                "version",
                "operationId",
                "name",
                "action",
                "at",
            ],
            &["data"],
        )?;
        uuid(map.get("operationId").cloned())?;
        if map["action"].as_str().is_none_or(|name| !identifier(name)) {
            return Err(protocol());
        }
        if let Some(data) = map.get("data") {
            let fields = data.as_object().ok_or_else(protocol)?;
            if fields.len() > 64
                || fields.iter().any(|(key, value)| {
                    key.is_empty()
                        || key.len() > 256
                        || key.chars().count() > 64
                        || value.as_str().is_none_or(|text| text.len() > 8192)
                })
                || serde_json::to_vec(data).map_err(|_| protocol())?.len() > 8192
            {
                return Err(protocol());
            }
        }
    }
    for key in ["paneId", "displayId", "version"] {
        uuid(map.get(key).cloned())?;
    }
    let name = map["name"].as_str().ok_or_else(protocol)?;
    let at = map["at"].as_str().ok_or_else(protocol)?;
    if name.is_empty()
        || name.len() > 32
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
        || at.is_empty()
        || at.len() > 40
        || at.chars().any(char::is_control)
    {
        return Err(protocol());
    }
    Ok(())
}

/// Decode one already-delimited host line. Advertisement checks belong to Session.
pub fn decode(line: &[u8]) -> Result<Message> {
    let value = native::parse(
        line,
        Limits {
            input_bytes: READ_BYTES,
            ..Limits::default()
        },
    )
    .map_err(mapped)?;
    let mut map = object(value)?;
    let kind = string(map.remove("type"))?;
    match kind.as_str() {
        "ext.hello" => return hello(map).map(Message::Hello),
        "ext.result" => return reply(map).map(Message::Reply),
        "ext.panes" => {
            keys(&map, &["panes"], &[])?;
            if !map["panes"].is_array() {
                return Err(protocol());
            }
        }
        "ext.dropped" => {
            keys(&map, &["count"], &[])?;
            if map["count"].as_u64().is_none_or(|number| number == 0) {
                return Err(protocol());
            }
        }
        "ext.error" => {
            keys(&map, &["code", "message"], &[])?;
            if !map["code"].is_string() || !map["message"].is_string() {
                return Err(protocol());
            }
        }
        "display.action" | "display.closed" => display_event(&kind, &map)?,
        "app.call" => {
            if line.len() > sodashitsu_apps::limits::CALL_BYTES {
                return Err(Error::new(ErrorKind::ObservationLimit));
            }
            let mut value = map.clone();
            value.insert("type".into(), Value::String(kind.clone()));
            crate::AppCall::from_value(Value::Object(value)).map_err(|error| {
                Error::new(if error == sodashitsu_apps::Error::Limit {
                    ErrorKind::ObservationLimit
                } else {
                    ErrorKind::Protocol
                })
            })?;
        }
        _ if !identifier(&kind) => return Err(protocol()),
        _ => {}
    }
    map.insert("type".into(), Value::String(kind.clone()));
    Ok(Message::Event(Event {
        kind,
        value: Value::Object(map),
    }))
}

/// One immutable request with a fresh correlation ID, generated by the SDK.
pub struct RequestLine {
    id: Uuid,
    text: String,
}
impl RequestLine {
    pub fn new(method: &str, params: Option<Value>) -> Result<Self> {
        if method.is_empty()
            || method.len() > 256
            || method.chars().count() > 64
            || params.as_ref().is_some_and(|value| !value.is_object())
        {
            return Err(Error::new(ErrorKind::InvalidInput));
        }
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|_| Error::new(ErrorKind::Internal))?;
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        let id = Uuid::from_bytes(bytes);
        let mut value = json!({"id":id.to_string(),"method":method});
        if let Some(params) = params {
            value
                .as_object_mut()
                .expect("object")
                .insert("params".into(), params);
        }
        let text = native::encode(
            &value,
            Limits {
                output_bytes: WRITE_BYTES,
                ..Limits::default()
            },
        )
        .map_err(mapped)?;
        Ok(Self { id, text })
    }
    pub fn id(&self) -> Uuid {
        self.id
    }
    pub fn as_str(&self) -> &str {
        &self.text
    }
    pub fn into_string(self) -> String {
        self.text
    }
}
impl fmt::Debug for RequestLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RequestLine")
            .field("bytes", &self.text.len())
            .finish()
    }
}

/// A bounded chunk consumer; call with at most CHUNK_BYTES, never a whole stream.
#[derive(Default)]
pub struct Framer {
    tail: Vec<u8>,
    failed: bool,
}
impl Framer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn held_bytes(&self) -> usize {
        self.tail.len()
    }
    pub fn feed(&mut self, chunk: &[u8]) -> Result<Vec<String>> {
        if self.failed {
            return Err(protocol());
        }
        let result = self.feed_inner(chunk);
        if result.is_err() {
            self.failed = true;
            self.tail.clear();
            self.tail.shrink_to_fit();
        }
        result
    }
    fn feed_inner(&mut self, chunk: &[u8]) -> Result<Vec<String>> {
        if chunk.len() > CHUNK_BYTES {
            return Err(Error::new(ErrorKind::ObservationLimit));
        }
        let mut lines = Vec::new();
        for part in chunk.split_inclusive(|byte| *byte == b'\n') {
            let complete = part.last() == Some(&b'\n');
            let data = if complete {
                &part[..part.len() - 1]
            } else {
                part
            };
            let total = self.tail.len().saturating_add(data.len());
            let cr = data.last().or_else(|| self.tail.last()) == Some(&b'\r');
            if total > READ_BYTES + usize::from(cr) {
                return Err(Error::new(ErrorKind::ObservationLimit));
            }
            self.tail.extend_from_slice(data);
            if complete {
                let mut data = std::mem::take(&mut self.tail);
                if data.last() == Some(&b'\r') {
                    data.pop();
                }
                if data.iter().all(|byte| matches!(byte, b' ' | b'\t' | b'\r')) {
                    continue;
                }
                lines.push(String::from_utf8(data).map_err(|_| protocol())?);
            }
        }
        Ok(lines)
    }
    pub fn finish(&mut self) -> Result<()> {
        if self.failed {
            return Err(protocol());
        }
        if self.tail.is_empty() {
            return Ok(());
        }
        self.failed = true;
        self.tail.clear();
        self.tail.shrink_to_fit();
        Err(Error::new(ErrorKind::Truncated))
    }
}
impl fmt::Debug for Framer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Framer")
            .field("held_bytes", &self.tail.len())
            .field("failed", &self.failed)
            .finish()
    }
}
