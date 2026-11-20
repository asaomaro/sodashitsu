use serde_json::Value;
use sodashitsu_protocol::work_memory::Action;

pub(super) fn parse(value: Value) -> Option<Action> {
    let Value::Object(mut fields) = value else {
        return None;
    };
    if fields.contains_key("expected_version") || fields.contains_key("text") {
        return None;
    }
    if fields.get("action").and_then(Value::as_str) == Some("write") {
        let version = match fields.remove("version") {
            None => Value::Null,
            Some(value @ Value::String(_)) => value,
            Some(_) => return None,
        };
        let text = fields.remove("content")?;
        fields.insert("expected_version".into(), version);
        fields.insert("text".into(), text);
    }
    Action::parse_fields(fields).ok()
}
