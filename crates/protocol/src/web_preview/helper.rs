//! Management requests from the browser PC's preview helper.
use super::{Target, parse_id, wire};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

pub const ATTACH: &str = "preview_helper_attach";
pub const RENEW: &str = "preview_helper_renew";
pub const REQUEST_BYTES: usize = 512;
pub const RESPONSE_BYTES: usize = 1024;
pub const ORIGIN_BYTES: usize = 288;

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

/// Shape of a management WebSocket Origin. The HTTP ingress also checks its
/// actual URL authority and that it belongs to the admitted connection.
pub fn origin_text_valid(value: &str) -> bool {
    let Some((scheme, authority)) = value.split_once("://") else {
        return false;
    };
    value.len() <= ORIGIN_BYTES
        && matches!(scheme, "http" | "https")
        && !authority.is_empty()
        && !authority.ends_with(':')
        && authority
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".-:[]".contains(&byte))
}

impl Lease {
    pub fn parse(params: Value) -> wire::Result<Self> {
        let Request::Renew(lease) = Request::parse(Method::Renew, params)? else {
            return Err(wire::Error::InvalidJson);
        };
        Ok(lease)
    }
}

impl Attached {
    pub fn parse(response: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = response else {
            return Err(wire::Error::InvalidJson);
        };
        let Some(Value::String(origin)) = fields.remove("origin") else {
            return Err(wire::Error::InvalidJson);
        };
        if !origin_text_valid(&origin) {
            return Err(wire::Error::InvalidJson);
        }
        let Some(Value::Object(mut target)) = fields.remove("target") else {
            return Err(wire::Error::InvalidJson);
        };
        let target = if target.len() == 3 {
            Target::extract(&mut target)?
        } else {
            return Err(wire::Error::InvalidJson);
        };
        Ok(Self {
            lease: Lease::parse(Value::Object(fields))?,
            target,
            origin,
        })
    }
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
    fn helper_ready_requires_the_exact_current_ids_and_a_management_origin() {
        let lease = Lease {
            helper_id: Uuid::from_u128(1),
            viewer_id: Uuid::from_u128(2),
        };
        let target = Target {
            workspace_id: Uuid::from_u128(3),
            pane_id: Uuid::from_u128(4),
            run_id: Uuid::from_u128(5),
        };
        let ready = Attached {
            lease,
            target,
            origin: "https://[::1]:8443".to_owned(),
        };
        let value = json!(ready);
        assert_eq!(Attached::parse(value.clone()).unwrap(), ready);
        for origin in [
            "null",
            "file://example.test",
            "https://user@example.test",
            "https://example.test/",
            "https://ex ample.test",
        ] {
            let mut influenced = value.clone();
            influenced["origin"] = json!(origin);
            assert!(Attached::parse(influenced).is_err());
        }
        let mut excess = value;
        excess["target"]["origin"] = json!("https://extra.test");
        assert!(Attached::parse(excess).is_err());
    }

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
