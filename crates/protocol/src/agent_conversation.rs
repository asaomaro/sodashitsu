//! Wire limits and shapes for reading one current pane conversation.
use crate::{
    agent_report::{ReportedEngine, SessionId},
    json::{self as wire, Limits},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

pub const FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const FRAME_BYTES: usize = 1024 * 1024;
pub const MESSAGE_COUNT: usize = 100;
// Space for the reply envelope, session id, two cursors, and JSON punctuation.
pub const MESSAGE_BYTES: usize = FRAME_BYTES - 2048;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Cursor {
    offset: u64,
    revision: String,
}

impl Cursor {
    pub fn new(offset: u64, revision: String) -> Option<Self> {
        let cursor = Self { offset, revision };
        cursor.valid().then_some(cursor)
    }

    pub fn offset(&self) -> u64 {
        self.offset
    }

    pub fn revision(&self) -> &str {
        &self.revision
    }

    fn valid(&self) -> bool {
        self.offset <= FILE_BYTES
            && self.revision.len() == 64
            && self
                .revision
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    }
}

pub struct Request {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub engine: ReportedEngine,
    pub session_id: SessionId,
    pub cursor: Option<Cursor>,
}

impl Request {
    pub fn parse(value: Value) -> Result<Self, wire::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            workspace_id: Uuid,
            pane_id: Uuid,
            run_id: Uuid,
            kind: String,
            session_id: String,
            cursor: Option<Cursor>,
        }
        if value.get("cursor") == Some(&Value::Null) {
            return Err(wire::Error::InvalidJson);
        }
        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        if [raw.workspace_id, raw.pane_id, raw.run_id]
            .iter()
            .any(Uuid::is_nil)
            || raw.cursor.as_ref().is_some_and(|cursor| !cursor.valid())
        {
            return Err(wire::Error::InvalidJson);
        }
        let engine = ReportedEngine::parse(&raw.kind).ok_or(wire::Error::InvalidJson)?;
        let session_id = engine
            .parse_session(&raw.session_id)
            .ok_or(wire::Error::InvalidJson)?;
        Ok(Self {
            workspace_id: raw.workspace_id,
            pane_id: raw.pane_id,
            run_id: raw.run_id,
            engine,
            session_id,
            cursor: raw.cursor,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Message {
    pub id: String,
    pub role: Role,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

impl Message {
    pub fn encoded_bytes(&self) -> usize {
        serde_json::to_vec(self)
            .expect("conversation messages contain only strings and role tags")
            .len()
    }
}

pub struct Page {
    pub engine: ReportedEngine,
    pub session_id: SessionId,
    pub messages: Vec<Message>,
    pub end: Cursor,
    pub more: bool,
    pub partial: bool,
}

impl Page {
    pub fn encode(self, id: u32) -> Result<String, wire::Error> {
        let next = self.more.then_some(&self.end);
        wire::encode(
            &json!({"id":id,"result":{
                "kind":self.engine.as_str(),"session_id":self.session_id.as_str(),
                "messages":self.messages,"end":self.end,"next":next,"partial":self.partial
            }}),
            Limits {
                input_bytes: FRAME_BYTES,
                output_bytes: FRAME_BYTES,
                max_depth: 8,
                max_nodes: 1024,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_report::Engine;

    fn request() -> Value {
        json!({
            "workspace_id":Uuid::from_u128(1),"pane_id":Uuid::from_u128(2),
            "run_id":Uuid::from_u128(3),"kind":"claude","session_id":"session-1"
        })
    }

    #[test]
    fn request_only_accepts_current_identifiers_and_bounded_cursors() {
        let valid = Request::parse(request()).unwrap();
        assert_eq!(valid.engine, Engine::Claude.into());
        assert!(valid.cursor.is_none());
        let mut missing_kind = request();
        missing_kind.as_object_mut().unwrap().remove("kind");
        assert!(Request::parse(missing_kind).is_err());
        let mut at_limit = request();
        at_limit["cursor"] = json!({"offset":FILE_BYTES,"revision":"a".repeat(64)});
        let cursor = Request::parse(at_limit.clone()).unwrap().cursor.unwrap();
        assert_eq!(cursor.offset(), FILE_BYTES);
        assert_eq!(cursor.revision(), "a".repeat(64));
        for (key, invalid) in [
            ("workspace_id", json!(Uuid::nil())),
            ("pane_id", json!("prefix")),
            ("kind", json!("unknown")),
            ("session_id", json!("../a.jsonl")),
            ("path", json!("/tmp/app.log")),
            ("cursor", Value::Null),
            (
                "cursor",
                json!({"offset":FILE_BYTES+1,"revision":"a".repeat(64)}),
            ),
            ("cursor", json!({"offset":1,"revision":"A".repeat(64)})),
            (
                "cursor",
                json!({"offset":1,"revision":"0".repeat(64),"unknown":true}),
            ),
        ] {
            let mut input = at_limit.clone();
            input[key] = invalid;
            assert!(Request::parse(input).is_err(), "{key}");
        }
    }

    #[test]
    fn copilot_conversation_uses_the_exact_uuid_reported_in_the_pane() {
        let mut input = request();
        input["kind"] = json!("copilot");
        let mixed = "F273b50F-f048-4947-81e0-68c86D4f239d";
        input["session_id"] = json!(mixed);
        let decoded = Request::parse(input.clone()).unwrap();
        assert_eq!(decoded.engine, ReportedEngine::Copilot);
        assert_eq!(decoded.session_id.as_str(), mixed);
        for invalid in [
            "session-1",
            "00000000-0000-0000-0000-000000000000",
            &mixed.replace('-', ""),
        ] {
            input["session_id"] = json!(invalid);
            assert!(Request::parse(input.clone()).is_err());
        }
    }

    #[test]
    fn wire_has_an_end_checkpoint_and_reuses_it_for_continuation() {
        for more in [false, true] {
            let end = Cursor::new(31, "b".repeat(64)).unwrap();
            let expected = serde_json::to_value(&end).unwrap();
            let page = Page {
                engine: Engine::Claude.into(),
                session_id: SessionId::parse("session-1").unwrap(),
                messages: Vec::new(),
                end,
                more,
                partial: true,
            };
            let value: Value = serde_json::from_str(&page.encode(9).unwrap()).unwrap();
            assert_eq!(value["id"], 9);
            let result = &value["result"];
            assert_eq!(result["kind"], "claude");
            assert_eq!(result["session_id"], "session-1");
            assert_eq!(result["end"], expected);
            assert_eq!(result["next"], if more { expected } else { Value::Null });
            assert_eq!(result["partial"], true);
        }
    }
}
