use serde_json::Value;
use sodashitsu_protocol::work_memory::{Action, Error};

pub(super) fn parse(value: Value) -> Result<Action, Error> {
    let Value::Object(mut fields) = value else {
        return Err(Error::Invalid);
    };
    if fields.contains_key("expected_version") || fields.contains_key("text") {
        return Err(Error::Invalid);
    }
    if fields.get("action").and_then(Value::as_str) == Some("write") {
        let version = match fields.remove("version") {
            None => Value::Null,
            Some(value @ Value::String(_)) => value,
            Some(_) => return Err(Error::Invalid),
        };
        let text = fields.remove("content").ok_or(Error::Invalid)?;
        fields.insert("expected_version".into(), version);
        fields.insert("text".into(), text);
    }
    Action::parse_fields(fields)
}
