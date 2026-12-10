//! Strict direct child-control requests; never accept a caller-supplied path.
use crate::{child_transcript::Open, pane_invocation::parse_id};
use serde_json::{Value, json};
use uuid::Uuid;

pub const CONTROL_BYTES: usize = 2048;
// JSON can express a single UTF-16 unit using six ASCII escape bytes.
pub const SEND_BYTES: usize = 112 * 1024;
pub const REPLY_BYTES: usize = 2048;
pub const TEXT_UNITS: usize = 16_384;

pub fn control(value: Value) -> Option<Open> {
    Open::parse(value)
}
pub struct Send {
    pub target: Open,
    pub lease_id: Uuid,
    pub request_id: Uuid,
    pub text: String,
}
impl Send {
    pub fn parse(mut value: Value) -> Option<Self> {
        let fields = value.as_object_mut()?;
        if fields.len() != 8 {
            return None;
        }
        let lease_id = parse_id(fields.remove("lease_id")?.as_str()?)?;
        let request_id = parse_id(fields.remove("request_id")?.as_str()?)?;
        let text = fields.remove("text")?.as_str()?.to_owned();
        if text.trim().is_empty() || text.contains('\0') || text.encode_utf16().count() > TEXT_UNITS
        {
            return None;
        }
        Some(Self {
            target: Open::parse(value)?,
            lease_id,
            request_id,
            text,
        })
    }
}
pub fn reply(id: u32, result: Value) -> Result<String, crate::json::Error> {
    crate::json::encode(
        &json!({"id":id,"result":result}),
        crate::json::Limits {
            input_bytes: REPLY_BYTES,
            output_bytes: REPLY_BYTES,
            max_depth: 6,
            max_nodes: 64,
        },
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_closed_send_request() {
        let id = |v| Uuid::from_u128(v).to_string();
        let mut p = json!({"workspace_id":id(1),"pane_id":id(2),"run_id":id(3),"report_revision":id(4),"agent_id":id(5),"lease_id":id(6),"request_id":id(7),"text":"こんにちは"});
        assert!(Send::parse(p.clone()).is_some());
        let mut extra = p.clone();
        extra["path"] = json!("/bad");
        assert!(Send::parse(extra).is_none());
        p["text"] = json!(" ");
        assert!(Send::parse(p.clone()).is_none());
        p["text"] = json!("x\0");
        assert!(Send::parse(p.clone()).is_none());
        p["text"] = json!("😀".repeat(8192));
        assert!(Send::parse(p.clone()).is_some());
        p["text"] = json!("😀".repeat(8193));
        assert!(Send::parse(p).is_none());
    }
}
