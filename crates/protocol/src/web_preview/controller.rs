//! Commands on the ordinary controller socket for managed preview helpers.
use super::probe::Proof;
use crate::{json as wire, pane_invocation::parse_id};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::Value;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Bind,
    Probe,
    Start,
    Stop,
}

impl Method {
    pub fn parse(method: &str) -> Option<Self> {
        match method {
            "preview_helper_bind" => Some(Self::Bind),
            "preview_helper_probe" => Some(Self::Probe),
            "preview_helper_start" => Some(Self::Start),
            "preview_helper_stop" => Some(Self::Stop),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RemoteView {
    pub machine_id: Uuid,
    pub scope_id: Uuid,
    pub connection_id: Uuid,
    pub view_id: Uuid,
}

impl RemoteView {
    fn parse(value: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = value else {
            return Err(wire::Error::InvalidJson);
        };
        let mut id = |name| {
            fields
                .remove(name)
                .and_then(|value| parse_id(value.as_str()?))
                .ok_or(wire::Error::InvalidJson)
        };
        let remote = Self {
            machine_id: id("machine_id")?,
            scope_id: id("scope_id")?,
            connection_id: id("connection_id")?,
            view_id: id("view_id")?,
        };
        if !fields.is_empty() {
            return Err(wire::Error::InvalidJson);
        }
        Ok(remote)
    }
}

/// Authenticates the relationship between two WS connections. It is not a
/// browser PC proof and does not confer permission to start a helper.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ViewerBinding([u8; 32]);

impl std::fmt::Debug for ViewerBinding {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ViewerBinding([redacted])")
    }
}

impl ViewerBinding {
    pub fn new(secret: [u8; 32]) -> Self {
        Self(secret)
    }

    pub fn parse(value: Value) -> wire::Result<Self> {
        let encoded = value
            .as_str()
            .filter(|text| text.len() == 43)
            .ok_or(wire::Error::InvalidJson)?;
        let mut bytes = [0; 32];
        if URL_SAFE_NO_PAD.decode_slice(encoded, &mut bytes).ok() != Some(bytes.len()) {
            return Err(wire::Error::InvalidJson);
        }
        Ok(Self::new(bytes))
    }

    pub fn bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn encode(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.0)
    }
}

pub enum Request {
    Bind {
        remote: RemoteView,
    },
    Probe {
        viewer_id: Uuid,
        remote: Option<RemoteView>,
    },
    Start {
        viewer_id: Uuid,
        remote: Option<RemoteView>,
        proof: Option<Proof>,
    },
    Stop {
        viewer_id: Uuid,
        remote: Option<RemoteView>,
    },
}

impl Request {
    pub fn parse(method: Method, params: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = params else {
            return Err(wire::Error::InvalidJson);
        };
        let remote = fields.remove("remote").map(RemoteView::parse).transpose()?;
        let request = match method {
            Method::Bind => Self::Bind {
                remote: remote.ok_or(wire::Error::InvalidJson)?,
            },
            _ => {
                let viewer_id = fields
                    .remove("viewer_id")
                    .and_then(|value| parse_id(value.as_str()?))
                    .ok_or(wire::Error::InvalidJson)?;
                match method {
                    Method::Probe => Self::Probe { viewer_id, remote },
                    Method::Start => Self::Start {
                        viewer_id,
                        remote,
                        proof: fields.remove("proof").map(Proof::parse).transpose()?,
                    },
                    Method::Stop => Self::Stop { viewer_id, remote },
                    Method::Bind => unreachable!("binding does not take a viewer ID"),
                }
            }
        };
        if !fields.is_empty() {
            return Err(wire::Error::InvalidJson);
        }
        Ok(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const VIEW: Uuid = Uuid::from_u128(1);
    const ID: Uuid = Uuid::from_u128(2);

    #[test]
    fn controller_methods_are_distinct_from_the_helper_lease() {
        assert_eq!(Method::parse("preview_helper_probe"), Some(Method::Probe));
        assert_eq!(Method::parse("preview_helper_start"), Some(Method::Start));
        assert_eq!(Method::parse("preview_helper_stop"), Some(Method::Stop));
        assert!(Method::parse("preview_helper_attach").is_none());
        assert!(Method::parse("preview.helper_start").is_none());
    }

    #[test]
    fn exact_requests_only_accept_a_proof_where_it_can_be_used() {
        let params = json!({"viewer_id":VIEW});
        assert!(
            matches!(Request::parse(Method::Probe, params.clone()), Ok(Request::Probe { viewer_id, remote: None }) if viewer_id == VIEW)
        );
        assert!(
            matches!(Request::parse(Method::Stop, params.clone()), Ok(Request::Stop { viewer_id, remote: None }) if viewer_id == VIEW)
        );
        assert!(matches!(
            Request::parse(Method::Start, params),
            Ok(Request::Start {
                viewer_id: VIEW,
                remote: None,
                proof: None
            })
        ));
        let correct = json!({"id":ID,"secret":"A".repeat(43)});
        let params = json!({"viewer_id":VIEW,"proof":correct});
        assert!(
            matches!(Request::parse(Method::Start, params.clone()), Ok(Request::Start { viewer_id: VIEW, remote: None, proof: Some(proof) }) if proof.id == ID && proof.secret() == &[0; 32])
        );
        for method in [Method::Probe, Method::Stop] {
            assert!(Request::parse(method, params.clone()).is_err());
        }
        for invalid in [
            Value::Null,
            json!({"id":ID}),
            json!({"id":ID, "secret":"bad"}),
            json!({"id":Uuid::nil(),"secret":"A".repeat(43)}),
        ] {
            assert!(
                Request::parse(Method::Start, json!({"viewer_id":VIEW,"proof":invalid})).is_err()
            );
        }
        for method in [Method::Probe, Method::Start, Method::Stop] {
            for invalid in [
                json!({}),
                json!({"viewer_id":Uuid::nil()}),
                json!({"viewer_id":"AAAAAAAA-AAAA-AAAA-AAAA-AAAAAAAAAAAA"}),
                json!({"viewer_id":VIEW,"extra":true}),
            ] {
                assert!(Request::parse(method, invalid).is_err());
            }
        }
    }
    #[test]
    fn remote_binding_uses_the_browser_view_and_an_exact_machine_scope() {
        let remote =
            json!({"machine_id": ID, "scope_id": ID, "connection_id": ID, "view_id": VIEW});
        assert_eq!(Method::parse("preview_helper_bind"), Some(Method::Bind));
        assert!(matches!(
            Request::parse(Method::Bind, json!({"remote":remote})),
            Ok(Request::Bind { remote }) if remote.view_id == VIEW && remote.scope_id == ID && remote.connection_id == ID && remote.machine_id == ID
        ));
        assert!(Request::parse(Method::Bind, json!({"remote":remote,"viewer_id":VIEW})).is_err());
        assert!(Request::parse(Method::Bind, json!({"viewer_id":VIEW})).is_err());
        for method in [Method::Probe, Method::Start, Method::Stop] {
            assert!(Request::parse(method, json!({"remote":remote})).is_err());
            assert!(Request::parse(method, json!({"remote":remote,"viewer_id":VIEW})).is_ok());
            for (field, invalid) in [
                ("scope_id", json!(Uuid::nil())),
                (
                    "view_id",
                    json!(Uuid::from_u128(0xaaa).to_string().to_uppercase()),
                ),
                ("machine_id", Value::Null),
                ("unrelated", json!(true)),
            ] {
                let mut stale = remote.clone();
                stale[field] = invalid;
                assert!(Request::parse(method, json!({"remote":stale,"viewer_id":VIEW})).is_err());
            }
        }
    }

    #[test]
    fn viewer_binding_accepts_only_the_canonical_secret_string() {
        let binding = ViewerBinding::new([255; 32]);
        assert_eq!(
            ViewerBinding::parse(json!(binding.encode()))
                .unwrap()
                .bytes(),
            binding.bytes()
        );
        for value in [
            json!("+///"),
            json!("A".repeat(42)),
            json!(format!("{}A=", "A".repeat(42))),
            json!(format!("{}B", "A".repeat(42))),
            json!({"id": ID, "secret": binding.encode()}),
        ] {
            assert!(ViewerBinding::parse(value).is_err());
        }
    }
}
