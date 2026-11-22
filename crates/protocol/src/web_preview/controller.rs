//! Commands on the ordinary controller socket for managed preview helpers.
use super::probe::Proof;
use crate::{json as wire, pane_invocation::parse_id};
use serde_json::Value;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Probe,
    Start,
    Stop,
}

impl Method {
    pub fn parse(method: &str) -> Option<Self> {
        match method {
            "preview_helper_probe" => Some(Self::Probe),
            "preview_helper_start" => Some(Self::Start),
            "preview_helper_stop" => Some(Self::Stop),
            _ => None,
        }
    }
}

pub enum Request {
    Probe {
        viewer_id: Uuid,
    },
    Start {
        viewer_id: Uuid,
        proof: Option<Proof>,
    },
    Stop {
        viewer_id: Uuid,
    },
}

impl Request {
    pub fn parse(method: Method, params: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = params else {
            return Err(wire::Error::InvalidJson);
        };
        let viewer_id = fields
            .remove("viewer_id")
            .and_then(|value| parse_id(value.as_str()?))
            .ok_or(wire::Error::InvalidJson)?;
        let request = match method {
            Method::Probe => Self::Probe { viewer_id },
            Method::Start => Self::Start {
                viewer_id,
                proof: fields.remove("proof").map(Proof::parse).transpose()?,
            },
            Method::Stop => Self::Stop { viewer_id },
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
            matches!(Request::parse(Method::Probe, params.clone()), Ok(Request::Probe { viewer_id }) if viewer_id == VIEW)
        );
        assert!(
            matches!(Request::parse(Method::Stop, params.clone()), Ok(Request::Stop { viewer_id }) if viewer_id == VIEW)
        );
        assert!(matches!(
            Request::parse(Method::Start, params),
            Ok(Request::Start {
                viewer_id: VIEW,
                proof: None
            })
        ));
        let correct = json!({"id":ID,"secret":"A".repeat(43)});
        let params = json!({"viewer_id":VIEW,"proof":correct});
        assert!(
            matches!(Request::parse(Method::Start, params.clone()), Ok(Request::Start { viewer_id: VIEW, proof: Some(proof) }) if proof.id == ID && proof.secret() == &[0; 32])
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
}
