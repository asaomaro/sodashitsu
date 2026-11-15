//! Trusted adapters must re-enter Authority immediately before side effects.
//! Guarded closures must not synchronously publish re-entrant callbacks.
use super::{
    model::{Authority, RunId},
    reconcile::Desired,
};
use crate::{
    config::{Allow, Scope, Unresponsive},
    request::Request,
};
use serde_json::{Value, json};
use sodashitsu_protocol::json::{self as native, Limits, MAX_NODES};
use std::{fmt, future::Future, pin::Pin};
pub type HandlerResult = Result<Option<Value>, BusinessError>;
pub type HandlerFuture<'a> = Pin<Box<dyn Future<Output = HandlerResult> + Send + 'a>>;
pub struct BusinessError {
    pub code: String,
    pub message: String,
}
impl fmt::Debug for BusinessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BusinessError")
            .field("code_bytes", &self.code.len())
            .field("message_bytes", &self.message.len())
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
    pub fn unsupported(method: &str) -> Self {
        let message = if method.len() <= 64
            && method
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        {
            format!("この操作は使えません: {method}")
        } else {
            "この操作は使えません".into()
        };
        Self::new("unsupported", &message)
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
    pub display: Value,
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
    fn handle<'a>(&'a self, context: &'a RunContext, request: &'a Request) -> HandlerFuture<'a>;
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
/// Describes limits, without enabling any renderer or display service.
pub const DISPLAY_LIMITS: &str = r#"{"contentBytes":2097152,"titleChars":80,"panelsPerPane":4,"bandsPerPane":2,"total":64,"serverBytes":33554432,"panelSize":{"min":160,"max":800,"default":320},"bandSize":{"min":24,"max":96,"default":32},"setPerSec":10,"setBytesBurst":8388608,"setBytesPerSec":2097152,"sendBytes":65536,"actionDataBytes":8192,"waitersPerPane":4,"eventQueue":64,"waitMaxMs":60000,"requestLineBytes":4194304}"#;
pub const EXT_LIMITS: &str = r#"{"lineBytes":4194304,"requestsPerSec":50,"inputBytesPerSec":2097152,"outQueueLines":512,"displays":16,"displayBytes":8388608}"#;
fn ext_limits() -> Result<Value, BusinessError> {
    native::parse(EXT_LIMITS.as_bytes(), Limits::default()).map_err(|_| BusinessError::internal())
}
impl Ports for NoServices {
    fn features(&self, _: &RunContext) -> Result<Features, BusinessError> {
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
            display: json!({"features":[],"scriptEnabled":false,"limits":native::parse(DISPLAY_LIMITS.as_bytes(),Limits::default()).map_err(|_|BusinessError::internal())?,"renderers":{"panel":0,"band":0,"actions":0,"scriptHtml":0,"collapse":0,"dock":0,"float":0},"epoch":self.epoch.as_str()}),
        })
    }
    fn handle<'a>(&'a self, _: &'a RunContext, request: &'a Request) -> HandlerFuture<'a> {
        Box::pin(async move { Err(BusinessError::unsupported(request.method())) })
    }
}
impl Features {
    pub fn validate(&self) -> Result<(), BusinessError> {
        if self.methods.len() > 64 || self.events.len() > 8 {
            return Err(BusinessError::internal());
        }
        for name in self.methods.iter().chain(&self.events) {
            if name.is_empty()
                || name.len() > 64
                || !name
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
        native::encode(
            &self.display,
            Limits {
                output_bytes: 64 * 1024,
                max_depth: 46,
                max_nodes: MAX_NODES - 256,
                ..Limits::default()
            },
        )
        .map_err(|_| BusinessError::internal())?;
        if !self.display.is_object()
            || self.display.get("features").is_none_or(|v| !v.is_array())
            || self.display.get("limits").is_none_or(|v| !v.is_object())
            || self
                .display
                .get("scriptEnabled")
                .is_none_or(|v| !v.is_boolean())
        {
            return Err(BusinessError::internal());
        }
        Ok(())
    }
    pub(super) fn hello(&self, context: &RunContext) -> Result<Value, BusinessError> {
        self.validate()?;
        let mut extension =
            json!({"id":context.id,"scope":if context.scope==Scope::User{"user"}else{"project"}});
        if let Some(root) = &context.root {
            extension
                .as_object_mut()
                .expect("extension object")
                .insert("root".into(), Value::String(root.clone()));
        }
        Ok(
            json!({"type":"ext.hello","v":1,"runId":context.authority.run_id().as_str(),"extension":extension,"allow":context.allow.iter().map(|a|a.as_str()).collect::<Vec<_>>(),"onUnresponsive":context.on_unresponsive.as_str(),"methods":self.methods,"events":self.events,"display":{"features":self.display["features"],"scriptEnabled":self.display["scriptEnabled"],"limits":self.display["limits"]},"limits":ext_limits()?}),
        )
    }
    pub(super) fn result(&self) -> Result<Value, BusinessError> {
        self.validate()?;
        Ok(
            json!({"methods":self.methods,"events":self.events,"display":self.display,"limits":ext_limits()?}),
        )
    }
    pub(super) fn supports(&self, method: &str) -> bool {
        self.methods.iter().any(|s| s == method)
    }
}
/// Trusted callbacks supply Value data; the receiving pump rechecks scope.
pub struct OwnedEvent {
    pub(super) pane: String,
    pub(super) reason: Option<String>,
    pub(super) text: String,
}
fn bounded_text(value: Option<&Value>, chars: usize) -> Option<&str> {
    value
        .and_then(Value::as_str)
        .filter(|s| s.len() <= chars * 4 && s.chars().count() <= chars)
}
impl OwnedEvent {
    pub fn from_value(value: Value) -> Result<Self, BusinessError> {
        let limits = Limits {
            output_bytes: 64 * 1024,
            ..Limits::default()
        };
        let encoded = native::encode(&value, limits).map_err(|_| BusinessError::internal())?;
        let pane = value
            .get("paneId")
            .and_then(Value::as_str)
            .filter(|s| super::model::is_uuid(s))
            .ok_or_else(BusinessError::internal)?
            .to_owned();
        let reason = match value.get("type").and_then(Value::as_str) {
            Some("display.action") => None,
            Some("display.closed") => Some(
                bounded_text(value.get("reason"), 64)
                    .ok_or_else(BusinessError::internal)?
                    .to_owned(),
            ),
            _ => return Err(BusinessError::internal()),
        };
        let text = if let Some(reason) = &reason {
            let name = bounded_text(value.get("name"), 32).ok_or_else(BusinessError::internal)?;
            let at = bounded_text(value.get("at"), 40).ok_or_else(BusinessError::internal)?;
            // Out-of-scope closed delivery may never carry unrelated payload.
            native::encode(
                &json!({"type":"display.closed","paneId":pane,"name":name,"reason":reason,"at":at}),
                limits,
            )
            .map_err(|_| BusinessError::internal())?
        } else {
            encoded
        };
        Ok(Self { pane, reason, text })
    }
}
