//! Browser terminal creation intent. All paths are interpreted on the server.
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

pub const PATH: &str = "/api/v1/terminal-launch";
pub const MAX_BODY: usize = 16 * 1024;
pub const MAX_PATH: usize = 4096;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub intent: Intent,
    pub cwd: Cwd,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Intent {
    CreateWorkspace {},
    AddTab {
        #[serde(deserialize_with = "uuid")]
        workspace_id: Uuid,
    },
    SplitPane {
        #[serde(deserialize_with = "uuid")]
        pane_id: Uuid,
        direction: Direction,
        ratio: f64,
    },
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Right,
    Down,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "policy", rename_all = "snake_case", deny_unknown_fields)]
pub enum Cwd {
    Follow {
        #[serde(deserialize_with = "required_source")]
        source: Option<Source>,
    },
    Home {},
    Current {},
    Path {
        path: String,
    },
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    #[serde(deserialize_with = "uuid")]
    pub pane_id: Uuid,
    #[serde(deserialize_with = "optional_uuid")]
    pub run_id: Option<Uuid>,
    pub running: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub pane_id: Uuid,
    pub split_id: Option<Uuid>,
    pub cwd_fallback: bool,
}
fn parse_uuid<E: serde::de::Error>(value: &str) -> Result<Uuid, E> {
    let id = Uuid::parse_str(value).map_err(E::custom)?;
    if id.is_nil() || id.to_string() != value {
        return Err(E::custom("noncanonical UUID"));
    }
    Ok(id)
}
fn uuid<'de, D: Deserializer<'de>>(d: D) -> Result<Uuid, D::Error> {
    parse_uuid(&String::deserialize(d)?)
}
fn required_source<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Source>, D::Error> {
    Option::<Source>::deserialize(d)
}
fn optional_uuid<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Uuid>, D::Error> {
    Option::<String>::deserialize(d)?
        .map(|s| parse_uuid(&s))
        .transpose()
}
impl Request {
    pub fn parse(body: &[u8]) -> Option<Self> {
        if body.len() > MAX_BODY {
            return None;
        }
        let value: Self = serde_json::from_slice(body).ok()?;
        if let Intent::SplitPane { ratio, .. } = value.intent {
            if !ratio.is_finite() || ratio <= 0.0 || ratio >= 1.0 {
                return None;
            }
        }
        if let Cwd::Path { ref path } = value.cwd {
            if path.len() > MAX_PATH || path.contains('\0') {
                return None;
            }
        }
        if let Cwd::Follow { ref source } = value.cwd {
            if source
                .as_ref()
                .is_some_and(|source| source.running && source.run_id.is_none())
            {
                return None;
            }
            if matches!(value.intent, Intent::SplitPane { .. }) && source.is_none() {
                return None;
            }
        }
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_shape_and_bounds() {
        assert!(Request::parse(br#"{"intent":{"kind":"create_workspace"},"cwd":{"policy":"follow","source":null}}"#).is_some());
        assert!(
            Request::parse(
                br#"{"intent":{"kind":"create_workspace","x":1},"cwd":{"policy":"home"}}"#
            )
            .is_none()
        );
        assert!(Request::parse(br#"{"intent":{"kind":"split_pane","pane_id":"00000000-0000-0000-0000-000000000001","direction":"right","ratio":1},"cwd":{"policy":"home"}}"#).is_none());
        assert!(Request::parse(br#"{"intent":{"kind":"add_tab","workspace_id":"00000000-0000-0000-0000-00000000000A"},"cwd":{"policy":"home"}}"#).is_none());
        for policy in ["home", "current"] {
            let body = format!(
                r#"{{"intent":{{"kind":"create_workspace"}},"cwd":{{"policy":"{policy}"}}}}"#
            );
            assert!(Request::parse(body.as_bytes()).is_some());
            let extra = format!(
                r#"{{"intent":{{"kind":"create_workspace"}},"cwd":{{"policy":"{policy}","x":1}}}}"#
            );
            assert!(Request::parse(extra.as_bytes()).is_none());
        }
        assert!(Request::parse(br#"{"intent":{"kind":"create_workspace"},"cwd":{"policy":"path","path":"\u0000"}}"#).is_none());
        assert!(
            Request::parse(br#"{"intent":{"kind":"create_workspace"},"cwd":{"policy":"follow"}}"#)
                .is_none()
        );
        assert!(Request::parse(br#"{"intent":{"kind":"create_workspace"},"cwd":{"policy":"follow","source":{"pane_id":"00000000-0000-0000-0000-000000000001","running":false}}}"#).is_none());
        assert!(Request::parse(br#"{"intent":{"kind":"create_workspace"},"cwd":{"policy":"follow","source":{"pane_id":"00000000-0000-0000-0000-000000000001","run_id":null,"running":false}}}"#).is_some());
        assert!(Request::parse(br#"{"intent":{"kind":"split_pane","pane_id":"00000000-0000-0000-0000-000000000001","direction":"right","ratio":0.5},"cwd":{"policy":"follow","source":null}}"#).is_none());
    }
}
