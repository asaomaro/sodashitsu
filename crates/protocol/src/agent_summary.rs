//! Wire requests for generating and reading a summary of the current conversation.
use crate::{
    agent_conversation::Request as Conversation,
    agent_report::{Engine, SessionId},
    json::Error,
};
use serde::Deserialize;
use serde_json::Value;

pub struct Generation {
    pub source: Conversation,
    pub settings: Settings,
    pub mode: Mode,
}

pub struct Settings {
    pub engine: Engine,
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
        let engine = Engine::parse(&raw.kind).ok_or(Error::InvalidJson)?;
        let resume = if raw.session_id.is_empty() {
            None
        } else {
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
    fn summary_requests_require_one_source_and_closed_settings() {
        assert!(parse_cached(source()).is_ok());
        assert!(Generation::parse(source()).is_err());
        let mut request = source();
        request["settings"] = json!({"kind":"codex","model":"","session_id":""});
        let generation = Generation::parse(request.clone()).unwrap();
        assert_eq!(generation.mode, Mode::Update);
        assert_eq!(generation.settings.engine, Engine::Codex);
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
}
