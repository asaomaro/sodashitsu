//! Strict local workspace organization requests and replies.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

pub const PATH: &str = "/api/v1/workspace-organization";
pub const MAX_BODY_BYTES: usize = 512 * 1024;
pub const MAX_MEMBER_IDS: usize = 8192;
pub const MAX_LABEL_BYTES: usize = 16 * 1024;
fn id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Uuid, D::Error> {
    let value = String::deserialize(d)?;
    crate::pane_invocation::parse_id(&value)
        .ok_or_else(|| serde::de::Error::custom("invalid canonical id"))
}
fn optional_id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Uuid>, D::Error> {
    Option::<String>::deserialize(d)?
        .map(|s| {
            crate::pane_invocation::parse_id(&s)
                .ok_or_else(|| serde::de::Error::custom("invalid canonical id"))
        })
        .transpose()
}
fn members<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Uuid>, D::Error> {
    let strings = Vec::<String>::deserialize(d)?;
    if strings.len() > MAX_MEMBER_IDS {
        return Err(serde::de::Error::custom("member budget"));
    }
    let ids: Vec<Uuid> = strings
        .iter()
        .map(|s| {
            crate::pane_invocation::parse_id(s)
                .ok_or_else(|| serde::de::Error::custom("invalid canonical id"))
        })
        .collect::<Result<_, _>>()?;
    if ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        return Err(serde::de::Error::custom("duplicate member"));
    }
    Ok(ids)
}
fn label<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let s = String::deserialize(d)?;
    if s.len() > MAX_LABEL_BYTES || s.contains('\0') {
        return Err(serde::de::Error::custom("invalid label"));
    }
    Ok(s)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Previous,
    Next,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Destination {
    #[serde(deserialize_with = "id")]
    pub group_id: Uuid,
    #[serde(deserialize_with = "label")]
    pub expected_label: String,
}
fn destination<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Destination>, D::Error> {
    Option::deserialize(d)
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    RenameWorkspace {
        #[serde(deserialize_with = "id")]
        workspace_id: Uuid,
        #[serde(deserialize_with = "label")]
        expected_label: String,
        #[serde(deserialize_with = "optional_id")]
        expected_group_id: Option<Uuid>,
        #[serde(deserialize_with = "label")]
        label: String,
    },
    CreateGroup {
        #[serde(deserialize_with = "id")]
        group_id: Uuid,
        #[serde(deserialize_with = "label")]
        label: String,
    },
    RenameGroup {
        #[serde(deserialize_with = "id")]
        group_id: Uuid,
        #[serde(deserialize_with = "label")]
        expected_label: String,
        #[serde(deserialize_with = "label")]
        label: String,
    },
    SetMembership {
        #[serde(deserialize_with = "id")]
        workspace_id: Uuid,
        #[serde(deserialize_with = "optional_id")]
        expected_group_id: Option<Uuid>,
        #[serde(deserialize_with = "destination")]
        destination: Option<Destination>,
    },
    DeleteGroup {
        #[serde(deserialize_with = "id")]
        group_id: Uuid,
        #[serde(deserialize_with = "label")]
        expected_label: String,
        #[serde(deserialize_with = "members")]
        expected_member_ids: Vec<Uuid>,
    },
    SetCollapsed {
        #[serde(deserialize_with = "id")]
        group_id: Uuid,
        expected_collapsed: bool,
        collapsed: bool,
    },
    MoveWorkspace {
        #[serde(deserialize_with = "id")]
        workspace_id: Uuid,
        #[serde(deserialize_with = "optional_id")]
        expected_group_id: Option<Uuid>,
        direction: Direction,
        #[serde(deserialize_with = "optional_id")]
        expected_neighbor_id: Option<Uuid>,
    },
    MoveGroup {
        #[serde(deserialize_with = "id")]
        group_id: Uuid,
        direction: Direction,
        #[serde(deserialize_with = "optional_id")]
        expected_neighbor_id: Option<Uuid>,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    RenameWorkspace,
    CreateGroup,
    RenameGroup,
    SetMembership,
    DeleteGroup,
    SetCollapsed,
    MoveWorkspace,
    MoveGroup,
}
impl Request {
    pub fn identity(&self) -> (Op, Uuid) {
        match self {
            Self::RenameWorkspace { workspace_id, .. } => (Op::RenameWorkspace, *workspace_id),
            Self::CreateGroup { group_id, .. } => (Op::CreateGroup, *group_id),
            Self::RenameGroup { group_id, .. } => (Op::RenameGroup, *group_id),
            Self::SetMembership { workspace_id, .. } => (Op::SetMembership, *workspace_id),
            Self::DeleteGroup { group_id, .. } => (Op::DeleteGroup, *group_id),
            Self::SetCollapsed { group_id, .. } => (Op::SetCollapsed, *group_id),
            Self::MoveWorkspace { workspace_id, .. } => (Op::MoveWorkspace, *workspace_id),
            Self::MoveGroup { group_id, .. } => (Op::MoveGroup, *group_id),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeResult {
    Changed,
    Unchanged,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rejection {
    InvalidInput,
    Unauthorized,
    TargetChanged,
    Busy,
    SaveFailed,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Reply {
    Ok {
        op: Op,
        result: ChangeResult,
        #[serde(deserialize_with = "id")]
        target_id: Uuid,
    },
    Rejected {
        code: Rejection,
    },
    OutcomeUnknown {},
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn workspace_organization_strict_dto_and_budgets() {
        let group = "7e4d80d0-5979-4bd7-971a-99dccf0e128f";
        let valid = json!({"op":"move_group","group_id":group,"direction":"next","expected_neighbor_id":null});
        assert!(serde_json::from_value::<Request>(valid.clone()).is_ok());
        let mut missing = valid.clone();
        missing
            .as_object_mut()
            .unwrap()
            .remove("expected_neighbor_id");
        assert!(serde_json::from_value::<Request>(missing).is_err());
        let mut extra = valid.clone();
        extra["extra"] = json!(true);
        assert!(serde_json::from_value::<Request>(extra).is_err());
        let mut upper = valid;
        upper["group_id"] = json!(group.to_uppercase());
        assert!(serde_json::from_value::<Request>(upper).is_err());
        let duplicate = json!({"op":"delete_group","group_id":group,"expected_label":"","expected_member_ids":[group,group]});
        assert!(serde_json::from_value::<Request>(duplicate).is_err());
        let long =
            json!({"op":"create_group","group_id":group,"label":"x".repeat(MAX_LABEL_BYTES + 1)});
        assert!(serde_json::from_value::<Request>(long).is_err());
        let ids: Vec<String> = (1..=MAX_MEMBER_IDS)
            .map(|n| Uuid::from_u128(n as u128).to_string())
            .collect();
        let mut maximum = json!({"op":"delete_group","group_id":group,"expected_label":"","expected_member_ids":ids});
        assert!(serde_json::from_value::<Request>(maximum.clone()).is_ok());
        maximum["expected_member_ids"]
            .as_array_mut()
            .unwrap()
            .push(json!(
                Uuid::from_u128((MAX_MEMBER_IDS + 1) as u128).to_string()
            ));
        assert!(serde_json::from_value::<Request>(maximum).is_err());
        let group_id = Uuid::parse_str(group).unwrap();
        let reply = Reply::Ok {
            op: Op::CreateGroup,
            result: ChangeResult::Changed,
            target_id: group_id,
        };
        assert_eq!(
            serde_json::from_value::<Reply>(serde_json::to_value(&reply).unwrap()).unwrap(),
            reply
        );
    }
}
