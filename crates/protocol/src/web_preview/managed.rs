//! Bridge-only management of an already bound preview viewer.
use super::{Target, controller::ViewerBinding, parse_id, wire};
use serde_json::{Value, json};
use uuid::Uuid;

pub const SELECT: &str = "preview_helper_select";
pub const BINDING_RETIRED: &str = "preview_binding_retired";

#[derive(Clone, Copy)]
pub struct Select {
    pub view_id: Uuid,
    pub viewer_id: Uuid,
    pub binding: ViewerBinding,
}

impl Select {
    pub fn parse(value: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = value else {
            return Err(wire::Error::InvalidJson);
        };
        let mut id = |key| {
            fields
                .remove(key)
                .and_then(|value| parse_id(value.as_str()?))
                .ok_or(wire::Error::InvalidJson)
        };
        let view_id = id("view_id")?;
        let viewer_id = id("viewer_id")?;
        let binding =
            ViewerBinding::parse(fields.remove("binding").ok_or(wire::Error::InvalidJson)?)?;
        if !fields.is_empty() {
            return Err(wire::Error::InvalidJson);
        }
        Ok(Self {
            view_id,
            viewer_id,
            binding,
        })
    }

    pub fn value(self) -> Value {
        json!({"view_id": self.view_id, "viewer_id": self.viewer_id, "binding": self.binding.encode()})
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Description {
    pub target: Target,
    pub viewer_id: Uuid,
    pub origin: String,
}

impl Description {
    pub fn value(&self) -> Value {
        json!({
            "workspace_id":self.target.workspace_id,
            "pane_id":self.target.pane_id,
            "run_id":self.target.run_id,
            "viewer_id":self.viewer_id,
            "origin":self.origin,
        })
    }

    pub fn parse(value: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = value else {
            return Err(wire::Error::InvalidJson);
        };
        let target = Target::extract(&mut fields)?;
        let viewer_id = fields
            .remove("viewer_id")
            .and_then(|value| parse_id(value.as_str()?))
            .ok_or(wire::Error::InvalidJson)?;
        let origin = fields
            .remove("origin")
            .and_then(|value| value.as_str().map(ToOwned::to_owned))
            .filter(|origin| super::helper::origin_text_valid(origin))
            .ok_or(wire::Error::InvalidJson)?;
        if !fields.is_empty() {
            return Err(wire::Error::InvalidJson);
        }
        Ok(Self {
            target,
            viewer_id,
            origin,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_selection_requires_both_ids_and_does_not_echo_binding_in_description() {
        let view_id = Uuid::from_u128(1);
        let viewer_id = Uuid::from_u128(2);
        let selection = Select {
            view_id,
            viewer_id,
            binding: ViewerBinding::new([7; 32]),
        };
        let value = selection.value();
        let parsed = Select::parse(value.clone()).unwrap();
        assert_eq!(parsed.view_id, view_id);
        assert_eq!(parsed.viewer_id, viewer_id);
        assert_eq!(parsed.binding.bytes(), &[7; 32]);
        let mut missing = value;
        missing.as_object_mut().unwrap().remove("view_id");
        assert!(Select::parse(missing).is_err());
        let description = Description {
            viewer_id,
            target: Target {
                workspace_id: Uuid::from_u128(3),
                pane_id: Uuid::from_u128(4),
                run_id: Uuid::from_u128(5),
            },
            origin: "http://127.0.0.1:7780".to_owned(),
        };
        let output = description.value();
        assert!(output.get("binding").is_none());
        assert_eq!(Description::parse(output).unwrap(), description);
    }
}
