//! Completed native JSON replies. Authorization and bad-line policy are separate.
use crate::{
    flow::{Delivery, Enqueued, InvalidLine, OUT_QUEUE_BYTES, Outbox},
    request::{RequestError, RequestId},
};
use serde_json::{Value, json};
use sodashitsu_protocol::json::{self as native, Limits, Result};
pub struct ReplyLine(String);
impl std::fmt::Debug for ReplyLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReplyLine")
            .field("bytes", &self.0.len())
            .finish()
    }
}
impl ReplyLine {
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn into_string(self) -> String {
        self.0
    }
    pub fn enqueue_required(
        self,
        outbox: &mut Outbox,
    ) -> std::result::Result<Enqueued, InvalidLine> {
        outbox.enqueue(self.0, Delivery::Required)
    }
}
pub fn outbound_limits() -> Limits {
    Limits {
        output_bytes: OUT_QUEUE_BYTES - 1,
        ..Limits::default()
    }
}
fn build(value: &Value, mut limits: Limits) -> Result<ReplyLine> {
    limits.output_bytes = limits.output_bytes.min(OUT_QUEUE_BYTES - 1);
    native::encode(value, limits).map(ReplyLine)
}
pub fn success(id: Option<&RequestId>, result: Option<Value>) -> Result<Option<ReplyLine>> {
    success_with_limits(id, result, outbound_limits())
}
pub fn success_with_limits(
    id: Option<&RequestId>,
    result: Option<Value>,
    limits: Limits,
) -> Result<Option<ReplyLine>> {
    let Some(id) = id else { return Ok(None) };
    let mut value = json!({"type":"ext.result","id":id.as_value(),"ok":true});
    if let Some(result) = result {
        value
            .as_object_mut()
            .expect("reply object")
            .insert("result".into(), result);
    }
    build(&value, limits).map(Some)
}
pub fn failure(id: Option<&RequestId>, code: &str, message: &str) -> Result<Option<ReplyLine>> {
    failure_with_limits(id, code, message, outbound_limits())
}
pub fn failure_with_limits(
    id: Option<&RequestId>,
    code: &str,
    message: &str,
    limits: Limits,
) -> Result<Option<ReplyLine>> {
    let Some(id) = id else { return Ok(None) };
    build(&json!({"type":"ext.result","id":id.as_value(),"ok":false,"error":{"code":code,"message":message}}),limits).map(Some)
}
pub fn bad_line(error: RequestError) -> Result<ReplyLine> {
    bad_line_with_limits(error, outbound_limits())
}
pub fn bad_line_with_limits(error: RequestError, limits: Limits) -> Result<ReplyLine> {
    build(
        &json!({"type":"ext.error","code":error.code(),"message":error.message()}),
        limits,
    )
}
