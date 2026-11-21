//! Bounded HTTP exchanges owned by a current preview helper.
use super::{helper::Lease, parse_id, wire};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, num::NonZeroUsize};
use uuid::Uuid;

pub const CHUNK_BYTES: usize = 32 * 1024;
pub const PARTS_PER_SECOND: u32 = 64;
pub const READ_BYTES: usize = 256 * 1024;
pub const UPLOAD_BYTES: u64 = 64 * 1024 * 1024;
pub const DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;
pub const HEADER_BYTES: usize = 32 * 1024;
pub const HEADER_COUNT: usize = 100;
pub const PATH_BYTES: usize = 8192;
pub const LARGE_REQUEST_BYTES: usize = 48 * 1024;
pub const SMALL_REQUEST_BYTES: usize = 512;
pub const RESPONSE_BYTES: usize = 360 * 1024;
pub const MAX_NODES: usize = 4096;

const HEADER_NAME_BYTES: usize = 128;
const HEADER_VALUE_BYTES: usize = 8192;
const HEADER_VALUE_COUNT: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Begin,
    Write,
    Read,
    Cancel,
}

impl Method {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "preview_http_begin" => Self::Begin,
            "preview_http_write" => Self::Write,
            "preview_http_read" => Self::Read,
            "preview_http_cancel" => Self::Cancel,
            _ => return None,
        })
    }

    pub const fn request_bytes(self) -> usize {
        match self {
            Self::Begin | Self::Write => LARGE_REQUEST_BYTES,
            Self::Read | Self::Cancel => SMALL_REQUEST_BYTES,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Get,
    Head,
    Post,
    Put,
    Patch,
    Delete,
    Options,
}

impl Verb {
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "GET" => Self::Get,
            "HEAD" => Self::Head,
            "POST" => Self::Post,
            "PUT" => Self::Put,
            "PATCH" => Self::Patch,
            "DELETE" => Self::Delete,
            "OPTIONS" => Self::Options,
            _ => return None,
        })
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Head => "HEAD",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
            Self::Options => "OPTIONS",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Path(String);

impl Path {
    pub fn parse(path: String) -> Option<Self> {
        let pathname = path
            .split_once('?')
            .map_or(path.as_str(), |(pathname, _)| pathname);
        (path.len() <= PATH_BYTES
            && path.starts_with('/')
            && !path.starts_with("//")
            && !pathname.contains('`')
            && path.bytes().all(|byte| {
                byte.is_ascii_graphic() && !matches!(byte, b'\\' | b'#' | b'"' | b'<' | b'>')
            }))
        .then_some(Self(path))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum HeaderValues {
    Single(String),
    Many(Vec<String>),
}

impl HeaderValues {
    pub fn values(&self) -> &[String] {
        match self {
            Self::Single(value) => std::slice::from_ref(value),
            Self::Many(values) => values,
        }
    }

    fn parse(value: Value) -> wire::Result<Self> {
        let values = match value {
            Value::String(value) => Self::Single(value),
            Value::Array(values) if values.len() <= HEADER_VALUE_COUNT => Self::Many(
                values
                    .into_iter()
                    .map(string)
                    .collect::<wire::Result<_>>()?,
            ),
            _ => return Err(wire::Error::InvalidJson),
        };
        if values.values().iter().any(|value| {
            value.len() > HEADER_VALUE_BYTES
                || value
                    .bytes()
                    .any(|byte| byte.is_ascii_control() && byte != b'\t')
        }) {
            return Err(wire::Error::InvalidJson);
        }
        Ok(values)
    }
}

#[derive(Clone, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Headers(BTreeMap<String, HeaderValues>);

impl Headers {
    pub fn parse(value: Value) -> wire::Result<Self> {
        wire::encode(
            &value,
            wire::Limits {
                output_bytes: HEADER_BYTES,
                max_depth: 4,
                max_nodes: MAX_NODES,
                ..wire::Limits::default()
            },
        )?;
        let Value::Object(headers) = value else {
            return Err(wire::Error::InvalidJson);
        };
        if headers.len() > HEADER_COUNT {
            return Err(wire::Error::InvalidJson);
        }
        let mut normalized = BTreeMap::new();
        for (name, value) in headers {
            if !header_name(&name)
                || normalized
                    .insert(name.to_ascii_lowercase(), HeaderValues::parse(value)?)
                    .is_some()
            {
                return Err(wire::Error::InvalidJson);
            }
        }
        Ok(Self(normalized))
    }

    pub fn entries(&self) -> impl Iterator<Item = (&str, &HeaderValues)> {
        self.0.iter().map(|(name, values)| (name.as_str(), values))
    }
}

pub(super) fn header_name(name: &str) -> bool {
    (1..=HEADER_NAME_BYTES).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
}

#[derive(Clone, PartialEq, Eq)]
pub struct Chunk(Vec<u8>);

impl Chunk {
    fn parse_upload(data: &str) -> wire::Result<Self> {
        decode_at_most(data, CHUNK_BYTES).map(Self)
    }

    pub fn from_read(bytes: Vec<u8>) -> Option<Self> {
        (bytes.len() <= READ_BYTES).then_some(Self(bytes))
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

pub(super) fn decode_at_most(data: &str, limit: usize) -> wire::Result<Vec<u8>> {
    if data.len() > limit.div_ceil(3) * 4 {
        return Err(wire::Error::InvalidJson);
    }
    let bytes = STANDARD
        .decode(data)
        .map_err(|_| wire::Error::InvalidJson)?;
    if bytes.len() > limit {
        return Err(wire::Error::InvalidJson);
    }
    Ok(bytes)
}

pub struct Begin {
    pub lease: Lease,
    pub request_id: Uuid,
    pub method: Verb,
    pub path: Path,
    pub headers: Headers,
}

pub enum Request {
    Begin(Begin),
    Write {
        stream_id: Uuid,
        data: Chunk,
        end: bool,
    },
    Read {
        stream_id: Uuid,
        max_bytes: NonZeroUsize,
    },
    Cancel {
        stream_id: Uuid,
    },
}

impl Request {
    pub fn parse(method: Method, params: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = params else {
            return Err(wire::Error::InvalidJson);
        };
        if method == Method::Begin {
            let request_id = id(&mut fields, "request_id")?;
            let method = Verb::parse(&string(take(&mut fields, "method")?)?)
                .ok_or(wire::Error::InvalidJson)?;
            let path =
                Path::parse(string(take(&mut fields, "path")?)?).ok_or(wire::Error::InvalidJson)?;
            let headers = Headers::parse(take(&mut fields, "headers")?)?;
            let lease = Lease::parse(Value::Object(fields))?;
            return Ok(Self::Begin(Begin {
                lease,
                request_id,
                method,
                path,
                headers,
            }));
        }
        let stream_id = id(&mut fields, "stream_id")?;
        let request = match method {
            Method::Write => {
                let data = Chunk::parse_upload(&string(take(&mut fields, "data")?)?)?;
                let end = take(&mut fields, "end")?
                    .as_bool()
                    .ok_or(wire::Error::InvalidJson)?;
                Self::Write {
                    stream_id,
                    data,
                    end,
                }
            }
            Method::Read => {
                let max_bytes = match fields.remove("max_bytes") {
                    Some(value) => value
                        .as_u64()
                        .filter(|count| *count <= READ_BYTES as u64)
                        .and_then(|count| NonZeroUsize::new(count as usize))
                        .ok_or(wire::Error::InvalidJson)?,
                    None => NonZeroUsize::new(CHUNK_BYTES).expect("nonzero read default"),
                };
                Self::Read {
                    stream_id,
                    max_bytes,
                }
            }
            Method::Cancel => Self::Cancel { stream_id },
            Method::Begin => unreachable!("begin is parsed first"),
        };
        if !fields.is_empty() {
            return Err(wire::Error::InvalidJson);
        }
        Ok(request)
    }
}

pub(super) fn id(fields: &mut Map<String, Value>, field: &str) -> wire::Result<Uuid> {
    take(fields, field)?
        .as_str()
        .and_then(parse_id)
        .ok_or(wire::Error::InvalidJson)
}

pub(super) fn take(fields: &mut Map<String, Value>, field: &str) -> wire::Result<Value> {
    fields.remove(field).ok_or(wire::Error::InvalidJson)
}

pub(super) fn string(value: Value) -> wire::Result<String> {
    match value {
        Value::String(value) => Ok(value),
        _ => Err(wire::Error::InvalidJson),
    }
}

pub enum Reply {
    Begun(Uuid),
    Written,
    Wait,
    Head { status: u16, headers: Headers },
    Data(Chunk),
    End,
    Cancelled(bool),
}

impl Reply {
    pub fn value(self) -> Value {
        match self {
            Self::Begun(stream_id) => json!({"stream_id":stream_id}),
            Self::Written => json!({"written":true}),
            Self::Wait => json!({"kind":"wait"}),
            Self::Head { status, headers } => {
                json!({"kind":"head","status":status,"headers":headers})
            }
            Self::Data(data) => json!({"kind":"data","data":STANDARD.encode(data.0)}),
            Self::End => json!({"kind":"end"}),
            Self::Cancelled(removed) => json!({"removed":removed}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uuid(id: u128) -> Uuid {
        Uuid::from_u128(id)
    }

    fn begin(path: &str) -> Value {
        json!({
            "request_id":uuid(1), "viewer_id":uuid(2), "helper_id":uuid(3),
            "method":"POST", "path":path, "headers":{"X-Preview-Test":"fixture"}
        })
    }

    fn validate_wire(value: &Value, max: usize) {
        assert!(
            wire::encode(
                value,
                wire::Limits {
                    output_bytes: max,
                    max_depth: 8,
                    max_nodes: MAX_NODES,
                    ..wire::Limits::default()
                }
            )
            .is_ok()
        );
    }

    #[test]
    fn preview_http_begin_requires_its_exact_helper_and_origin_relative_request() {
        let route = "/echo?fixture=1";
        let input = begin(route);
        let Request::Begin(parsed) = Request::parse(Method::Begin, input.clone()).unwrap() else {
            panic!("expected a begin request");
        };
        assert_eq!(parsed.request_id, uuid(1));
        assert_eq!(
            parsed.lease,
            Lease {
                viewer_id: uuid(2),
                helper_id: uuid(3)
            }
        );
        assert_eq!(parsed.method, Verb::Post);
        assert_eq!(parsed.path.as_str(), route);
        let (name, values) = parsed.headers.entries().next().unwrap();
        assert_eq!(name, "x-preview-test");
        assert_eq!(values.values(), &["fixture"]);
        for route in [
            "",
            "http://example.test/",
            "example",
            "//example.test",
            "/escaped\\x",
            "/#w",
            "/space test",
            "/bad\r\n",
            "/<",
            "/>",
            "/echo?q=<",
            "/echo?q=>",
            "/`",
        ] {
            assert!(
                Request::parse(Method::Begin, begin(route)).is_err(),
                "route {route:?}"
            );
        }
        let quoted = format!("/{}", "\"".repeat(PATH_BYTES - 1));
        assert!(
            Request::parse(Method::Begin, begin(&quoted)).is_err(),
            "unescaped URI quotes are invalid"
        );
        assert!(Request::parse(Method::Begin, begin("/%22?q=%22")).is_ok());
        assert!(Request::parse(Method::Begin, begin("/%3C%3E%60?q=%3C%3E")).is_ok());
        assert!(Request::parse(Method::Begin, begin("/echo?q=`")).is_ok());
        let max_path = format!("/{}", "a".repeat(PATH_BYTES - 1));
        assert!(Request::parse(Method::Begin, begin(&max_path)).is_ok());
        assert!(Request::parse(Method::Begin, begin(&(max_path + "a"))).is_err());
        for (name, value) in [
            ("method", json!("CONNECT")),
            ("host", json!("example.test")),
            ("port", json!(8044)),
            ("viewer_id", json!(Uuid::nil())),
        ] {
            let mut rejected = input.clone();
            rejected[name] = value;
            assert!(Request::parse(Method::Begin, rejected).is_err(), "{name}");
        }
        assert_eq!(Method::parse("preview_http_begin"), Some(Method::Begin));
        assert_eq!(Method::Begin.request_bytes(), LARGE_REQUEST_BYTES);
    }

    #[test]
    fn preview_http_headers_bound_names_single_values_repeated_values_and_total() {
        let header_bytes = HEADER_BYTES - 28;
        let mut headers = Map::new();
        for key in ["a", "b", "c"] {
            headers.insert(key.into(), json!("x".repeat(HEADER_VALUE_BYTES)));
        }
        headers.insert(
            "d".into(),
            json!("x".repeat(header_bytes - 3 * HEADER_VALUE_BYTES)),
        );
        let bounded = Value::Object(headers.clone());
        assert_eq!(
            serde_json::to_vec(&bounded).unwrap().len(),
            HEADER_BYTES + 1
        );
        if let Some(Value::String(last)) = headers.get_mut("d") {
            last.pop();
        }
        let exact = Value::Object(headers);
        assert_eq!(serde_json::to_vec(&exact).unwrap().len(), HEADER_BYTES);
        assert!(Headers::parse(exact.clone()).is_ok());
        assert!(Headers::parse(bounded).is_err());
        let mut request = begin(&format!("/{}", "x".repeat(PATH_BYTES - 1)));
        request["headers"] = exact;
        validate_wire(
            &json!({"id":u32::MAX,"method":"preview_http_begin","params":request}),
            LARGE_REQUEST_BYTES,
        );
        for input in [
            json!({"invalid field":"value"}),
            json!({"X":"one","x":"two"}),
            json!({"x":"line\nline"}),
            json!({"x":"x".repeat(HEADER_VALUE_BYTES + 1)}),
            json!({"x":vec!["value"; HEADER_VALUE_COUNT + 1]}),
            json!({"x":[false]}),
        ] {
            assert!(Headers::parse(input).is_err());
        }
        let too_many = (0..=HEADER_COUNT)
            .map(|i| (format!("x-{i}"), json!("abc")))
            .collect();
        assert!(Headers::parse(Value::Object(too_many)).is_err());
        let exact_count = (0..HEADER_COUNT)
            .map(|i| (format!("x-{i}"), json!("abc")))
            .collect();
        assert!(Headers::parse(Value::Object(exact_count)).is_ok());
        let repeated = Headers::parse(json!({"Set-Cookie":["v=1","v=2"]})).unwrap();
        let (name, values) = repeated.entries().next().unwrap();
        assert_eq!(name, "set-cookie");
        assert_eq!(values.values(), &["v=1", "v=2"]);
    }

    #[test]
    fn preview_http_chunk_and_read_sizes_keep_closed_input_and_output_budgets() {
        let stream_id = uuid(7);
        let contents = vec![0x41; CHUNK_BYTES];
        let write = |data: &str| json!({"stream_id":stream_id,"data":data,"end":false});
        let encoded = STANDARD.encode(&contents);
        let req = write(&encoded);
        let Request::Write {
            stream_id: received,
            data,
            end,
        } = Request::parse(Method::Write, req.clone()).unwrap()
        else {
            panic!("expected a write request");
        };
        assert_eq!(received, stream_id);
        assert_eq!(data.into_bytes(), contents);
        assert!(!end);
        validate_wire(
            &json!({"id":u32::MAX,"method":"preview_http_write","params":req}),
            LARGE_REQUEST_BYTES,
        );
        let oversized = STANDARD.encode(vec![0x41; CHUNK_BYTES + 1]);
        for invalid in ["AQ", "AB==", "QQ==\n", "___=", &oversized] {
            assert!(Request::parse(Method::Write, write(invalid)).is_err());
        }
        assert!(matches!(
            Request::parse(
                Method::Write,
                json!({"stream_id":stream_id,"data":"","end":true})
            ),
            Ok(Request::Write { end: true, .. })
        ));
        let read = |max_bytes| json!({"stream_id":stream_id,"max_bytes":max_bytes});
        for invalid in [0, READ_BYTES + 1] {
            assert!(Request::parse(Method::Read, read(invalid)).is_err());
        }
        assert!(matches!(Request::parse(Method::Read, read(READ_BYTES)),
            Ok(Request::Read { max_bytes, .. }) if max_bytes.get() == READ_BYTES));
        assert!(
            matches!(Request::parse(Method::Read, json!({"stream_id":stream_id})),
            Ok(Request::Read { max_bytes, .. }) if max_bytes.get() == CHUNK_BYTES)
        );
        assert!(Request::parse(Method::Cancel, json!({"stream_id":stream_id,"data":""})).is_err());
        assert!(
            matches!(Request::parse(Method::Cancel, json!({"stream_id":stream_id})),
            Ok(Request::Cancel { stream_id:received }) if received == stream_id)
        );
        let chunk = Chunk::from_read(vec![0x5a; READ_BYTES]).unwrap();
        let data = Reply::Data(chunk).value();
        validate_wire(&json!({"id":u32::MAX,"result":data}), RESPONSE_BYTES);
        assert!(Chunk::from_read(vec![0x5a; READ_BYTES + 1]).is_none());
        assert_eq!(Reply::Wait.value(), json!({"kind":"wait"}));
        assert_eq!(Reply::End.value(), json!({"kind":"end"}));
        assert_eq!(Reply::Cancelled(false).value(), json!({"removed":false}));
    }
}
