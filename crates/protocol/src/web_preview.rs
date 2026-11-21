//! Fixed preview registration commands for the current pane run.
use crate::{json as wire, pane_invocation::parse_id};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::num::NonZeroU16;
use uuid::Uuid;

pub const PANE_APPS: usize = 8;
pub const PANE_REPLY_BYTES: usize = 8192;
const NAME_UNITS: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Target {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Register,
    List,
    Stop,
    Remove,
}

impl Method {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "preview_register" => Some(Self::Register),
            "preview_list" => Some(Self::List),
            "preview_stop" => Some(Self::Stop),
            "preview_remove" => Some(Self::Remove),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Name(String);

impl Name {
    pub fn parse(value: &str) -> Option<Self> {
        // Match the whitespace used by the reference's JavaScript trim().
        let value = value
            .trim_matches(|ch: char| ch == '\u{feff}' || (ch != '\u{0085}' && ch.is_whitespace()));
        (1..=NAME_UNITS)
            .contains(&value.encode_utf16().take(NAME_UNITS + 1).count())
            .then(|| Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug)]
pub struct Registration {
    pub name: Name,
    pub port: NonZeroU16,
    pub replace: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Selection {
    pub id: Uuid,
    pub expected_generation: Uuid,
}

#[derive(Debug)]
pub enum Command {
    Register(Registration),
    List,
    Stop(Selection),
    Remove(Selection),
}

impl Command {
    pub fn scoped(method: Method, params: Value) -> wire::Result<(Target, Self)> {
        let Value::Object(mut fields) = params else {
            return Err(wire::Error::InvalidJson);
        };
        let mut id = |field| {
            fields
                .remove(field)
                .and_then(|value| parse_id(value.as_str()?))
                .ok_or(wire::Error::InvalidJson)
        };
        let target = Target {
            workspace_id: id("workspace_id")?,
            pane_id: id("pane_id")?,
            run_id: id("run_id")?,
        };
        Ok((target, Self::parse(method, Value::Object(fields))?))
    }

    pub fn parse(method: Method, params: Value) -> wire::Result<Self> {
        match method {
            Method::Register => {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Raw {
                    name: String,
                    port: NonZeroU16,
                    #[serde(default)]
                    replace: bool,
                }
                let raw: Raw =
                    serde_json::from_value(params).map_err(|_| wire::Error::InvalidJson)?;
                Ok(Self::Register(Registration {
                    name: Name::parse(&raw.name).ok_or(wire::Error::InvalidJson)?,
                    port: raw.port,
                    replace: raw.replace,
                }))
            }
            Method::List if params.as_object().is_some_and(|fields| fields.is_empty()) => {
                Ok(Self::List)
            }
            Method::List => Err(wire::Error::InvalidJson),
            Method::Stop | Method::Remove => {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Raw {
                    id: String,
                    expected_generation: String,
                }
                let raw: Raw =
                    serde_json::from_value(params).map_err(|_| wire::Error::InvalidJson)?;
                let selection = Selection {
                    id: parse_id(&raw.id).ok_or(wire::Error::InvalidJson)?,
                    expected_generation: parse_id(&raw.expected_generation)
                        .ok_or(wire::Error::InvalidJson)?,
                };
                if method == Method::Stop {
                    Ok(Self::Stop(selection))
                } else {
                    Ok(Self::Remove(selection))
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Registered,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct App {
    pub id: Uuid,
    pub generation: Uuid,
    #[serde(flatten)]
    pub target: Target,
    pub name: Name,
    pub port: NonZeroU16,
    pub state: State,
}

#[derive(Debug)]
pub enum Reply {
    App(App),
    List(Vec<App>),
    Removed(Uuid),
}

impl Reply {
    pub fn value(self) -> Value {
        match self {
            Self::App(app) => json!({"app":app}),
            Self::List(apps) => json!({"apps":apps}),
            Self::Removed(id) => json!({"id":id,"removed":true}),
        }
    }
}

#[cfg(test)]
mod tests;
