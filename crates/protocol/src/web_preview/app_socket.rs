//! Bounded WebSocket messages for the app selected by a current preview helper.
use super::{
    helper::Lease,
    http::{self, Headers, Path, decode_at_most, header_name, id, string, take},
    wire,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use uuid::Uuid;

pub const MESSAGE_BYTES: usize = 256 * 1024;
pub const BEGIN_REQUEST_BYTES: usize = http::LARGE_REQUEST_BYTES;
pub const WRITE_REQUEST_BYTES: usize = 360 * 1024;
pub const RESPONSE_BYTES: usize = 360 * 1024;
const MAX_PROTOCOLS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Begin,
    Write,
    Read,
    Cancel,
}

impl Method {
    pub fn parse(method: &str) -> Option<Self> {
        Some(match method {
            "preview_ws_begin" => Self::Begin,
            "preview_ws_write" => Self::Write,
            "preview_ws_read" => Self::Read,
            "preview_ws_cancel" => Self::Cancel,
            _ => return None,
        })
    }

    pub const fn request_bytes(self) -> usize {
        match self {
            Self::Begin => BEGIN_REQUEST_BYTES,
            Self::Write => WRITE_REQUEST_BYTES,
            Self::Read | Self::Cancel => http::SMALL_REQUEST_BYTES,
        }
    }
}

pub struct Begin {
    pub lease: Lease,
    pub request_id: Uuid,
    pub path: Path,
    pub headers: Headers,
    pub protocols: Protocols,
}

pub struct Protocols(Vec<String>);

impl Protocols {
    pub fn parse(value: Value) -> wire::Result<Self> {
        let Value::Array(values) = value else {
            return Err(wire::Error::InvalidJson);
        };
        if values.len() > MAX_PROTOCOLS {
            return Err(wire::Error::InvalidJson);
        }
        let mut protocols = Vec::with_capacity(values.len());
        for value in values {
            let value = string(value)?;
            if !header_name(&value) || protocols.contains(&value) {
                return Err(wire::Error::InvalidJson);
            }
            protocols.push(value);
        }
        Ok(Self(protocols))
    }

    pub fn names(&self) -> &[String] {
        &self.0
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Message {
    Text(String),
    Binary(Vec<u8>),
}

pub struct Payload(Message);

impl Payload {
    pub fn new(message: Message) -> Option<Self> {
        let payload = Self(message);
        (payload.len() <= MESSAGE_BYTES).then_some(payload)
    }

    pub fn len(&self) -> usize {
        match &self.0 {
            Message::Text(text) => text.len(),
            Message::Binary(bytes) => bytes.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn into_message(self) -> Message {
        self.0
    }

    fn parse(value: &str, binary: bool) -> wire::Result<Self> {
        let data = decode_at_most(value, MESSAGE_BYTES)?;
        let message = if binary {
            Message::Binary(data)
        } else {
            Message::Text(String::from_utf8(data).map_err(|_| wire::Error::InvalidJson)?)
        };
        Ok(Self(message))
    }
}

pub enum Request {
    Begin(Begin),
    Write { stream_id: Uuid, payload: Payload },
    Read { stream_id: Uuid },
    Cancel { stream_id: Uuid },
}

impl Request {
    pub fn parse(method: Method, params: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = params else {
            return Err(wire::Error::InvalidJson);
        };
        if method == Method::Begin {
            let request_id = id(&mut fields, "request_id")?;
            let path =
                Path::parse(string(take(&mut fields, "path")?)?).ok_or(wire::Error::InvalidJson)?;
            let headers = Headers::parse(take(&mut fields, "headers")?)?;
            let protocols = Protocols::parse(take(&mut fields, "protocols")?)?;
            let lease = Lease::parse(Value::Object(fields))?;
            return Ok(Self::Begin(Begin {
                lease,
                request_id,
                path,
                headers,
                protocols,
            }));
        }
        let stream_id = id(&mut fields, "stream_id")?;
        let request = match method {
            Method::Write => {
                let binary = take(&mut fields, "binary")?
                    .as_bool()
                    .ok_or(wire::Error::InvalidJson)?;
                let payload = Payload::parse(&string(take(&mut fields, "data")?)?, binary)?;
                Self::Write { stream_id, payload }
            }
            Method::Read => Self::Read { stream_id },
            Method::Cancel => Self::Cancel { stream_id },
            Method::Begin => unreachable!("begin is parsed first"),
        };
        if !fields.is_empty() {
            return Err(wire::Error::InvalidJson);
        }
        Ok(request)
    }
}

pub enum Reply {
    Begun { stream_id: Uuid, protocol: String },
    Written,
    Wait,
    Data(Payload),
    End,
    Cancelled(bool),
}

impl Reply {
    pub fn value(self) -> Value {
        match self {
            Self::Begun {
                stream_id,
                protocol,
            } => json!({"stream_id":stream_id,"protocol":protocol}),
            Self::Written => json!({"written":true}),
            Self::Wait => json!({"kind":"wait"}),
            Self::Data(payload) => {
                let (data, binary) = match payload.into_message() {
                    Message::Text(text) => (text.into_bytes(), false),
                    Message::Binary(bytes) => (bytes, true),
                };
                json!({"kind":"data","data":STANDARD.encode(data),"binary":binary})
            }
            Self::End => json!({"kind":"end"}),
            Self::Cancelled(removed) => json!({"removed":removed}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn begin(path: &str, protocols: Value) -> Value {
        json!({"viewer_id":Uuid::from_u128(1),"helper_id":Uuid::from_u128(2),
            "request_id":Uuid::from_u128(3),"path":path,
            "headers":{"X-Preview-Test":"fixture"},"protocols":protocols})
    }

    fn write(data: &str, binary: Value) -> Value {
        json!({"stream_id":Uuid::from_u128(4),"data":data,"binary":binary})
    }

    #[test]
    fn preview_app_socket_begin_preserves_protocol_order_and_requires_the_exact_lease() {
        let input = begin("/hmr?fixture=1", json!(["first", "selected"]));
        let Request::Begin(request) = Request::parse(Method::Begin, input.clone()).unwrap() else {
            panic!("expected an app WebSocket begin");
        };
        assert_eq!(request.lease.viewer_id, Uuid::from_u128(1));
        assert_eq!(request.lease.helper_id, Uuid::from_u128(2));
        assert_eq!(request.request_id, Uuid::from_u128(3));
        assert_eq!(request.path.as_str(), "/hmr?fixture=1");
        assert_eq!(
            request.headers.entries().next().unwrap().0,
            "x-preview-test"
        );
        assert_eq!(request.protocols.names(), &["first", "selected"]);
        for field in ["host", "port", "url", "method"] {
            let mut input = input.clone();
            input[field] = json!("unexpected");
            assert!(Request::parse(Method::Begin, input).is_err(), "{field}");
        }
        for path in ["ws://127.0.0.1:9000/hmr", "//host", "/<", "/a?x=>"] {
            assert!(
                Request::parse(Method::Begin, begin(path, json!([]))).is_err(),
                "{path}"
            );
        }
    }

    #[test]
    fn preview_app_socket_protocols_are_unique_ascii_tokens_with_bounded_count_and_length() {
        for invalid in [
            json!(["x", "x"]),
            json!([""]),
            json!(["a b"]),
            json!(["a,b"]),
            json!(["日本語"]),
            json!([8]),
            json!(["x".repeat(129)]),
            json!((0..9).map(|n| n.to_string()).collect::<Vec<_>>()),
        ] {
            assert!(Protocols::parse(invalid.clone()).is_err(), "{invalid}");
        }
        assert!(Protocols::parse(json!([])).unwrap().names().is_empty());
        let max = (0..8)
            .map(|n| format!("{n}{}", "x".repeat(127)))
            .collect::<Vec<_>>();
        assert_eq!(Protocols::parse(json!(max)).unwrap().names(), max);
    }

    #[test]
    fn preview_app_socket_payload_requires_canonical_encoding_and_text_utf8() {
        let cases = [
            (Message::Text(String::new()), "", false),
            (
                Message::Text("preview 日本語".into()),
                "cHJldmlldyDml6XmnKzoqp4=",
                false,
            ),
            (Message::Binary(vec![0, 255, 1]), "AP8B", true),
        ];
        for (message, encoded, binary) in cases {
            let Request::Write { stream_id, payload } =
                Request::parse(Method::Write, write(encoded, json!(binary))).unwrap()
            else {
                panic!("expected a write");
            };
            assert_eq!(stream_id, Uuid::from_u128(4));
            assert_eq!(payload.into_message(), message);
            let payload = Payload::new(message).unwrap();
            assert_eq!(
                Reply::Data(payload).value(),
                json!({"kind":"data","data":encoded,"binary":binary})
            );
        }
        for noncanonical in ["AA", "AA===", "AA-A", "AB==", "AA==\n"] {
            assert!(Request::parse(Method::Write, write(noncanonical, json!(true))).is_err());
        }
        assert!(Request::parse(Method::Write, write("/w==", json!(false))).is_err());
        assert!(Request::parse(Method::Write, write("AA==", json!("true"))).is_err());
    }

    #[test]
    fn preview_app_socket_max_begin_fits_the_control_envelope() {
        let path = format!("/{}", "a".repeat(http::PATH_BYTES - 1));
        let protocols = (0..8)
            .map(|n| format!("{n}{}", "p".repeat(127)))
            .collect::<Vec<_>>();
        let mut input = begin(&path, json!(protocols));
        input["headers"] = json!({
            "x-first": "a".repeat(8192),
            "x-second": "b".repeat(8192),
            "x-third": "c".repeat(8192),
            "x-fourth": "d".repeat(8000),
        });
        let envelope = json!({"id":u32::MAX,"method":"preview_ws_begin","params":input});
        assert!(envelope.to_string().len() <= BEGIN_REQUEST_BYTES);
        assert!(Request::parse(Method::Begin, input).is_ok());
        let stream = json!({"stream_id":Uuid::from_u128(4)});
        assert!(matches!(
            Request::parse(Method::Read, stream.clone()),
            Ok(Request::Read { .. })
        ));
        assert!(matches!(
            Request::parse(Method::Cancel, stream.clone()),
            Ok(Request::Cancel { .. })
        ));
        let mut extra = stream;
        extra["path"] = json!("/");
        assert!(Request::parse(Method::Read, extra.clone()).is_err());
        assert!(Request::parse(Method::Cancel, extra).is_err());
    }

    #[test]
    fn preview_app_socket_max_message_fits_both_control_envelopes() {
        let encoded = STANDARD.encode(vec![42; MESSAGE_BYTES]);
        let input = write(&encoded, json!(true));
        let envelope = json!({"id":u32::MAX,"method":"preview_ws_write","params":input});
        assert!(envelope.to_string().len() <= WRITE_REQUEST_BYTES);
        let Request::Write { payload, .. } = Request::parse(Method::Write, input).unwrap() else {
            panic!("expected a max write");
        };
        assert_eq!(payload.len(), MESSAGE_BYTES);
        let output = json!({"id":u32::MAX,"result":Reply::Data(payload).value()});
        assert!(output.to_string().len() <= RESPONSE_BYTES);
        let too_big = STANDARD.encode(vec![42; MESSAGE_BYTES + 1]);
        assert!(Request::parse(Method::Write, write(&too_big, json!(true))).is_err());
        assert!(Payload::new(Message::Binary(vec![0; MESSAGE_BYTES + 1])).is_none());
    }
}
