//! Trusted adapters must re-enter Authority immediately before side effects.
//! Guarded closures must not synchronously publish re-entrant callbacks.
use super::{
    model::{Authority, RunId},
    reconcile::Desired,
};
use crate::{
    registration::{Allow, MainView, Scope, Unresponsive, View},
    request::Request,
    trust::Digest,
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
    app_declarations: AppDeclarations,
}
/// Read-only declarations captured from the registration actually admitted.
/// They do not grant permission; callers must still enter the live Authority.
#[derive(Clone)]
pub struct AppDeclarations {
    key: String,
    digest: Digest,
    main_view: Option<MainView>,
    views: Vec<View>,
}
impl AppDeclarations {
    pub fn key(&self) -> &str {
        &self.key
    }
    pub fn digest(&self) -> Digest {
        self.digest
    }
    pub fn main_view(&self) -> Option<&MainView> {
        self.main_view.as_ref()
    }
    pub fn views(&self) -> &[View] {
        &self.views
    }
}
impl fmt::Debug for AppDeclarations {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppDeclarations")
            .field("key_bytes", &self.key.len())
            .field("has_main", &self.main_view.is_some())
            .field("views", &self.views.len())
            .finish_non_exhaustive()
    }
}
impl RunContext {
    pub(super) fn new(d: &Desired, authority: Authority) -> Self {
        let tag = format!("ext:{}:{}", d.key, authority.run_id().as_str());
        Self {
            authority,
            id: d.entry.id().to_owned(),
            scope: d.scope,
            root: d.root.clone(),
            allow: d.entry.allow().to_vec(),
            on_unresponsive: d.entry.on_unresponsive(),
            tag,
            app_declarations: AppDeclarations {
                key: d.key.clone(),
                digest: d.digest,
                main_view: d.entry.main_view().cloned(),
                views: d.entry.views().to_vec(),
            },
        }
    }
    pub fn app_declarations(&self) -> &AppDeclarations {
        &self.app_declarations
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionDelivery {
    Accepted,
    Full,
    Stale,
    Closed,
}
pub trait Ports: Send + Sync + 'static {
    fn features(&self, context: &RunContext) -> Result<Features, BusinessError>;
    fn handle<'a>(&'a self, context: &'a RunContext, request: &'a Request) -> HandlerFuture<'a>;
    /// pumpがRegistry guardを保持して呼ぶ。providerは現在document/Modelを照合し、
    /// 同じlock内でsendを一回だけ呼ぶ。未実装providerは配送しない。
    fn send_owned_action(
        &self,
        _context: &RunContext,
        _target: sodashitsu_display::Target,
        _send: &mut dyn FnMut() -> ActionDelivery,
    ) -> ActionDelivery {
        ActionDelivery::Stale
    }
    /// Registry guard is held. The provider must check its current document,
    /// instance, operation version and deadline before calling send (at most once).
    fn send_owned_app_call(
        &self,
        _context: &RunContext,
        _call_id: sodashitsu_apps::Id,
        _target: &sodashitsu_apps::CallTarget,
        _send: &mut dyn FnMut() -> ActionDelivery,
    ) -> ActionDelivery {
        ActionDelivery::Stale
    }
    /// Called outside Registry guards only when this queued call was not sent.
    /// Match the complete immutable identity before finishing any pending record.
    fn app_call_not_sent(
        &self,
        _context: &RunContext,
        _call_id: sodashitsu_apps::Id,
        _target: &sodashitsu_apps::CallTarget,
    ) {
    }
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
            display: json!({"features":[],"scriptEnabled":false,"limits":sodashitsu_display::limits::wire(),"renderers":{"panel":0,"band":0,"actions":0,"scriptHtml":0,"collapse":0},"epoch":self.epoch.as_str()}),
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
/// 信頼するproviderが作った現在event。pumpは受付後もscopeとtargetを再検査する。
pub struct OwnedEvent {
    pub(super) kind: OwnedKind,
    pub(super) text: String,
}
pub(super) enum OwnedKind {
    Display {
        pane: String,
        target: sodashitsu_display::Target,
        reason: Option<String>,
    },
    AppCall {
        call_id: sodashitsu_apps::Id,
        target: sodashitsu_apps::CallTarget,
    },
}
impl OwnedEvent {
    pub fn from_app_call(call: sodashitsu_apps::AppCall) -> Result<Self, BusinessError> {
        let text = call.encode().map_err(|_| BusinessError::internal())?;
        Ok(Self {
            kind: OwnedKind::AppCall {
                call_id: call.call_id(),
                target: call.target().clone(),
            },
            text,
        })
    }
    pub fn from_value(value: Value) -> Result<Self, BusinessError> {
        use sodashitsu_display::{Action, Id, Name, Target};
        let invalid = BusinessError::internal;
        native::encode(
            &value,
            Limits {
                output_bytes: 64 * 1024,
                ..Limits::default()
            },
        )
        .map_err(|_| invalid())?;
        let object = value.as_object().ok_or_else(invalid)?;
        let text = |key: &str| object.get(key).and_then(Value::as_str).ok_or_else(invalid);
        let kind = text("type")?;
        let allowed: &[&str] = match kind {
            "display.action" => &[
                "type",
                "paneId",
                "displayId",
                "version",
                "name",
                "operationId",
                "action",
                "data",
                "at",
            ],
            "display.closed" => &[
                "type",
                "paneId",
                "displayId",
                "version",
                "name",
                "reason",
                "at",
            ],
            _ => return Err(invalid()),
        };
        if object.keys().any(|key| !allowed.contains(&key.as_str())) {
            return Err(invalid());
        }
        let pane = Id::parse(text("paneId")?).map_err(|_| invalid())?;
        let id = Id::parse(text("displayId")?).map_err(|_| invalid())?;
        let version = Id::parse(text("version")?).map_err(|_| invalid())?;
        let target = Target::new(pane, id, version);
        let name = Name::parse(text("name")?).map_err(|_| invalid())?;
        let at = text("at")?;
        if at.is_empty() || at.len() > 40 || at.chars().any(char::is_control) {
            return Err(invalid());
        }
        let mut current =
            json!({"type":kind,"paneId":pane,"displayId":id,"version":version,"name":name,"at":at});
        let reason = if kind == "display.closed" {
            let reason = text("reason")?;
            if !matches!(
                reason,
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
            ) {
                return Err(invalid());
            }
            current["reason"] = json!(reason);
            Some(reason.to_owned())
        } else {
            let operation = Id::parse(text("operationId")?).map_err(|_| invalid())?;
            let mut fields = json!({"action":object.get("action").ok_or_else(invalid)?});
            if let Some(data) = object.get("data") {
                fields["data"] = data.clone();
            }
            let action = Action::from_value(&fields).map_err(|_| invalid())?;
            current["operationId"] = json!(operation);
            current["action"] = json!(action.name());
            if let Some(data) = action.data() {
                current["data"] = json!(data);
            }
            None
        };
        let text = native::encode(
            &current,
            Limits {
                output_bytes: 64 * 1024,
                ..Limits::default()
            },
        )
        .map_err(|_| invalid())?;
        Ok(Self {
            kind: OwnedKind::Display {
                pane: pane.to_string(),
                target,
                reason,
            },
            text,
        })
    }
}

#[cfg(test)]
mod event_tests {
    use super::*;
    fn action() -> Value {
        json!({"type":"display.action","paneId":"11111111-1111-4111-8111-111111111111","displayId":"22222222-2222-4222-8222-222222222222","version":"33333333-3333-4333-8333-333333333333","operationId":"44444444-4444-4444-8444-444444444444","name":"status","action":"go","at":"2026-11-16T00:00:00.000Z"})
    }
    #[test]
    fn owned_action_requires_current_ids_operation_and_strict_shape() {
        let value = action();
        let event = OwnedEvent::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&event.text).unwrap(), value);
        for key in [
            "displayId",
            "version",
            "operationId",
            "name",
            "action",
            "at",
        ] {
            let mut wrong = value.clone();
            wrong.as_object_mut().unwrap().remove(key);
            assert!(OwnedEvent::from_value(wrong).is_err(), "{key}");
        }
        for (key, bad) in [
            ("displayId", json!("00000000-0000-0000-0000-000000000000")),
            ("version", json!("bad")),
            ("rev", json!(1)),
            ("pane_id", value["paneId"].clone()),
            ("at", json!("bad\nline")),
            ("data", json!({"x":1})),
            ("data", Value::Null),
        ] {
            let mut wrong = value.clone();
            wrong[key] = bad;
            assert!(OwnedEvent::from_value(wrong).is_err(), "{key}");
        }
    }
    #[test]
    fn owned_action_preserves_absence_and_enforces_escaped_data_budget() {
        let value = action();
        assert!(
            serde_json::from_str::<Value>(&OwnedEvent::from_value(value.clone()).unwrap().text)
                .unwrap()
                .get("data")
                .is_none()
        );
        let mut empty = value.clone();
        empty["data"] = json!({});
        assert_eq!(
            serde_json::from_str::<Value>(&OwnedEvent::from_value(empty).unwrap().text).unwrap()["data"],
            json!({})
        );
        let mut large = value;
        large["data"] = json!({"x":"\n".repeat(4096)});
        assert!(OwnedEvent::from_value(large).is_err());
    }
    #[test]
    fn owned_closed_keeps_required_metadata_and_rejects_payload_or_unknown_reason() {
        let mut value = action();
        let object = value.as_object_mut().unwrap();
        object.remove("operationId");
        object.remove("action");
        object.insert("type".into(), json!("display.closed"));
        object.insert("reason".into(), json!("render_failed"));
        let event = OwnedEvent::from_value(value.clone()).unwrap();
        assert!(
            matches!(&event.kind, OwnedKind::Display { reason: Some(reason), .. } if reason == "render_failed")
        );
        assert_eq!(serde_json::from_str::<Value>(&event.text).unwrap(), value);
        for (key, bad) in [
            ("data", json!({"secret":"private"})),
            ("reason", json!("future")),
            ("displayId", Value::Null),
        ] {
            let mut wrong = value.clone();
            wrong[key] = bad;
            assert!(OwnedEvent::from_value(wrong).is_err());
        }
    }
}
