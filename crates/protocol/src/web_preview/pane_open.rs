//! The pane-local preview request and its closed acceptance receipt.
use super::{Selection, parse_id, wire};
use serde_json::{Value, json};
use uuid::Uuid;

pub const METHOD: &str = "preview_open";
const STATUS: &str = "view_opened";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub app: Selection,
    pub viewer_id: Option<Uuid>,
}

impl Request {
    pub fn parse(params: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = params else {
            return Err(wire::Error::InvalidJson);
        };
        let viewer_id = fields
            .remove("viewer_id")
            .map(|value| {
                value
                    .as_str()
                    .and_then(parse_id)
                    .ok_or(wire::Error::InvalidJson)
            })
            .transpose()?;
        let app = Selection::parse(Value::Object(fields))?;
        Ok(Self { app, viewer_id })
    }

    pub fn params(self) -> Value {
        let mut fields =
            json!({"id":self.app.id,"expected_generation":self.app.expected_generation});
        if let Some(viewer_id) = self.viewer_id {
            fields["viewer_id"] = json!(viewer_id);
        }
        fields
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened(pub Uuid);

impl Opened {
    pub fn parse(reply: &Value) -> Option<Self> {
        let fields = reply.as_object()?;
        if fields.len() != 2 || fields.get("status")?.as_str()? != STATUS {
            return None;
        }
        parse_id(fields.get("request_id")?.as_str()?).map(Self)
    }

    pub fn value(self) -> Value {
        json!({"request_id":self.0,"status":STATUS})
    }
}
