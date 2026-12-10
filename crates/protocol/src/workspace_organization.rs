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
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Item {
    Workspace {
        #[serde(deserialize_with = "id")]
        workspace_id: Uuid,
    },
    Group {
        #[serde(deserialize_with = "id")]
        group_id: Uuid,
    },
    Ungrouped,
}
fn required_item<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Item>, D::Error> {
    Option::<Item>::deserialize(d)
}
fn projection<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let value = String::deserialize(d)?;
    if value.len() != 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(serde::de::Error::custom("invalid projection"));
    }
    Ok(value)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectedItem {
    pub workspace_id: Uuid,
    pub member_ids: Vec<Uuid>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceFact {
    pub workspace_id: Uuid,
    pub repo_key: Option<String>,
    pub worktree_key: Option<String>,
    pub is_main: Option<bool>,
    pub representative: bool,
    pub branch: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Container {
    pub group_id: Option<Uuid>,
    pub items: Vec<Uuid>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Items {
    pub expected_projection: String,
    pub items: Vec<ProjectedItem>,
    pub workspaces: Vec<WorkspaceFact>,
    pub order: Vec<Item>,
    pub containers: Vec<Container>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    CreateGroupForItem {
        #[serde(deserialize_with = "id")]
        group_id: Uuid,
        #[serde(deserialize_with = "label")]
        label: String,
        #[serde(deserialize_with = "id")]
        workspace_id: Uuid,
        #[serde(deserialize_with = "projection")]
        expected_projection: String,
    },
    SetItemMembership {
        #[serde(deserialize_with = "id")]
        workspace_id: Uuid,
        #[serde(deserialize_with = "destination")]
        destination: Option<Destination>,
        #[serde(deserialize_with = "projection")]
        expected_projection: String,
    },
    MoveItemBefore {
        item: Item,
        #[serde(deserialize_with = "required_item")]
        before: Option<Item>,
        #[serde(deserialize_with = "projection")]
        expected_projection: String,
    },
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
    CreateGroupForItem,
    SetItemMembership,
    MoveItemBefore,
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
    pub fn identity(&self) -> (Op, Option<Uuid>) {
        match self {
            Self::CreateGroupForItem { group_id, .. } => (Op::CreateGroupForItem, Some(*group_id)),
            Self::SetItemMembership { workspace_id, .. } => {
                (Op::SetItemMembership, Some(*workspace_id))
            }
            Self::MoveItemBefore { item, .. } => (
                Op::MoveItemBefore,
                match item {
                    Item::Workspace { workspace_id } => Some(*workspace_id),
                    Item::Group { group_id } => Some(*group_id),
                    Item::Ungrouped => None,
                },
            ),
            Self::RenameWorkspace { workspace_id, .. } => {
                (Op::RenameWorkspace, Some(*workspace_id))
            }
            Self::CreateGroup { group_id, .. } => (Op::CreateGroup, Some(*group_id)),
            Self::RenameGroup { group_id, .. } => (Op::RenameGroup, Some(*group_id)),
            Self::SetMembership { workspace_id, .. } => (Op::SetMembership, Some(*workspace_id)),
            Self::DeleteGroup { group_id, .. } => (Op::DeleteGroup, Some(*group_id)),
            Self::SetCollapsed { group_id, .. } => (Op::SetCollapsed, Some(*group_id)),
            Self::MoveWorkspace { workspace_id, .. } => (Op::MoveWorkspace, Some(*workspace_id)),
            Self::MoveGroup { group_id, .. } => (Op::MoveGroup, Some(*group_id)),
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
#[serde(
    tag = "status",
    rename_all = "snake_case",
    deny_unknown_fields,
    try_from = "RawReply"
)]
pub enum Reply {
    Ok {
        op: Op,
        result: ChangeResult,
        #[serde(deserialize_with = "optional_id")]
        target_id: Option<Uuid>,
    },
    Rejected {
        code: Rejection,
    },
    OutcomeUnknown {},
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
enum RawReply {
    Ok {
        op: Op,
        result: ChangeResult,
        #[serde(deserialize_with = "optional_id")]
        target_id: Option<Uuid>,
    },
    Rejected {
        code: Rejection,
    },
    OutcomeUnknown {},
}
impl TryFrom<RawReply> for Reply {
    type Error = &'static str;
    fn try_from(value: RawReply) -> Result<Self, Self::Error> {
        match value {
            RawReply::Ok {
                op,
                result,
                target_id,
            } if target_id.is_some() || op == Op::MoveItemBefore => Ok(Self::Ok {
                op,
                result,
                target_id,
            }),
            RawReply::Ok { .. } => Err("null target is only valid for move_item_before"),
            RawReply::Rejected { code } => Ok(Self::Rejected { code }),
            RawReply::OutcomeUnknown {} => Ok(Self::OutcomeUnknown {}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn item_requests_and_nullable_reply_are_strict() {
        let group = "7e4d80d0-5979-4bd7-971a-99dccf0e128f";
        let projection = "a".repeat(64);
        let req = json!({"op":"move_item_before","item":{"kind":"ungrouped"},"before":{"kind":"group","group_id":group},"expected_projection":projection});
        let parsed = serde_json::from_value::<Request>(req.clone()).unwrap();
        assert_eq!(parsed.identity(), (Op::MoveItemBefore, None));
        let mut missing = req.clone();
        missing.as_object_mut().unwrap().remove("before");
        assert!(serde_json::from_value::<Request>(missing).is_err());
        let mut bad = req;
        bad["expected_projection"] = json!("A".repeat(64));
        assert!(serde_json::from_value::<Request>(bad).is_err());
        assert!(
            serde_json::from_value::<Reply>(
                json!({"status":"ok","op":"create_group","result":"changed","target_id":null})
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<Reply>(
                json!({"status":"ok","op":"move_item_before","result":"changed","target_id":null})
            )
            .is_ok()
        );
    }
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
            target_id: Some(group_id),
        };
        assert_eq!(
            serde_json::from_value::<Reply>(serde_json::to_value(&reply).unwrap()).unwrap(),
            reply
        );
    }
}
