//! Browser worktree operations. The server rechecks repository and target evidence.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const PATH: &str = "/api/v1/worktree-management";
pub const MAX_BODY_BYTES: usize = 16 * 1024;
fn id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Uuid, D::Error> {
    let value = String::deserialize(d)?;
    crate::pane_invocation::parse_id(&value)
        .ok_or_else(|| serde::de::Error::custom("invalid canonical id"))
}
fn bounded<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let value = String::deserialize(d)?;
    if value.is_empty() || value.len() > 4096 || value.contains('\0') {
        return Err(serde::de::Error::custom("invalid text"));
    }
    Ok(value)
}
fn branch<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let value = bounded(d)?;
    if value.len() > 128 {
        return Err(serde::de::Error::custom("invalid branch"));
    }
    Ok(value)
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    List {
        #[serde(deserialize_with = "id")]
        workspace_id: Uuid,
    },
    Preview {
        #[serde(deserialize_with = "id")]
        workspace_id: Uuid,
        #[serde(deserialize_with = "branch")]
        branch: String,
    },
    Create {
        #[serde(deserialize_with = "id")]
        workspace_id: Uuid,
        #[serde(deserialize_with = "branch")]
        branch: String,
        #[serde(deserialize_with = "bounded")]
        expected_revision: String,
    },
    Remove {
        #[serde(deserialize_with = "id")]
        workspace_id: Uuid,
        #[serde(deserialize_with = "bounded")]
        path: String,
        force: bool,
        #[serde(deserialize_with = "bounded")]
        expected_revision: String,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub path: String,
    pub branch: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rejection {
    InvalidInput,
    Unauthorized,
    TargetChanged,
    NotRepository,
    NoHead,
    BranchInvalid,
    BranchInUse,
    TargetOccupied,
    Dirty,
    Locked,
    NotWorktree,
    MainWorktree,
    Busy,
    Unavailable,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Reply {
    Listed {
        workspace_id: Uuid,
        worktree_root: String,
        repo_name: String,
        suggested_branch: String,
        entries: Vec<Entry>,
        revision: String,
    },
    Previewed {
        workspace_id: Uuid,
        branch: String,
        path: String,
        revision: String,
    },
    Created {
        workspace_id: Uuid,
        path: String,
    },
    Removed {
        workspace_id: Uuid,
        closed_workspace_id: Option<Uuid>,
    },
    Rejected {
        code: Rejection,
    },
    OutcomeUnknown {
        path: Option<String>,
    },
    RemovedCloseUnknown {
        path: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn strict_requests_require_expected_revision_and_canonical_ids() {
        let id = Uuid::from_u128(0x12345678_1234_4234_8234_123456789abc).to_string();
        let body = json!({"op":"remove","workspace_id":id,"path":"/tmp/w","force":false,"expected_revision":"evidence"});
        assert!(serde_json::from_value::<Request>(body.clone()).is_ok());
        let mut missing = body.clone();
        missing.as_object_mut().unwrap().remove("force");
        assert!(serde_json::from_value::<Request>(missing).is_err());
        let mut extra = body.clone();
        extra["extra"] = json!(true);
        assert!(serde_json::from_value::<Request>(extra).is_err());
        let mut upper = body.clone();
        upper["workspace_id"] = json!(id.to_uppercase());
        assert!(serde_json::from_value::<Request>(upper).is_err());
        let mut no_revision = body;
        no_revision
            .as_object_mut()
            .unwrap()
            .remove("expected_revision");
        assert!(serde_json::from_value::<Request>(no_revision).is_err());
    }
}
