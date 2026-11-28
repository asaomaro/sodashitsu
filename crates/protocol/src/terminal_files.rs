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

/// The only disposition format used by both ends of the dedicated file channel.
pub fn attachment_header(name: &str) -> Option<String> {
    if name.is_empty()
        || name.len() > PATH_BYTES
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.chars().any(char::is_control)
    {
        return None;
    }
    let mut out = String::from("attachment; filename=\"download\"; filename*=UTF-8''");
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&b) {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            write!(out, "%{b:02X}").ok()?;
        }
    }
    Some(out)
}
pub fn attachment_name(header: &str) -> Option<String> {
    let encoded = header.strip_prefix("attachment; filename=\"download\"; filename*=UTF-8''")?;
    let mut bytes = Vec::with_capacity(encoded.len().min(PATH_BYTES));
    let mut input = encoded.bytes();
    while let Some(b) = input.next() {
        if b == b'%' {
            let a = (input.next()? as char).to_digit(16)?;
            let b = (input.next()? as char).to_digit(16)?;
            bytes.push((a * 16 + b) as u8);
        } else {
            bytes.push(b);
        }
        if bytes.len() > PATH_BYTES {
            return None;
        }
    }
    let name = String::from_utf8(bytes).ok()?;
    (attachment_header(&name).as_deref() == Some(header)).then_some(name)
}

/// Validate an untrusted B-side small JSON response against the originating request.
pub fn validate_reply(path: &str, status: u16, request: &[u8], response: &[u8]) -> bool {
    use serde_json::Value;
    let limits = crate::json::Limits {
        input_bytes: JSON_BYTES,
        output_bytes: JSON_BYTES,
        ..Default::default()
    };
    let parse = |bytes: &[u8]| crate::json::parse(bytes, limits).ok();
    let Some(req) = parse(request) else {
        return false;
    };
    let Some(reply) = parse(response) else {
        return false;
    };
    let fields = |v: &Value, names: &[&str]| {
        v.as_object()
            .is_some_and(|m| m.len() == names.len() && names.iter().all(|n| m.contains_key(*n)))
    };
    let valid_id = |v: &Value| {
        v.as_str()
            .is_some_and(|s| Uuid::parse_str(s).is_ok_and(|u| !u.is_nil() && u.to_string() == s))
    };
    let code_valid = |s: &str| {
        matches!(
            s,
            "not_found"
                | "changed"
                | "expired"
                | "size_limit"
                | "unsupported_kind"
                | "open_refused"
                | "drop_mismatch"
                | "busy"
                | "unavailable"
                | "open_unavailable"
                | "timeout"
                | "open_failed"
                | "io_failed"
        )
    };
    let valid_revision = |v: &Value| {
        v.as_str().is_some_and(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
    };
    let valid_path = |v: &Value| {
        v.as_str().is_some_and(|s| {
            s.starts_with('/') && s.len() <= PATH_BYTES && !s.chars().any(char::is_control)
        })
    };
    let candidates_valid = |c: &[Candidate]| {
        !c.is_empty()
            && c.len() <= CANDIDATES
            && c.iter().map(|v| v.value.len()).sum::<usize>() <= TOTAL_BYTES
            && c.iter().all(|v| {
                !v.value.is_empty()
                    && v.value.len()
                        <= match v.kind {
                            CandidateKind::Path => PATH_BYTES,
                            CandidateKind::FileUri => 16 * 1024,
                        }
            })
    };
    let request_ok = match path {
        "/api/v1/terminal-files/resolve" => serde_json::from_value::<ResolveRequest>(req.clone())
            .is_ok_and(|r| {
                candidates_valid(&r.candidates)
                    && r.files
                        .as_ref()
                        .is_none_or(|f| f.len() == r.candidates.len())
            }),
        "/api/v1/terminal-files/prepare" => serde_json::from_value::<PrepareRequest>(req.clone())
            .is_ok_and(|r| {
                candidates_valid(&[r.candidate])
                    && r.path.len() <= PATH_BYTES
                    && valid_revision(&Value::String(r.revision))
            }),
        "/api/v1/terminal-files/status" | "/api/v1/terminal-files/cancel" => {
            serde_json::from_value::<ActionRequest>(req.clone()).is_ok()
        }
        _ => false,
    };
    if !request_ok {
        return false;
    }
    if status >= 400 {
        if response.len() > 1024
            || !fields(&reply, &["error"])
            || !fields(&reply["error"], &["code"])
        {
            return false;
        }
        let Some(code) = reply["error"]["code"].as_str() else {
            return false;
        };
        return matches!(
            (status, code),
            (400, "invalid_request")
                | (401, "authentication_required")
                | (403, "origin_or_host_rejected")
                | (404, "not_found")
                | (409, "changed")
                | (410, "expired")
                | (413, "size_limit" | "input_limit")
                | (422, "unsupported_kind" | "open_refused" | "drop_mismatch")
                | (429, "busy" | "rate_limit")
                | (503, "unavailable" | "open_unavailable")
                | (504, "timeout" | "deadline")
        );
    }
    match path {
        "/api/v1/terminal-files/resolve" if status == 200 => {
            if !fields(&reply, &["results"]) {
                return false;
            }
            let Some(results) = reply["results"].as_array() else {
                return false;
            };
            if results.len() > CANDIDATES
                || req["candidates"].as_array().map(Vec::len) != Some(results.len())
            {
                return false;
            }
            results.iter().all(|r| match r["kind"].as_str() {
                Some("file") => {
                    fields(r, &["kind", "path", "revision", "size"])
                        && valid_path(&r["path"])
                        && valid_revision(&r["revision"])
                        && r["size"].as_u64().is_some()
                }
                Some("directory") => {
                    fields(r, &["kind", "path", "revision"])
                        && valid_path(&r["path"])
                        && valid_revision(&r["revision"])
                }
                Some("unavailable") => {
                    fields(r, &["kind", "code"]) && r["code"].as_str().is_some_and(code_valid)
                }
                _ => false,
            })
        }
        "/api/v1/terminal-files/prepare" if status == 201 => {
            fields(&reply, &["action_id", "kind", "expires_in_ms"])
                && valid_id(&reply["action_id"])
                && matches!(reply["kind"].as_str(), Some("file" | "directory"))
                && reply["expires_in_ms"].as_u64().is_some_and(|n| n <= 30_000)
        }
        "/api/v1/terminal-files/status" | "/api/v1/terminal-files/cancel" if status == 200 => {
            fields(&reply, &["action_id", "state", "code", "transport"])
                && valid_id(&reply["action_id"])
                && reply["action_id"] == req["action_id"]
                && reply["transport"].is_null()
                && matches!(
                    reply["state"].as_str(),
                    Some(
                        "prepared"
                            | "accepted"
                            | "cancelled"
                            | "expired"
                            | "failed"
                            | "handed_off"
                            | "sent"
                            | "interrupted"
                            | "unknown"
                    )
                )
                && match reply["state"].as_str() {
                    Some("failed") => reply["code"].as_str().is_some_and(code_valid),
                    Some("interrupted") => {
                        reply["code"].is_null() || reply["code"].as_str() == Some("timeout")
                    }
                    _ => reply["code"].is_null(),
                }
        }
        _ => false,
    }
}

#[cfg(test)]
mod relay_tests {
    use super::*;
    #[test]
    fn attachment_round_trips_unicode_and_rejects_header_injection() {
        for name in ["a b.html", "作品\".txt", "back\\slash"] {
            let header = attachment_header(name).unwrap();
            assert_eq!(attachment_name(&header).as_deref(), Some(name));
        }
        for name in ["", "../x", "x\r\ny", "."] {
            assert!(attachment_header(name).is_none());
        }
        assert!(
            attachment_name("attachment; filename=\"download\"; filename*=UTF-8''%2fetc").is_none()
        );
    }
    #[test]
    fn rejects_mismatched_ids_duplicate_keys_and_non_null_transport() {
        let target = r#"{"workspace_id":"8b12cae0-77bb-4a3b-a51d-d45ba8d59870","pane_id":"794a9967-d638-4ad4-a9fe-8cd031d41ab1","run_id":"d923d2b7-031e-4c60-98ab-c74e8ea1c89b"}"#;
        let id = "8b12cae0-77bb-4a3b-a51d-d45ba8d59870";
        let request = format!(r#"{{"target":{target},"action_id":"{id}"}}"#);
        let valid =
            format!(r#"{{"action_id":"{id}","state":"accepted","code":null,"transport":null}}"#);
        let path = "/api/v1/terminal-files/status";
        assert!(validate_reply(
            path,
            200,
            request.as_bytes(),
            valid.as_bytes()
        ));
        assert!(!validate_reply(
            path,
            200,
            request.as_bytes(),
            valid.replace("null}", "{} }").as_bytes()
        ));
        assert!(!validate_reply(
            path,
            200,
            request.as_bytes(),
            valid
                .replace(id, "794a9967-d638-4ad4-a9fe-8cd031d41ab1")
                .as_bytes()
        ));
        assert!(!validate_reply(
            path,
            200,
            request.as_bytes(),
            valid
                .replace(
                    "\"state\":\"accepted\"",
                    "\"state\":\"accepted\",\"state\":\"sent\""
                )
                .as_bytes()
        ));
    }
}
