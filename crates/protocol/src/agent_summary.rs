//! Wire requests for generating and reading a summary of the current conversation.
use crate::{
    agent_conversation::Request as Conversation,
    agent_report::{Engine, SessionId},
    json::Error,
    pane_invocation::parse_id,
};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

/// Closed set of summary runners, independent of the conversation source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RunnerKind {
    Claude,
    Codex,
    Muse,
    Agy,
    Copilot,
    Grok,
    Cursor,
}

impl RunnerKind {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            "muse" => Some(Self::Muse),
            "agy" => Some(Self::Agy),
            "copilot" => Some(Self::Copilot),
            "grok" => Some(Self::Grok),
            "cursor" => Some(Self::Cursor),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Muse => "muse",
            Self::Agy => "agy",
            Self::Copilot => "copilot",
            Self::Grok => "grok",
            Self::Cursor => "cursor",
        }
    }

    pub fn core(self) -> Option<Engine> {
        match self {
            Self::Claude => Some(Engine::Claude),
            Self::Codex => Some(Engine::Codex),
            _ => None,
        }
    }
}

impl From<Engine> for RunnerKind {
    fn from(engine: Engine) -> Self {
        match engine {
            Engine::Claude => Self::Claude,
            Engine::Codex => Self::Codex,
        }
    }
}

/// The machine's explicitly saved summary settings. This is distinct from the
/// per-request generation settings, which may also contain a session id.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedSettings {
    pub kind: String,
    pub model: String,
    pub effort: String,
    pub notification_summary: bool,
    pub auto_update: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsSnapshot {
    pub revision: Option<Uuid>,
    pub settings: Option<SavedSettings>,
}

pub struct SetSettings {
    pub expected_revision: Option<Uuid>,
    pub settings: Option<SavedSettings>,
}

impl SetSettings {
    pub fn parse(value: Value) -> Result<Self, Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            expected_revision: Value,
            settings: Value,
        }
        let fields: Fields = serde_json::from_value(value).map_err(|_| Error::InvalidJson)?;
        let expected_revision = match fields.expected_revision {
            Value::Null => None,
            Value::String(value) => Some(parse_id(&value).ok_or(Error::InvalidJson)?),
            _ => return Err(Error::InvalidJson),
        };
        let settings: Option<SavedSettings> =
            serde_json::from_value(fields.settings).map_err(|_| Error::InvalidJson)?;
        if settings
            .as_ref()
            .is_some_and(|value| RunnerKind::parse(&value.kind).is_none())
        {
            return Err(Error::InvalidJson);
        }
        Ok(Self {
            expected_revision,
            settings,
        })
    }
}

pub struct CatalogRequest {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub engine: RunnerKind,
}

/// Settings-level model options are local to the serving machine, not a pane.
pub struct ModelOptionsRequest {
    pub engine: RunnerKind,
    pub refresh: bool,
}
impl ModelOptionsRequest {
    pub fn parse(value: Value) -> Result<Self, Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            kind: String,
            refresh: bool,
        }
        let fields: Fields = serde_json::from_value(value).map_err(|_| Error::InvalidJson)?;
        Ok(Self {
            engine: RunnerKind::parse(&fields.kind).ok_or(Error::InvalidJson)?,
            refresh: fields.refresh,
        })
    }
}

impl CatalogRequest {
    pub fn parse(value: Value) -> Result<Self, Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            workspace_id: String,
            pane_id: String,
            run_id: String,
            kind: String,
        }
        let fields: Fields = serde_json::from_value(value).map_err(|_| Error::InvalidJson)?;
        let id = |value: &str| parse_id(value).ok_or(Error::InvalidJson);
        Ok(Self {
            workspace_id: id(&fields.workspace_id)?,
            pane_id: id(&fields.pane_id)?,
            run_id: id(&fields.run_id)?,
            engine: RunnerKind::parse(&fields.kind).ok_or(Error::InvalidJson)?,
        })
    }
}

pub struct SourceWatch {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub subscription_id: Uuid,
}

impl SourceWatch {
    pub fn parse(value: Value) -> Result<Self, Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            workspace_id: String,
            pane_id: String,
            run_id: String,
            subscription_id: String,
        }
        let fields: Fields = serde_json::from_value(value).map_err(|_| Error::InvalidJson)?;
        let id = |value: &str| parse_id(value).ok_or(Error::InvalidJson);
        Ok(Self {
            workspace_id: id(&fields.workspace_id)?,
            pane_id: id(&fields.pane_id)?,
            run_id: id(&fields.run_id)?,
            subscription_id: id(&fields.subscription_id)?,
        })
    }
}

pub fn source_unwatch(value: Value) -> Result<Uuid, Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fields {
        subscription_id: String,
    }
    let fields: Fields = serde_json::from_value(value).map_err(|_| Error::InvalidJson)?;
    parse_id(&fields.subscription_id).ok_or(Error::InvalidJson)
}

pub fn cancel_request(value: Value) -> Result<u32, Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fields {
        request_id: u32,
    }
    let fields: Fields = serde_json::from_value(value).map_err(|_| Error::InvalidJson)?;
    (fields.request_id > 0)
        .then_some(fields.request_id)
        .ok_or(Error::InvalidJson)
}

pub struct Generation {
    pub source: Conversation,
    pub settings: Settings,
    pub mode: Mode,
}

pub struct Settings {
    pub engine: RunnerKind,
    pub model: String,
    pub effort: String,
    pub resume: Option<SessionId>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Update,
    Rebuild,
}

impl Generation {
    pub fn parse(mut value: Value) -> Result<Self, Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawSettings {
            kind: String,
            model: String,
            #[serde(default)]
            effort: String,
            #[serde(default)]
            session_id: String,
        }

        let fields = value.as_object_mut().ok_or(Error::InvalidJson)?;
        let mode = match fields.remove("mode") {
            Some(value) => serde_json::from_value(value).map_err(|_| Error::InvalidJson)?,
            None => Mode::default(),
        };
        let raw: RawSettings =
            serde_json::from_value(fields.remove("settings").ok_or(Error::InvalidJson)?)
                .map_err(|_| Error::InvalidJson)?;
        let engine = RunnerKind::parse(&raw.kind).ok_or(Error::InvalidJson)?;
        let resume = if raw.session_id.is_empty() {
            None
        } else {
            if engine.core().is_none() {
                return Err(Error::InvalidJson);
            }
            Some(SessionId::parse(&raw.session_id).ok_or(Error::InvalidJson)?)
        };
        let source = parse_cached(value)?;
        Ok(Self {
            source,
            settings: Settings {
                engine,
                model: raw.model,
                effort: raw.effort,
                resume,
            },
            mode,
        })
    }
}

pub fn parse_cached(value: Value) -> Result<Conversation, Error> {
    if value.get("cursor").is_some() {
        return Err(Error::InvalidJson);
    }
    Conversation::parse(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use uuid::Uuid;

    fn source() -> Value {
        json!({
            "workspace_id":Uuid::from_u128(1),
            "pane_id":Uuid::from_u128(2),
            "run_id":Uuid::from_u128(3),
            "kind":"claude",
            "session_id":"source-123",
        })
    }

    #[test]
    fn saved_settings_require_closed_explicit_fields_and_revision() {
        let request = json!({"expected_revision":null,"settings":{
            "kind":"codex","model":"gpt-6","effort":"","notification_summary":true,"auto_update":false
        }});
        assert!(SetSettings::parse(request.clone()).is_ok());
        let clear = SetSettings::parse(json!({"expected_revision":null,"settings":null})).unwrap();
        assert!(clear.settings.is_none());
        assert!(SetSettings::parse(json!({"expected_revision":null})).is_err());
        assert!(
            SetSettings::parse(json!({"expected_revision":null,"settings":null,"extra":true}))
                .is_err()
        );
        for (field, value) in [
            ("expected_revision", json!(Uuid::nil())),
            ("extra", json!(true)),
        ] {
            let mut invalid = request.clone();
            invalid[field] = value;
            assert!(SetSettings::parse(invalid).is_err());
        }
        let mut missing = request.clone();
        missing.as_object_mut().unwrap().remove("expected_revision");
        assert!(SetSettings::parse(missing).is_err());
        for field in [
            "kind",
            "model",
            "effort",
            "notification_summary",
            "auto_update",
        ] {
            let mut missing = request.clone();
            missing["settings"].as_object_mut().unwrap().remove(field);
            assert!(SetSettings::parse(missing).is_err(), "{field}");
        }
        let mut invalid_flag = request.clone();
        invalid_flag["settings"]["auto_update"] = json!("false");
        assert!(SetSettings::parse(invalid_flag).is_err());
        let mut invalid = request;
        invalid["settings"]["kind"] = json!("unknown");
        assert!(SetSettings::parse(invalid).is_err());
    }

    #[test]
    fn summary_requests_require_one_source_and_closed_settings() {
        assert!(parse_cached(source()).is_ok());
        assert!(Generation::parse(source()).is_err());
        let mut request = source();
        request["settings"] = json!({"kind":"codex","model":"","session_id":""});
        let generation = Generation::parse(request.clone()).unwrap();
        assert_eq!(generation.mode, Mode::Update);
        assert_eq!(generation.settings.engine, RunnerKind::Codex);
        assert!(generation.settings.effort.is_empty() && generation.settings.resume.is_none());
        request["mode"] = json!("rebuild");
        request["settings"]["session_id"] = json!("dedicated-123");
        let generation = Generation::parse(request.clone()).unwrap();
        assert_eq!(generation.mode, Mode::Rebuild);
        assert_eq!(
            generation.settings.resume.unwrap().as_str(),
            "dedicated-123"
        );
        for (name, invalid) in [
            ("mode", Value::Null),
            ("run_id", json!(Uuid::nil())),
            ("cursor", json!({"offset":0,"revision":"a".repeat(64)})),
            ("path", json!("./conversation.jsonl")),
        ] {
            let mut value = request.clone();
            value[name] = invalid;
            assert!(Generation::parse(value).is_err(), "{name}");
        }
        for (name, invalid) in [
            ("kind", json!("other")),
            ("model", Value::Null),
            ("effort", Value::Null),
            ("session_id", json!("../source")),
            ("path", json!("./conversation.jsonl")),
        ] {
            let mut value = request.clone();
            value["settings"][name] = invalid;
            assert!(Generation::parse(value).is_err(), "{name}");
        }
        request["settings"].as_object_mut().unwrap().remove("model");
        assert!(Generation::parse(request).is_err());
    }

    #[test]
    fn only_core_runners_accept_a_dedicated_session() {
        for kind in ["muse", "agy", "copilot", "grok", "cursor"] {
            let mut request = source();
            request["settings"] = json!({"kind":kind,"model":"example","session_id":""});
            assert!(Generation::parse(request.clone()).is_ok(), "{kind}");
            request["settings"]["session_id"] = json!("dedicated-123");
            assert!(Generation::parse(request).is_err(), "{kind}");
        }
    }

    #[test]
    fn summary_model_catalog_uses_only_the_current_pane_and_supported_engine() {
        let mut options = source();
        assert!(CatalogRequest::parse(options.clone()).is_err());
        options.as_object_mut().unwrap().remove("session_id");
        options["kind"] = json!("codex");
        let catalog = CatalogRequest::parse(options.clone()).unwrap();
        assert_eq!(catalog.engine, RunnerKind::Codex);
        assert_eq!(catalog.run_id, Uuid::from_u128(3));
        for (field, value) in [
            ("kind", json!("unknown")),
            ("run_id", json!(Uuid::nil())),
            ("path", json!("models_cache.json")),
        ] {
            let mut invalid = options.clone();
            invalid[field] = value;
            assert!(CatalogRequest::parse(invalid).is_err());
        }
    }

    #[test]
    fn settings_model_options_require_only_supported_kind_and_explicit_refresh() {
        for kind in ["claude", "codex"] {
            for refresh in [true, false] {
                let parsed =
                    ModelOptionsRequest::parse(json!({"kind":kind,"refresh":refresh})).unwrap();
                assert_eq!(parsed.engine.as_str(), kind);
                assert_eq!(parsed.refresh, refresh);
            }
        }
        for value in [
            json!({"kind":"codex"}),
            json!({"refresh":false}),
            json!({"kind":"codex","refresh":null}),
            json!({"kind":"other","refresh":false}),
            json!({"kind":"claude","refresh":false,"pane_id":Uuid::from_u128(1)}),
        ] {
            assert!(ModelOptionsRequest::parse(value).is_err());
        }
    }

    #[test]
    fn summary_view_watch_uses_a_canonical_id_and_cancel_uses_an_issued_number() {
        let subscription = Uuid::from_u128(5);
        let watch = json!({
            "workspace_id":Uuid::from_u128(1),"pane_id":Uuid::from_u128(2),
            "run_id":Uuid::from_u128(3),"subscription_id":subscription,
        });
        assert_eq!(
            SourceWatch::parse(watch.clone()).unwrap().subscription_id,
            subscription
        );
        let mut unknown = watch;
        unknown["kind"] = json!("claude");
        assert!(SourceWatch::parse(unknown).is_err());
        assert_eq!(
            source_unwatch(json!({"subscription_id":subscription})).unwrap(),
            subscription
        );
        assert!(source_unwatch(json!({"subscription_id":Uuid::nil()})).is_err());
        assert_eq!(cancel_request(json!({"request_id":7})).unwrap(), 7);
        for value in [json!(0), json!("7"), json!(u64::from(u32::MAX) + 1)] {
            assert!(cancel_request(json!({"request_id":value})).is_err());
        }
    }
}
