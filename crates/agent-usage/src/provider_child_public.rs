//! Pure public projections. Caller must first verify parent/child ownership.
use crate::conversation::text_at_limit;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sodashitsu_protocol::child_transcript::{Entry, TEXT_UNITS};

fn public_entry(kind: &'static str, name: Option<&str>, text: &str, at: Option<String>) -> Entry {
    let (text, truncated) = text_at_limit(text, TEXT_UNITS);
    Entry {
        kind,
        text: text.to_owned(),
        name: name.map(str::to_owned),
        at,
        error: None,
        truncated,
    }
}
fn string_at(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    if s.is_empty()
        || s.len() > 64
        || s.encode_utf16().count() > 40
        || s.chars().any(char::is_control)
        || crate::timestamp(v).is_none()
    {
        return None;
    }
    Some(s.to_owned())
}
fn muse_at(v: &Value) -> Option<String> {
    let micros = v.as_i64()?;
    Some(
        jiff::Timestamp::from_millisecond(micros.div_euclid(1000))
            .ok()?
            .to_string(),
    )
}
/// Only an explicit parent-directed AGY send_message request is public.
pub(crate) fn agy_entries(row: &Value, parent: &str) -> Vec<Entry> {
    if row["source"] != "MODEL" || row["type"] != "PLANNER_RESPONSE" || row["status"] != "DONE" {
        return Vec::new();
    }
    let Some(calls) = row["tool_calls"].as_array() else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for call in calls.iter().take(64) {
        if call["name"] != "send_message" {
            continue;
        }
        let recipient = call["args"]["Recipient"]
            .as_str()
            .and_then(|s| serde_json::from_str::<String>(s).ok());
        let message = call["args"]["Message"]
            .as_str()
            .and_then(|s| serde_json::from_str::<String>(s).ok());
        if recipient.as_deref() == Some(parent) {
            if let Some(message) = message.filter(|s| !s.is_empty()) {
                result.push(public_entry(
                    "tool",
                    Some("send_message"),
                    &format!("【親への送信要求】\n{message}"),
                    string_at(&row["created_at"]),
                ));
            }
        }
    }
    result
}
/// Child stream must match the verified parent binding, including the event's child identity.
pub(crate) fn muse_entry(row: &Value, child: &str) -> Option<Entry> {
    if row["schema_version"] != 1
        || row["payload_schema_version"] != 1
        || row["stream"]["kind"] != "session"
        || row["stream"]["id"] != child
        || row["payload_type"] != "runtime.session"
        || row["payload"]["kind"] != "run"
    {
        return None;
    }
    let event = &row["payload"]["event"];
    if event["kind"] != "workflow_child_result_submitted"
        || event["child_session_stream"]["kind"] != "session"
        || event["child_session_stream"]["id"] != child
    {
        return None;
    }
    Some(public_entry(
        "say",
        None,
        event["payload"]["text"].as_str()?,
        muse_at(&row["recorded_at"]),
    ))
}
fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_:.-".contains(&b))
}
pub(crate) struct CopilotPublic {
    pub child: String,
    pub event_id: String,
    pub fingerprint: [u8; 32],
    pub entry: Entry,
}
/// A Copilot message is usable only between a verified start and terminal.
pub(crate) fn copilot_entry(row: &Value) -> Option<CopilotPublic> {
    let d = row.get("data")?.as_object()?;
    if row["type"] != "assistant.message"
        || row.get("ephemeral").is_some_and(|v| v != false)
        || row["hidden"] == true
        || d.get("hidden") == Some(&Value::Bool(true))
        || d.get("reasoning") == Some(&Value::Bool(true))
        || d.contains_key("phase")
    {
        return None;
    }
    let id = row["id"].as_str().filter(|s| valid_id(s))?;
    let at = row["timestamp"].as_str()?;
    crate::timestamp(&row["timestamp"])?;
    let child = d
        .get("parentToolCallId")?
        .as_str()
        .filter(|s| valid_id(s))?;
    let message_id = d.get("messageId")?.as_str().filter(|s| valid_id(s))?;
    let content = d
        .get("content")?
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 256 * 1024)?;
    let serialized = serde_json::to_vec(&(id, at, message_id, content)).ok()?;
    Some(CopilotPublic {
        child: child.to_owned(),
        event_id: id.to_owned(),
        fingerprint: Sha256::digest(serialized).into(),
        entry: public_entry("say", None, content, string_at(&row["timestamp"])),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn projection_refuses_private_and_foreign() {
        let muse = json!({"recorded_at":1792000000000000i64,"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":"child"},"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"workflow_child_result_submitted","child_session_stream":{"kind":"session","id":"child"},"payload":{"text":"public"}}}});
        assert_eq!(muse_entry(&muse, "child").unwrap().text, "public");
        assert!(muse_entry(&muse, "child").unwrap().at.is_some());
        assert!(muse_entry(&muse, "other").is_none());
        let agy = json!({"created_at":"2026-01-01T00:00:00Z","source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","tool_calls":[{"name":"send_message","args":{"Recipient":"\"parent\"","Message":"\"public\""}},{"name":"private","args":{"Message":"secret"}}]});
        assert_eq!(agy_entries(&agy, "parent").len(), 1);
        assert!(agy_entries(&agy, "parent")[0].at.is_some());
        assert!(agy_entries(&agy, "other").is_empty());
        let mut copilot = json!({"type":"assistant.message","id":"e","timestamp":"2026-01-01T00:00:00Z","data":{"parentToolCallId":"t","messageId":"m","content":"public"}});
        assert!(copilot_entry(&copilot).unwrap().entry.at.is_some());
        copilot["data"]["reasoning"] = json!(true);
        assert!(copilot_entry(&copilot).is_none());
    }
}
