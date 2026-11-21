//! Management requests from the browser PC's preview helper.
use super::{Target, parse_id, wire};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

pub const ATTACH: &str = "preview_helper_attach";
pub const RENEW: &str = "preview_helper_renew";
pub const REQUEST_BYTES: usize = 512;
pub const RESPONSE_BYTES: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Attach,
    Renew,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Attach { viewer_id: Uuid },
    Renew(Lease),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Lease {
    pub helper_id: Uuid,
    pub viewer_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Attached {
    #[serde(flatten)]
    pub lease: Lease,
    pub target: Target,
    pub origin: String,
}

impl Request {
    pub fn parse(method: Method, params: Value) -> wire::Result<Self> {
        let Value::Object(fields) = params else {
            return Err(wire::Error::InvalidJson);
        };
        let id = |key| {
            fields
                .get(key)
                .and_then(Value::as_str)
                .and_then(parse_id)
                .ok_or(wire::Error::InvalidJson)
        };
        let viewer_id = id("viewer_id")?;
        match method {
            Method::Attach if fields.len() == 1 => Ok(Self::Attach { viewer_id }),
            Method::Renew if fields.len() == 2 => Ok(Self::Renew(Lease {
                helper_id: id("helper_id")?,
                viewer_id,
            })),
            _ => Err(wire::Error::InvalidJson),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn helper_requests_require_only_canonical_named_ids() {
        let viewer_id = Uuid::from_u128(1);
        let helper_id = Uuid::from_u128(2);
        assert_eq!(
            Request::parse(Method::Attach, json!({"viewer_id":viewer_id})).unwrap(),
            Request::Attach { viewer_id }
        );
        assert_eq!(
            Request::parse(
                Method::Renew,
                json!({"viewer_id":viewer_id,"helper_id":helper_id})
            )
            .unwrap(),
            Request::Renew(Lease {
                viewer_id,
                helper_id
            })
        );
        for body in [
            json!({"viewer_id":viewer_id,"origin":"https://example.invalid"}),
            json!({"viewer_id":viewer_id,"port":80}),
            json!({"viewer_id":viewer_id,"helper_id":helper_id}),
            json!({"viewer_id":Uuid::nil()}),
            json!({"viewer_id":"00000000000000000000000000000001"}),
            json!({"viewer_id":null}),
        ] {
            assert!(Request::parse(Method::Attach, body).is_err());
        }
        for body in [
            json!({"viewer_id":viewer_id}),
            json!({"viewer_id":viewer_id,"helper_id":Uuid::nil()}),
            json!({"viewer_id":viewer_id,"helper_id":helper_id,"origin":"http://localhost"}),
        ] {
            assert!(Request::parse(Method::Renew, body).is_err());
        }
    }
}
