//! Fixed preview registration commands for the current pane run.
use crate::{
    json::{self as wire, Limits},
    pane_invocation::{Target as PaneTarget, parse_id},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::num::NonZeroU16;
use uuid::Uuid;

pub mod app_socket;
pub mod controller;
pub mod helper;
pub mod http;
pub mod managed;
pub mod offers;
pub mod pane_open;
pub mod preparations;
pub mod probe;
pub mod viewers;

pub const PANE_APPS: usize = 8;
pub const PANE_REPLY_BYTES: usize = 8192;
const NAME_UNITS: usize = 80;

fn valid_loopback_origin(origin: &str) -> bool {
    let Some(authority) = origin.strip_prefix("http://p") else {
        return false;
    };
    let Some((host, port)) = authority.split_once(".localhost:") else {
        return false;
    };
    host.len() == 32
        && host
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
        && !port.starts_with('0')
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|port| port > 0 && port != 80)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Target {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
}

impl Target {
    fn extract(fields: &mut serde_json::Map<String, Value>) -> wire::Result<Self> {
        let mut id = |field| {
            fields
                .remove(field)
                .and_then(|value| parse_id(value.as_str()?))
                .ok_or(wire::Error::InvalidJson)
        };
        Ok(Self {
            workspace_id: id("workspace_id")?,
            pane_id: id("pane_id")?,
            run_id: id("run_id")?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Register,
    List,
    Stop,
    Remove,
    Viewers,
}

impl Method {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "preview_register" => Some(Self::Register),
            "preview_list" => Some(Self::List),
            "preview_stop" => Some(Self::Stop),
            "preview_remove" => Some(Self::Remove),
            "preview_viewers" => Some(Self::Viewers),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Register => "preview_register",
            Self::List => "preview_list",
            Self::Stop => "preview_stop",
            Self::Remove => "preview_remove",
            Self::Viewers => "preview_viewers",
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub id: Uuid,
    pub expected_generation: Uuid,
}

impl Selection {
    fn parse(params: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            id: String,
            expected_generation: String,
        }
        let raw: Raw = serde_json::from_value(params).map_err(|_| wire::Error::InvalidJson)?;
        Ok(Self {
            id: parse_id(&raw.id).ok_or(wire::Error::InvalidJson)?,
            expected_generation: parse_id(&raw.expected_generation)
                .ok_or(wire::Error::InvalidJson)?,
        })
    }
}

#[derive(Debug)]
pub enum Command {
    Register(Registration),
    List,
    Stop(Selection),
    Remove(Selection),
    Viewers,
}

impl Command {
    pub fn method(&self) -> Method {
        match self {
            Self::Register(_) => Method::Register,
            Self::List => Method::List,
            Self::Stop(_) => Method::Stop,
            Self::Remove(_) => Method::Remove,
            Self::Viewers => Method::Viewers,
        }
    }

    pub fn params(&self) -> Value {
        match self {
            Self::Register(request) => {
                json!({"name":request.name,"port":request.port,"replace":request.replace})
            }
            Self::List | Self::Viewers => json!({}),
            Self::Stop(selection) | Self::Remove(selection) => {
                json!({"id":selection.id,"expected_generation":selection.expected_generation})
            }
        }
    }

    pub fn scoped(method: Method, params: Value) -> wire::Result<(Target, Self)> {
        let Value::Object(mut fields) = params else {
            return Err(wire::Error::InvalidJson);
        };
        let target = Target::extract(&mut fields)?;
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
            Method::List | Method::Viewers => {
                if !params.as_object().is_some_and(|fields| fields.is_empty()) {
                    return Err(wire::Error::InvalidJson);
                }
                Ok(if method == Method::List {
                    Self::List
                } else {
                    Self::Viewers
                })
            }
            Method::Stop | Method::Remove => {
                let selection = Selection::parse(params)?;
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
    ViewOpened(pane_open::Opened),
    Viewers(Vec<viewers::Viewer>),
    Viewer(viewers::Response),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Invalid,
    NotFound,
    Changed,
    NameExists,
    ViewerRequired,
    GatewayUnavailable,
    Busy,
    Capacity,
    Unavailable,
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::Invalid => "invalid_request",
            Self::NotFound => "preview_not_found",
            Self::Changed => "preview_changed",
            Self::NameExists => "preview_name_exists",
            Self::ViewerRequired => "preview_viewer_required",
            Self::GatewayUnavailable => "preview_gateway_unavailable",
            Self::Busy => "preview_busy",
            Self::Capacity => "capacity",
            Self::Unavailable => "unavailable",
        }
    }

    fn parse(code: &str) -> Option<Self> {
        Some(match code {
            "invalid_request" => Self::Invalid,
            "preview_not_found" => Self::NotFound,
            "preview_changed" => Self::Changed,
            "preview_name_exists" => Self::NameExists,
            "preview_viewer_required" => Self::ViewerRequired,
            "preview_gateway_unavailable" => Self::GatewayUnavailable,
            "preview_busy" => Self::Busy,
            "capacity" => Self::Capacity,
            "unavailable" => Self::Unavailable,
            _ => return None,
        })
    }
}

impl Reply {
    pub fn value(self) -> Value {
        match self {
            Self::App(app) => json!({"app":app}),
            Self::List(apps) => json!({"apps":apps}),
            Self::Removed(id) => json!({"id":id,"removed":true}),
            Self::ViewOpened(opened) => opened.value(),
            Self::Viewers(viewers) => json!({"viewers":viewers}),
            Self::Viewer(response) => response.value(),
        }
    }
}

const PANE_LIMITS: Limits = Limits {
    input_bytes: PANE_REPLY_BYTES - 1,
    output_bytes: PANE_REPLY_BYTES - 1,
    max_depth: 8,
    max_nodes: 256,
};

pub fn encode_pane_reply(
    target: PaneTarget,
    reply: Result<Reply, Failure>,
) -> wire::Result<Vec<u8>> {
    let response = match reply {
        Ok(reply) => json!({
            "version":1,"result":{"pane_id":target.pane_id,"run_id":target.run_id,"body":reply.value()}
        }),
        Err(failure) => json!({"version":1,"error":{"code":failure.code()}}),
    };
    let mut bytes = wire::encode(&response, PANE_LIMITS)?.into_bytes();
    bytes.push(b'\n');
    Ok(bytes)
}

pub fn parse_pane_reply(bytes: &[u8], target: PaneTarget) -> Option<Result<Value, Failure>> {
    let body = bytes.strip_suffix(b"\n")?;
    if body.contains(&b'\n') {
        return None;
    }
    let Value::Object(mut fields) = wire::parse(body, PANE_LIMITS).ok()? else {
        return None;
    };
    if fields.len() != 2 || fields.remove("version")?.as_u64()? != 1 {
        return None;
    }
    if let Some(Value::Object(mut result)) = fields.remove("result") {
        if result.len() != 3
            || parse_id(result.get("pane_id")?.as_str()?)? != target.pane_id
            || parse_id(result.get("run_id")?.as_str()?)? != target.run_id
        {
            return None;
        }
        return result.remove("body").filter(Value::is_object).map(Ok);
    }
    let error = fields.get("error")?.as_object()?;
    if error.len() != 1 {
        return None;
    }
    Some(Err(Failure::parse(error.get("code")?.as_str()?)?))
}

#[cfg(test)]
mod tests;
