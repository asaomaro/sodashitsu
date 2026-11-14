//! Trusted service adapters. Async side effects must re-enter Authority guards
//! immediately before mutation. Guarded closures must not call the controller or
//! synchronously publish callbacks that re-enter it; defer such notifications.
use super::{
    model::{Authority, RunId},
    reconcile::Desired,
};
use crate::{
    config::{Allow, Scope, Unresponsive},
    request::Request,
};
use sodashitsu_protocol::{
    json_values::{self, Limits, NormalizedJson},
    raw_json::{Kind, RawJson, Utf16String, parse_raw},
};
use std::{fmt, future::Future, pin::Pin};

pub type HandlerResult = Result<Option<NormalizedJson>, BusinessError>;
pub type HandlerFuture<'a> = Pin<Box<dyn Future<Output = HandlerResult> + Send + 'a>>;
pub struct BusinessError {
    pub code: Utf16String,
    pub message: Utf16String,
}
impl fmt::Debug for BusinessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BusinessError")
            .field("code_units", &self.code.units().len())
            .field("message_units", &self.message.units().len())
            .finish_non_exhaustive()
    }
}
impl BusinessError {
    pub fn new(code: &str, message: &str) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
    pub fn internal() -> Self {
        Self::new("internal", "internal error")
    }
    pub fn unsupported(method: &Utf16String) -> Self {
        let text = method.to_string_strict().ok().filter(|s| {
            s.len() <= 64
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        });
        Self::new(
            "unsupported",
            &text.map_or_else(
                || "この操作は使えません".into(),
                |s| format!("この操作は使えません: {s}"),
            ),
        )
    }
}
#[derive(Clone, Debug)]
pub struct RunContext {
    pub authority: Authority,
    pub id: String,
    pub scope: Scope,
    pub root: Option<String>,
    pub allow: Vec<Allow>,
    pub on_unresponsive: Unresponsive,
    pub tag: String,
}
impl RunContext {
    pub(super) fn new(d: &Desired, authority: Authority) -> Self {
        let tag = format!("ext:{}:{}", d.key, authority.run_id().as_str());
        Self {
            authority,
            id: d.entry.entry().id.clone(),
            scope: d.scope,
            root: d.root.clone(),
            allow: d.entry.entry().allow.clone(),
            on_unresponsive: d.entry.entry().on_unresponsive,
            tag,
        }
    }
}
pub struct Features {
    pub methods: Vec<String>,
    pub events: Vec<String>,
    pub display: NormalizedJson,
}
impl fmt::Debug for Features {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Features")
            .field("methods", &self.methods.len())
            .field("events", &self.events.len())
            .finish_non_exhaustive()
    }
}
pub trait Ports: Send + Sync + 'static {
    fn features(&self, context: &RunContext) -> Result<Features, BusinessError>;
    fn handle<'a>(&'a self, context: &'a RunContext, request: &'a Request<'a>)
    -> HandlerFuture<'a>;
    fn stopped(&self, _context: &RunContext) {}
    fn is_screen(&self, _client: &str) -> bool {
        false
    }
    fn owned_panes(&self, _context: &RunContext) -> Vec<String> {
        Vec::new()
    }
    fn close_owned(&self, _context: &RunContext, _pane: &str) {}
}
pub struct NoServices {
    epoch: RunId,
}
impl NoServices {
    pub fn new() -> Result<Self, super::model::ModelError> {
        Ok(Self {
            epoch: RunId::new()?,
        })
    }
}
/// Wire constants only. No display service or renderer is enabled by this port.
pub const DISPLAY_LIMITS: &str = r#"{"contentBytes":2097152,"titleChars":80,"panelsPerPane":4,"bandsPerPane":2,"total":64,"serverBytes":33554432,"panelSize":{"min":160,"max":800,"default":320},"bandSize":{"min":24,"max":96,"default":32},"setPerSec":10,"setBytesBurst":8388608,"setBytesPerSec":2097152,"sendBytes":65536,"actionDataBytes":8192,"waitersPerPane":4,"eventQueue":64,"waitMaxMs":60000,"requestLineBytes":4194304}"#;
pub const EXT_LIMITS: &str = r#"{"lineBytes":4194304,"requestsPerSec":50,"inputBytesPerSec":2097152,"outQueueLines":512,"displays":16,"displayBytes":8388608}"#;
impl Ports for NoServices {
    fn features(&self, _: &RunContext) -> Result<Features, BusinessError> {
        let display = format!(
            r#"{{"features":[],"scriptEnabled":false,"limits":{},"renderers":{{"panel":0,"band":0,"actions":0,"scriptHtml":0,"collapse":0,"dock":0,"float":0}},"epoch":{}}}"#,
            DISPLAY_LIMITS,
            quote(self.epoch.as_str())
        );
        Ok(Features {
            methods: vec!["ext.features".into(), "ext.panes".into()],
            events: [
                "ext.hello",
                "ext.result",
                "ext.error",
                "ext.dropped",
                "ext.panes",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            display: json_values::normalize_text(&display, Limits::outbound())
                .map_err(|_| BusinessError::internal())?,
        })
    }
    fn handle<'a>(&'a self, _: &'a RunContext, request: &'a Request<'a>) -> HandlerFuture<'a> {
        Box::pin(async move { Err(BusinessError::unsupported(request.method())) })
    }
}
fn field<'a>(raw: RawJson<'a>, name: &str) -> Option<RawJson<'a>> {
    let mut result = None;
    raw.visit_object_fields(|k, v| {
        if k.string_matches(name) {
            result = Some(v);
        }
    })
    .ok()?;
    result
}
fn quote(s: &str) -> String {
    Utf16String::from(s).to_json_string()
}
fn strings(xs: &[String]) -> String {
    format!(
        "[{}]",
        xs.iter().map(|s| quote(s)).collect::<Vec<_>>().join(",")
    )
}
impl Features {
    pub fn validate(&self) -> Result<(), BusinessError> {
        if self.methods.len() > 64
            || self.events.len() > 8
            || self.display.as_str().len() > 64 * 1024
        {
            return Err(BusinessError::internal());
        }
        for s in self.methods.iter().chain(&self.events) {
            if s.is_empty()
                || s.encode_utf16().count() > 64
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
            {
                return Err(BusinessError::internal());
            }
        }
        if !self.methods.iter().any(|s| s == "ext.features")
            || !self.methods.iter().any(|s| s == "ext.panes")
        {
            return Err(BusinessError::internal());
        }
        let d = parse_raw(self.display.as_str()).map_err(|_| BusinessError::internal())?;
        if d.kind() != Kind::Object
            || field(d, "features").is_none_or(|v| v.kind() != Kind::Array)
            || field(d, "limits").is_none_or(|v| v.kind() != Kind::Object)
            || field(d, "scriptEnabled").is_none_or(|v| v.kind() != Kind::Bool)
        {
            return Err(BusinessError::internal());
        }
        Ok(())
    }
    pub(super) fn hello(&self, context: &RunContext) -> Result<NormalizedJson, BusinessError> {
        self.validate()?;
        let raw = parse_raw(self.display.as_str()).map_err(|_| BusinessError::internal())?;
        let display = format!(
            r#"{{"features":{},"scriptEnabled":{},"limits":{}}}"#,
            field(raw, "features").unwrap().as_str(),
            field(raw, "scriptEnabled").unwrap().as_str(),
            field(raw, "limits").unwrap().as_str()
        );
        let root = context
            .root
            .as_ref()
            .map_or(String::new(), |s| format!(",\"root\":{}", quote(s)));
        let scope = if context.scope == Scope::User {
            "user"
        } else {
            "project"
        };
        let allow: Vec<_> = context
            .allow
            .iter()
            .map(|a| a.as_str().to_owned())
            .collect();
        let text = format!(
            r#"{{"type":"ext.hello","v":1,"runId":{},"extension":{{"id":{},"scope":{}{}}},"allow":{},"onUnresponsive":{},"methods":{},"events":{},"display":{},"limits":{}}}"#,
            quote(context.authority.run_id().as_str()),
            quote(&context.id),
            quote(scope),
            root,
            strings(&allow),
            quote(context.on_unresponsive.as_str()),
            strings(&self.methods),
            strings(&self.events),
            display,
            EXT_LIMITS
        );
        json_values::normalize_text(&text, Limits::outbound())
            .map_err(|_| BusinessError::internal())
    }
    pub(super) fn result(&self) -> Result<NormalizedJson, BusinessError> {
        self.validate()?;
        let text = format!(
            r#"{{"methods":{},"events":{},"display":{},"limits":{}}}"#,
            strings(&self.methods),
            strings(&self.events),
            self.display.as_str(),
            EXT_LIMITS
        );
        json_values::normalize_text(&text, Limits::outbound())
            .map_err(|_| BusinessError::internal())
    }
    pub(super) fn supports(&self, method: &Utf16String) -> bool {
        self.methods.iter().any(|s| method.matches(s))
    }
}

/// Domain callbacks supply normalized wire data. Posting never acquires the
/// authority fence; scope is checked by the receiving pump before transfer.
pub struct OwnedEvent {
    pub(super) pane: String,
    pub(super) reason: Option<String>,
    pub(super) text: String,
}
impl OwnedEvent {
    pub fn from_json(value: NormalizedJson) -> Result<Self, BusinessError> {
        if value.as_str().len() > 64 * 1024 {
            return Err(BusinessError::internal());
        }
        let raw = parse_raw(value.as_str()).map_err(|_| BusinessError::internal())?;
        let pane = field(raw, "paneId")
            .and_then(|r| r.string_utf16(36).ok())
            .and_then(|s| s.to_string_strict().ok())
            .filter(|s| super::model::is_uuid(s))
            .ok_or_else(BusinessError::internal)?;
        let kind = field(raw, "type").ok_or_else(BusinessError::internal)?;
        let reason = if kind.string_matches("display.action") {
            None
        } else if kind.string_matches("display.closed") {
            Some(
                field(raw, "reason")
                    .and_then(|r| r.string_utf16(64).ok())
                    .and_then(|s| s.to_string_strict().ok())
                    .ok_or_else(BusinessError::internal)?,
            )
        } else {
            return Err(BusinessError::internal());
        };
        let text = if reason.is_some() {
            let name = field(raw, "name")
                .filter(|v| v.string_utf16(32).is_ok())
                .ok_or_else(BusinessError::internal)?;
            let at = field(raw, "at")
                .filter(|v| v.string_utf16(40).is_ok())
                .ok_or_else(BusinessError::internal)?;
            // Only the closed notification's public identity survives its
            // special out-of-scope delivery permission; never carry extra data.
            let text = format!(
                r#"{{"type":"display.closed","paneId":{},"name":{},"reason":{},"at":{}}}"#,
                quote(&pane),
                name.as_str(),
                field(raw, "reason").unwrap().as_str(),
                at.as_str()
            );
            json_values::normalize_text(&text, Limits::outbound())
                .map_err(|_| BusinessError::internal())?
                .into_string()
        } else {
            value.into_string()
        };
        Ok(Self { pane, reason, text })
    }
}
