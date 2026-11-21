//! Closed control messages for handing a preview bootstrap to its viewer.
use super::{App, helper::Lease, parse_id, preparations::MAX_REQUESTS, wire};
use serde::Serialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

pub const REQUEST_BYTES: usize = 512;
pub const RESPONSE_BYTES: usize = MAX_REQUESTS * 1024;
pub const MAX_LIFETIME_MS: u64 = 30 * 60 * 1000;

const BOOTSTRAP_PATH: &str = "/.soda-preview/bootstrap#";
const TICKET_BYTES: usize = 43;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Ready,
    HelperReadiness,
    ViewReadiness,
    List,
    Get,
    Accept,
    Status,
    Close,
}

impl Method {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "preview_helper_ready" => Self::Ready,
            "preview_helper_readiness" => Self::HelperReadiness,
            "preview_view_readiness" => Self::ViewReadiness,
            "preview_offer_list" => Self::List,
            "preview_offer_get" => Self::Get,
            "preview_view_accept" => Self::Accept,
            "preview_view_status" => Self::Status,
            "preview_view_close" => Self::Close,
            _ => return None,
        })
    }
}

// Both strings contain only the already validated bootstrap location. Avoid
// Debug on types that can carry the fragment capability.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Endpoint {
    origin: String,
    url: String,
    expires_at_ms: u64,
}

impl Endpoint {
    pub fn new(origin: String, url: String, expires_at_ms: u64) -> Option<Self> {
        let authority = origin.strip_prefix("http://p")?;
        let (host, port) = authority.split_once(".localhost:")?;
        if host.len() != 32
            || !host
                .bytes()
                .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
            || port.starts_with('0')
            || !port.bytes().all(|byte| byte.is_ascii_digit())
            || !port.parse::<u16>().is_ok_and(|port| port > 0 && port != 80)
            || expires_at_ms == 0
        {
            return None;
        }
        let ticket = url.strip_prefix(&origin)?.strip_prefix(BOOTSTRAP_PATH)?;
        if ticket.len() != TICKET_BYTES
            || !ticket
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return None;
        }
        Some(Self {
            origin,
            url,
            expires_at_ms,
        })
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn expires_at_ms(&self) -> u64 {
        self.expires_at_ms
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewRequest {
    pub viewer_id: Uuid,
    pub request_id: Uuid,
}

pub enum Request {
    Ready {
        lease: Lease,
        request_id: Uuid,
        endpoint: Endpoint,
    },
    HelperReadiness {
        lease: Lease,
        request_id: Uuid,
        navigation_id: Uuid,
    },
    ViewReadiness {
        view: ViewRequest,
        navigation_id: Uuid,
    },
    List {
        viewer_id: Uuid,
    },
    Get(ViewRequest),
    Accept(ViewRequest),
    Status {
        request_id: Uuid,
    },
    Close(ViewRequest),
}

impl Request {
    pub fn parse(method: Method, params: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = params else {
            return Err(wire::Error::InvalidJson);
        };
        if method == Method::List {
            let viewer_id = id(&mut fields, "viewer_id")?;
            return if fields.is_empty() {
                Ok(Self::List { viewer_id })
            } else {
                Err(wire::Error::InvalidJson)
            };
        }
        let request_id = id(&mut fields, "request_id")?;
        match method {
            Method::Ready => {
                let Some(Value::String(origin)) = fields.remove("origin") else {
                    return Err(wire::Error::InvalidJson);
                };
                let Some(Value::String(url)) = fields.remove("url") else {
                    return Err(wire::Error::InvalidJson);
                };
                let expires_at_ms = fields
                    .remove("expires_at_ms")
                    .and_then(|value| value.as_u64())
                    .ok_or(wire::Error::InvalidJson)?;
                let endpoint =
                    Endpoint::new(origin, url, expires_at_ms).ok_or(wire::Error::InvalidJson)?;
                let lease = Lease::parse(Value::Object(fields))?;
                Ok(Self::Ready {
                    lease,
                    request_id,
                    endpoint,
                })
            }
            Method::HelperReadiness => {
                let navigation_id = id(&mut fields, "navigation_id")?;
                let lease = Lease::parse(Value::Object(fields))?;
                Ok(Self::HelperReadiness {
                    lease,
                    request_id,
                    navigation_id,
                })
            }
            Method::ViewReadiness if fields.len() == 2 => {
                let navigation_id = id(&mut fields, "navigation_id")?;
                let viewer_id = id(&mut fields, "viewer_id")?;
                Ok(Self::ViewReadiness {
                    view: ViewRequest {
                        viewer_id,
                        request_id,
                    },
                    navigation_id,
                })
            }
            Method::Status if fields.is_empty() => Ok(Self::Status { request_id }),
            Method::Get | Method::Accept | Method::Close if fields.len() == 1 => {
                let view = ViewRequest {
                    viewer_id: id(&mut fields, "viewer_id")?,
                    request_id,
                };
                Ok(match method {
                    Method::Get => Self::Get(view),
                    Method::Accept => Self::Accept(view),
                    _ => Self::Close(view),
                })
            }
            _ => Err(wire::Error::InvalidJson),
        }
    }
}

fn id(fields: &mut Map<String, Value>, name: &str) -> wire::Result<Uuid> {
    fields
        .remove(name)
        .and_then(|value| parse_id(value.as_str()?))
        .ok_or(wire::Error::InvalidJson)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ready,
    ViewOpened,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub request_id: Uuid,
    pub app: App,
    pub status: Status,
}

pub enum Reply {
    Ready,
    Readiness(bool),
    ReadRecorded,
    List(Vec<Summary>),
    Offer {
        request_id: Uuid,
        endpoint: Endpoint,
    },
    Accepted(Uuid),
    Status {
        request_id: Uuid,
        accepted: bool,
    },
    Closed,
}

impl Reply {
    pub fn value(self) -> Value {
        match self {
            Self::Ready => json!({"ready":true}),
            Self::Readiness(read) => json!({"read":read}),
            Self::ReadRecorded => json!({"recorded":true}),
            Self::List(offers) => json!({"offers":offers}),
            Self::Offer {
                request_id,
                endpoint,
            } => json!({
                "request_id":request_id,
                "origin":endpoint.origin,
                "url":endpoint.url,
                "expires_at_ms":endpoint.expires_at_ms,
            }),
            Self::Accepted(request_id) => json!({"request_id":request_id,"status":"view_opened"}),
            Self::Status {
                request_id,
                accepted,
            } => {
                let status = if accepted { "view_opened" } else { "pending" };
                json!({"request_id":request_id,"status":status})
            }
            Self::Closed => json!({"removed":true}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        json::Limits,
        web_preview::{Name, State, Target},
    };
    use std::num::NonZeroU16;

    #[test]
    fn preview_readiness_only_accepts_the_current_closed_shapes() {
        let viewer_id = Uuid::from_u128(1);
        let helper_id = Uuid::from_u128(2);
        let request_id = Uuid::from_u128(3);
        let navigation_id = Uuid::from_u128(4);
        let view =
            json!({"viewer_id":viewer_id, "request_id":request_id, "navigation_id":navigation_id});
        let mut report = view.clone();
        report["helper_id"] = json!(helper_id);
        assert!(
            matches!(Request::parse(Method::ViewReadiness, view.clone()), Ok(Request::ViewReadiness { navigation_id: id, .. }) if id == navigation_id)
        );
        assert!(
            matches!(Request::parse(Method::HelperReadiness, report.clone()), Ok(Request::HelperReadiness { navigation_id: id, .. }) if id == navigation_id)
        );
        assert!(Request::parse(Method::HelperReadiness, view.clone()).is_err());
        assert!(Request::parse(Method::ViewReadiness, report.clone()).is_err());
        for (name, value) in [
            ("navigation_id", json!(Uuid::nil())),
            ("url", json!("http://localhost")),
        ] {
            let mut bad = report.clone();
            bad[name] = value;
            assert!(Request::parse(Method::HelperReadiness, bad).is_err());
        }
        assert_eq!(Reply::Readiness(false).value(), json!({"read":false}));
        assert_eq!(Reply::ReadRecorded.value(), json!({"recorded":true}));
    }

    const HOST: &str = "p0123456789abcdef0123456789abcdef.localhost";

    fn location(port: &str) -> String {
        format!("http://{HOST}:{port}")
    }

    fn bootstrap(origin: &str, ticket: &str) -> String {
        format!("{origin}{BOOTSTRAP_PATH}{ticket}")
    }

    fn ticket() -> String {
        "Ab8_-".repeat(8) + "Ab8"
    }

    fn uuid(id: u128) -> Uuid {
        Uuid::from_u128(id)
    }

    #[test]
    fn offers_accept_only_the_canonical_loopback_bootstrap() {
        let origin = location("5173");
        let capability = ticket();
        let url = bootstrap(&origin, &capability);
        let endpoint = Endpoint::new(origin.clone(), url.clone(), 1).unwrap();
        assert_eq!(endpoint.expires_at_ms(), 1);
        for bad_port in ["0", "80", "05173", "65536", "+5173", "-3", ""] {
            let bad = location(bad_port);
            assert!(Endpoint::new(bad.clone(), bootstrap(&bad, &capability), 1).is_none());
        }
        let upper = origin.replace("abcdef", "Abcdef");
        for bad in [
            upper,
            format!("https://{HOST}:5173"),
            "http://127.0.0.1:5173".into(),
        ] {
            assert!(Endpoint::new(bad.clone(), bootstrap(&bad, &capability), 1).is_none());
        }
        for malformed in [
            bootstrap(&location("65535"), &capability),
            bootstrap(&origin, &capability[..42]),
            bootstrap(&origin, &(capability.clone() + "a")),
            bootstrap(&origin, &capability.replace('_', "%")),
            url.replace("#", "?one=1#"),
            url.replace("bootstrap", "another"),
        ] {
            assert!(Endpoint::new(origin.clone(), malformed, 1).is_none());
        }
        assert!(Endpoint::new(origin, url, 0).is_none());
    }

    #[test]
    fn offers_requests_use_exact_ids_and_a_closed_field_set() {
        let origin = location("65535");
        let lease = Lease {
            viewer_id: uuid(1),
            helper_id: uuid(2),
        };
        let request_id = uuid(3);
        let input = json!({
            "viewer_id":lease.viewer_id, "helper_id":lease.helper_id, "request_id":request_id,
            "origin":origin, "url":bootstrap(&origin, &ticket()), "expires_at_ms":u64::MAX,
        });
        let method = Method::parse("preview_helper_ready").unwrap();
        let Request::Ready {
            lease: active,
            request_id: id,
            endpoint,
        } = Request::parse(method, input.clone()).unwrap()
        else {
            panic!("ready operation wasn't decoded");
        };
        assert_eq!(active, lease);
        assert_eq!(id, request_id);
        assert_eq!(endpoint.expires_at_ms(), u64::MAX);
        assert!(
            wire::encode(
                &json!({"id":u32::MAX,"method":"preview_helper_ready","params":input}),
                Limits {
                    output_bytes: REQUEST_BYTES,
                    ..Limits::default()
                },
            )
            .is_ok()
        );
        for (field, value) in [
            ("extra", json!(true)),
            ("expires_at_ms", json!(1.5)),
            ("helper_id", json!(Uuid::nil())),
        ] {
            let mut invalid = input.clone();
            invalid[field] = value;
            assert!(Request::parse(method, invalid).is_err());
        }
        for (name, params) in [
            ("preview_offer_list", json!({"viewer_id":lease.viewer_id})),
            (
                "preview_offer_get",
                json!({"viewer_id":lease.viewer_id,"request_id":request_id}),
            ),
            (
                "preview_view_accept",
                json!({"viewer_id":lease.viewer_id,"request_id":request_id}),
            ),
            ("preview_view_status", json!({"request_id":request_id})),
            (
                "preview_view_close",
                json!({"viewer_id":lease.viewer_id,"request_id":request_id}),
            ),
        ] {
            let method = Method::parse(name).unwrap();
            assert!(Request::parse(method, params.clone()).is_ok(), "{name}");
            let mut invalid = params;
            invalid["url"] = json!("ignored input is forbidden");
            assert!(Request::parse(method, invalid).is_err(), "{name}");
        }
    }

    #[test]
    fn offers_only_the_single_view_response_carries_the_bootstrap() {
        let request_id = uuid(3);
        let app = App {
            id: uuid(4),
            generation: uuid(5),
            target: Target {
                workspace_id: uuid(6),
                pane_id: uuid(7),
                run_id: uuid(8),
            },
            name: Name::parse(&"\0".repeat(80)).unwrap(),
            port: NonZeroU16::new(5173).unwrap(),
            state: State::Registered,
        };
        let current = Summary {
            request_id,
            app,
            status: Status::Ready,
        };
        let list = Reply::List(vec![current; MAX_REQUESTS]).value();
        let encoded = wire::encode(
            &json!({"id":u32::MAX,"result":list}),
            Limits {
                output_bytes: RESPONSE_BYTES,
                max_depth: 8,
                max_nodes: 256,
                ..Limits::default()
            },
        )
        .unwrap();
        assert!(!encoded.contains("\"url\"") && !encoded.contains("\"origin\""));
        assert_eq!(list["offers"].as_array().unwrap().len(), MAX_REQUESTS);
        let origin = location("5173");
        let url = bootstrap(&origin, &ticket());
        let endpoint = Endpoint::new(origin.clone(), url.clone(), 1).unwrap();
        assert_eq!(
            Reply::Offer {
                request_id,
                endpoint
            }
            .value(),
            json!({"request_id":request_id,"origin":origin,"url":url,"expires_at_ms":1}),
        );
        assert_eq!(Reply::Ready.value(), json!({"ready":true}));
        assert_eq!(
            Reply::Status {
                request_id,
                accepted: false
            }
            .value(),
            json!({"request_id":request_id,"status":"pending"})
        );
        assert_eq!(
            Reply::Accepted(request_id).value(),
            json!({"request_id":request_id,"status":"view_opened"})
        );
        assert_eq!(Reply::Closed.value(), json!({"removed":true}));
    }
}
