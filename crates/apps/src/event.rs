use crate::{CallTarget, Error, Id, OperationName, Result, limits, types::*};
use serde::Serialize;
use serde_json::Value;
use sodashitsu_protocol::json as native;
use std::fmt;

/// Current app.call envelope. A parsed target is not an authorization grant.
/// ```compile_fail
/// let _: sodashitsu_apps::AppCall = serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone, Serialize)]
pub struct AppCall {
    #[serde(rename = "type")]
    kind: &'static str,
    call_id: Id,
    operation: OperationName,
    params: Value,
    target: CallTarget,
}
impl AppCall {
    pub fn new(
        call_id: Id,
        operation: OperationName,
        target: CallTarget,
        params: Value,
    ) -> Result<Self> {
        if !params.is_object() {
            return Err(Error::Invalid);
        }
        bounded(
            &params,
            budget(
                limits::PARAMS_BYTES,
                limits::PARAMS_DEPTH,
                limits::PARAMS_NODES,
            ),
        )?;
        Ok(Self {
            kind: "app.call",
            call_id,
            operation,
            params,
            target,
        })
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(
            native::parse(
                bytes,
                budget(limits::CALL_BYTES, limits::CALL_DEPTH, limits::CALL_NODES),
            )
            .map_err(crate::json_error)?,
        )
    }
    pub fn from_value(value: Value) -> Result<Self> {
        bounded(
            &value,
            budget(limits::CALL_BYTES, limits::CALL_DEPTH, limits::CALL_NODES),
        )?;
        let mut map = object(value)?;
        keys(&map, &["type", "call_id", "operation", "params", "target"])?;
        if text(map.remove("type"))? != "app.call" {
            return Err(Error::Invalid);
        }
        Self::new(
            Id::parse(&text(map.remove("call_id"))?)?,
            OperationName::parse(&text(map.remove("operation"))?)?,
            CallTarget::from_value(map.remove("target").ok_or(Error::Invalid)?)?,
            map.remove("params").ok_or(Error::Invalid)?,
        )
    }
    pub fn call_id(&self) -> Id {
        self.call_id
    }
    pub fn operation(&self) -> &OperationName {
        &self.operation
    }
    pub fn target(&self) -> &CallTarget {
        &self.target
    }
    pub fn params(&self) -> &Value {
        &self.params
    }
    pub fn encode(&self) -> Result<String> {
        let value = serde_json::to_value(self).map_err(|_| Error::Invalid)?;
        native::encode(
            &value,
            budget(limits::CALL_BYTES, limits::CALL_DEPTH, limits::CALL_NODES),
        )
        .map_err(crate::json_error)
    }
}
impl fmt::Debug for AppCall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppCall")
            .field("call_id", &self.call_id)
            .field("target", &self.target)
            .finish_non_exhaustive()
    }
}
