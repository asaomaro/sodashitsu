//! Owned native UTF-8 request values. Parsing never authorizes a service call.
use crate::{flow::BAD_LINES_MAX, lines::LineItem};
use serde_json::Value;
use sodashitsu_protocol::json::{self, Limits};
use std::fmt;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestError {
    InvalidJson,
    NotObject,
    Method,
    Id,
    Params,
    Shape,
    Limit,
    TooLong,
    BadUtf8,
    Handler,
}
impl RequestError {
    pub fn code(self) -> &'static str {
        match self {
            Self::InvalidJson | Self::BadUtf8 => "bad_line",
            Self::TooLong => "line_too_long",
            _ => "bad_request",
        }
    }
    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidJson => "the line is not valid JSON",
            Self::NotObject => "the request must be an object",
            Self::Method => "method must be a nonempty string of at most 64 characters",
            Self::Id => "id must be a number or a nonempty string of at most 64 characters",
            Self::Params => "params must be an object",
            Self::Shape => "unknown request field",
            Self::Limit => "request exceeds structural limits",
            Self::TooLong => "the line is too long",
            Self::BadUtf8 => "the line is not valid UTF-8",
            Self::Handler => "the request could not be processed",
        }
    }
}
impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}
impl std::error::Error for RequestError {}
#[derive(Clone, PartialEq)]
pub struct RequestId(Value);
impl RequestId {
    pub fn as_value(&self) -> &Value {
        &self.0
    }
}
impl fmt::Debug for RequestId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RequestId([redacted])")
    }
}
pub struct Request {
    method: String,
    id: Option<RequestId>,
    params: Option<Value>,
}
impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("method_bytes", &self.method.len())
            .field("has_id", &self.id.is_some())
            .field("has_params", &self.params.is_some())
            .finish()
    }
}
impl Request {
    pub fn method(&self) -> &str {
        &self.method
    }
    pub fn id(&self) -> Option<&RequestId> {
        self.id.as_ref()
    }
    pub fn params(&self) -> Option<&Value> {
        self.params.as_ref()
    }
}
fn header(text: &str) -> bool {
    !text.is_empty() && text.len() <= 256 && text.chars().count() <= 64
}
pub fn parse_request(text: &str) -> Result<Request, RequestError> {
    let value = json::parse(text.as_bytes(), Limits::default()).map_err(|e| match e {
        json::Error::InputLimit => RequestError::TooLong,
        json::Error::DepthLimit | json::Error::NodeLimit => RequestError::Limit,
        _ => RequestError::InvalidJson,
    })?;
    let Value::Object(mut object) = value else {
        return Err(RequestError::NotObject);
    };
    let method = match object.remove("method") {
        Some(Value::String(s)) if header(&s) => s,
        _ => return Err(RequestError::Method),
    };
    let id = object
        .remove("id")
        .map(|v| match &v {
            Value::Number(_) => Ok(RequestId(v)),
            Value::String(s) if header(s) => Ok(RequestId(v)),
            _ => Err(RequestError::Id),
        })
        .transpose()?;
    let params = match object.remove("params") {
        None | Some(Value::Null) => None,
        Some(v) if v.is_object() => Some(v),
        Some(_) => return Err(RequestError::Params),
    };
    if !object.is_empty() {
        return Err(RequestError::Shape);
    }
    Ok(Request { method, id, params })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fault {
    pub error: RequestError,
    pub stop_required: bool,
}
#[derive(Debug)]
pub enum Decoded {
    Request(Request),
    Fault(Fault),
    Stopped,
}
#[derive(Debug, Default)]
pub struct RequestDecoder {
    bad_lines: usize,
    stopped: bool,
}
impl RequestDecoder {
    pub fn bad_lines(&self) -> usize {
        self.bad_lines
    }
    pub fn stopped(&self) -> bool {
        self.stopped
    }
    fn fault(&mut self, error: RequestError) -> Fault {
        if !self.stopped {
            self.bad_lines += 1;
            self.stopped = self.bad_lines >= BAD_LINES_MAX;
        }
        Fault {
            error,
            stop_required: self.stopped,
        }
    }
    pub fn decode_line(&mut self, item: &LineItem) -> Decoded {
        if self.stopped {
            return Decoded::Stopped;
        }
        let error = match item {
            LineItem::TooLong { .. } => RequestError::TooLong,
            LineItem::BadUtf8 { .. } => RequestError::BadUtf8,
            LineItem::Line { text, .. } => match parse_request(text) {
                Ok(request) => {
                    self.bad_lines = 0;
                    return Decoded::Request(request);
                }
                Err(error) => error,
            },
        };
        Decoded::Fault(self.fault(error))
    }
    /// Only unexpected handler failures count here, after valid header reset.
    pub fn handler_failed(&mut self) -> Fault {
        self.fault(RequestError::Handler)
    }
}
