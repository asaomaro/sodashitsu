//! Header compatibility only. Params borrow the line and retain raw JSON lexemes;
//! forwarding them requires the host's later JS-value normalization boundary.
use crate::{flow::BAD_LINES_MAX, lines::LineItem};
use sodashitsu_protocol::raw_json::{Kind, RawJson, Utf16String, parse_raw};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestError {
    InvalidJson,
    NotObject,
    Method,
    IdNonFinite,
    Id,
    Params,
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
            Self::InvalidJson => "the line is not JSON",
            Self::NotObject => "the request must be a JSON object",
            Self::Method => "method must be a string of 1 to 64 characters",
            Self::IdNonFinite => "id must be a finite number or a string",
            Self::Id => "id must be a finite number or a string of 1 to 64 characters",
            Self::Params => "params must be an object",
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
#[derive(Clone, Debug)]
enum IdValue {
    String(Utf16String),
    Number(f64),
}
/// Only the parser can construct an id, so numeric values are always finite.
#[derive(Clone, Debug)]
pub struct RequestId(IdValue);
impl RequestId {
    pub fn string(&self) -> Option<&Utf16String> {
        match &self.0 {
            IdValue::String(s) => Some(s),
            _ => None,
        }
    }
    pub fn number(&self) -> Option<f64> {
        match self.0 {
            IdValue::Number(n) => Some(n),
            _ => None,
        }
    }
}
#[derive(Debug)]
pub struct Request<'a> {
    method: Utf16String,
    id: Option<RequestId>,
    params: Option<RawJson<'a>>,
}
impl<'a> Request<'a> {
    pub fn method(&self) -> &Utf16String {
        &self.method
    }
    pub fn id(&self) -> Option<&RequestId> {
        self.id.as_ref()
    }
    pub fn params(&self) -> Option<RawJson<'a>> {
        self.params
    }
}
fn header_string(raw: RawJson<'_>) -> Option<Utf16String> {
    raw.string_utf16(64).ok().filter(|s| !s.units().is_empty())
}
/// Caller must bound input size (the process path uses the 4 MiB LineReader).
pub fn parse_request(text: &str) -> Result<Request<'_>, RequestError> {
    let root = parse_raw(text).map_err(|_| RequestError::InvalidJson)?;
    if root.kind() != Kind::Object {
        return Err(RequestError::NotObject);
    }
    let (mut method, mut id, mut params) = (None, None, None);
    root.visit_object_fields(|key, value| {
        if key.string_matches("method") {
            method = Some(value);
        } else if key.string_matches("id") {
            id = Some(value);
        } else if key.string_matches("params") {
            params = Some(value);
        }
    })
    .map_err(|_| RequestError::InvalidJson)?;
    let method = method.and_then(header_string).ok_or(RequestError::Method)?;
    let id = match id {
        None => None,
        Some(raw) if raw.kind() == Kind::Number => {
            let number = raw
                .as_str()
                .parse::<f64>()
                .map_err(|_| RequestError::IdNonFinite)?;
            if !number.is_finite() {
                return Err(RequestError::IdNonFinite);
            }
            Some(RequestId(IdValue::Number(number)))
        }
        Some(raw) => Some(RequestId(IdValue::String(
            header_string(raw).ok_or(RequestError::Id)?,
        ))),
    };
    if params.is_some_and(|p| p.kind() != Kind::Object) {
        return Err(RequestError::Params);
    }
    Ok(Request { method, id, params })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fault {
    pub error: RequestError,
    pub stop_required: bool,
}
#[derive(Debug)]
pub enum Decoded<'a> {
    Request(Request<'a>),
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
    pub fn decode_line<'a>(&mut self, item: &'a LineItem) -> Decoded<'a> {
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
    /// Use only for unexpected handler failures, after a valid request reset.
    /// Ordinary method/business errors must not increment the bad-line counter.
    pub fn handler_failed(&mut self) -> Fault {
        self.fault(RequestError::Handler)
    }
}
