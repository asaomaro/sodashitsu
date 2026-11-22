//! The viewer operations address a current pane and a browser-owned view.
use super::{Target, controller::ViewerBinding, parse_id, wire};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

pub const MAX_VIEWERS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Watch,
    Unwatch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    pub target: Target,
    pub view_id: Uuid,
    pub expected_viewer: Option<Uuid>,
    pub binding: Option<ViewerBinding>,
}

impl Request {
    pub fn parse(method: Method, params: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = params else {
            return Err(wire::Error::InvalidJson);
        };
        let target = Target::extract(&mut fields)?;
        let id = |value: Value| {
            value
                .as_str()
                .and_then(parse_id)
                .ok_or(wire::Error::InvalidJson)
        };
        let view_id = id(fields.remove("view_id").ok_or(wire::Error::InvalidJson)?)?;
        let expected_viewer = fields.remove("expected_viewer").map(id).transpose()?;
        let binding = fields
            .remove("binding")
            .map(ViewerBinding::parse)
            .transpose()?;
        if binding.is_some() && method != Method::Watch {
            return Err(wire::Error::InvalidJson);
        }
        if !fields.is_empty() {
            return Err(wire::Error::InvalidJson);
        }
        Ok(Self {
            method,
            target,
            view_id,
            expected_viewer,
            binding,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Viewer {
    pub id: Uuid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Response {
    Watching {
        viewer_id: Uuid,
        helper_connected: bool,
    },
    Unwatched(bool),
}

impl Response {
    pub fn value(self) -> Value {
        match self {
            Self::Watching {
                viewer_id,
                helper_connected,
            } => json!({"viewer_id":viewer_id,"helper_connected":helper_connected}),
            Self::Unwatched(removed) => json!({"removed":removed}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewer_requests_accept_only_current_target_view_and_exact_expected_id() {
        let mut value = json!({
            "workspace_id":Uuid::from_u128(1), "pane_id":Uuid::from_u128(2),
            "run_id":Uuid::from_u128(3), "view_id":Uuid::from_u128(4),
        });
        let watch = Request::parse(Method::Watch, value.clone()).unwrap();
        assert_eq!(watch.view_id, Uuid::from_u128(4));
        assert!(watch.expected_viewer.is_none());
        value["expected_viewer"] = json!(Uuid::from_u128(5));
        let unwatch = Request::parse(Method::Unwatch, value.clone()).unwrap();
        assert_eq!(unwatch.expected_viewer, Some(Uuid::from_u128(5)));
        value["origin"] = json!("https://example.invalid");
        assert!(Request::parse(Method::Watch, value.clone()).is_err());
        value.as_object_mut().unwrap().remove("origin");
        value["expected_viewer"] = Value::Null;
        assert!(Request::parse(Method::Watch, value.clone()).is_err());
        value.as_object_mut().unwrap().remove("expected_viewer");
        value["view_id"] = json!(Uuid::nil());
        assert!(Request::parse(Method::Unwatch, value).is_err());
    }
    #[test]
    fn only_watch_accepts_a_canonical_managed_binding() {
        let mut value = json!({
            "workspace_id":Uuid::from_u128(1), "pane_id":Uuid::from_u128(2),
            "run_id":Uuid::from_u128(3), "view_id":Uuid::from_u128(4),
            "binding":ViewerBinding::new([8; 32]).encode(),
        });
        assert_eq!(
            Request::parse(Method::Watch, value.clone())
                .unwrap()
                .binding
                .unwrap()
                .bytes(),
            &[8; 32]
        );
        assert!(Request::parse(Method::Unwatch, value.clone()).is_err());
        value["binding"] = json!({"secret":"invalid"});
        assert!(Request::parse(Method::Watch, value).is_err());
    }
}
