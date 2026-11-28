//! Bounded JSON contracts for terminal file operations.
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

pub const JSON_BYTES: usize = 32 * 1024;
pub const CANDIDATES: usize = 8;
pub const PATH_BYTES: usize = 4096;
pub const TOTAL_BYTES: usize = 12 * 1024;

fn uuid<'de, D: Deserializer<'de>>(d: D) -> Result<Uuid, D::Error> {
    use serde::de::Error;
    let s = String::deserialize(d)?;
    let id = Uuid::parse_str(&s).map_err(D::Error::custom)?;
    if id.is_nil() || id.to_string() != s {
        return Err(D::Error::custom("invalid UUID"));
    }
    Ok(id)
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    #[serde(deserialize_with = "uuid")]
    pub workspace_id: Uuid,
    #[serde(deserialize_with = "uuid")]
    pub pane_id: Uuid,
    #[serde(deserialize_with = "uuid")]
    pub run_id: Uuid,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateKind {
    Path,
    FileUri,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    pub kind: CandidateKind,
    pub value: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DroppedFile {
    pub name: String,
    pub size: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    Open,
    Download,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Locality {
    Auto,
    Local,
    Remote,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InfoRequest {}
fn required_option<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::deserialize(d)
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolveRequest {
    pub target: Target,
    pub candidates: Vec<Candidate>,
    #[serde(deserialize_with = "required_option")]
    pub files: Option<Vec<DroppedFile>>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrepareRequest {
    pub target: Target,
    pub candidate: Candidate,
    pub path: String,
    pub revision: String,
    pub purpose: Purpose,
    pub locality: Locality,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenRequest {
    pub target: Target,
    #[serde(deserialize_with = "uuid")]
    pub action_id: Uuid,
    pub locality: Locality,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionRequest {
    pub target: Target,
    #[serde(deserialize_with = "uuid")]
    pub action_id: Uuid,
}
#[derive(Debug, Serialize)]
pub struct InfoResponse {
    pub auto: &'static str,
    pub opener: bool,
    pub download: bool,
}
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResolveResult {
    File {
        path: String,
        revision: String,
        size: u64,
    },
    Directory {
        path: String,
        revision: String,
    },
    Unavailable {
        code: &'static str,
    },
}
#[derive(Debug, Serialize)]
pub struct ResolveResponse {
    pub results: Vec<ResolveResult>,
}
#[derive(Debug, Serialize)]
pub struct PrepareResponse {
    pub action_id: Uuid,
    pub kind: &'static str,
    pub expires_in_ms: u64,
}
#[derive(Debug, Serialize)]
pub struct ActionResponse {
    pub action_id: Uuid,
    pub state: &'static str,
    pub code: Option<&'static str>,
    pub transport: Option<Transport>,
}
#[derive(Debug, Serialize)]
pub struct OpenResponse {
    pub action_id: Uuid,
    pub state: &'static str,
    pub code: Option<&'static str>,
}
#[derive(Debug, Serialize)]
pub struct Transport {
    pub state: &'static str,
    pub code: Option<&'static str>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_request_rejects_duplicate_unknown_and_missing_fields() {
        let limits = crate::json::Limits {
            input_bytes: JSON_BYTES,
            output_bytes: JSON_BYTES,
            ..Default::default()
        };
        assert!(crate::json::parse(br#"{"files":null,"files":null}"#, limits).is_err());
        let target = r#"{"workspace_id":"8b12cae0-77bb-4a3b-a51d-d45ba8d59870","pane_id":"794a9967-d638-4ad4-a9fe-8cd031d41ab1","run_id":"d923d2b7-031e-4c60-98ab-c74e8ea1c89b"}"#;
        assert!(
            serde_json::from_str::<ResolveRequest>(&format!(
                r#"{{"target":{target},"candidates":[]}}"#
            ))
            .is_err()
        );
        assert!(
            serde_json::from_str::<ResolveRequest>(&format!(
                r#"{{"target":{target},"candidates":[],"files":null,"extra":0}}"#
            ))
            .is_err()
        );
        assert!(
            serde_json::from_str::<ResolveRequest>(&format!(
                r#"{{"target":{target},"candidates":[],"files":null}}"#
            ))
            .is_ok()
        );
    }
}
