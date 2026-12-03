use crate::{
    Content, Data, Dock, Edge, Error, Format, Id, Kind, Name, Result, Title, limits, types::*,
};
use serde_json::Value;
use sodashitsu_protocol::json::{self as native, Limits};
use std::fmt;

/// Validated request; callers must use the current Command parser.
/// ```compile_fail
/// let _: sodashitsu_display::Set = serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone)]
pub struct Set {
    pub(crate) pane: Id,
    pub(crate) name: Name,
    pub(crate) kind: Kind,
    pub(crate) format: Format,
    pub(crate) content: Content,
    pub(crate) title: Option<Title>,
    pub(crate) size: u16,
    pub(crate) ttl_ms: Option<u64>,
    pub(crate) collapsed: bool,
    pub(crate) dock: Option<Dock>,
    pub(crate) edge: Option<Edge>,
}
impl Set {
    pub fn pane(&self) -> Id {
        self.pane
    }
    pub fn name(&self) -> &Name {
        &self.name
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn format(&self) -> Format {
        self.format
    }
    pub fn content(&self) -> &Content {
        &self.content
    }
    pub fn title(&self) -> Option<&Title> {
        self.title.as_ref()
    }
    pub fn size(&self) -> u16 {
        self.size
    }
    pub fn ttl_ms(&self) -> Option<u64> {
        self.ttl_ms
    }
    pub fn collapsed(&self) -> bool {
        self.collapsed
    }
    pub fn dock(&self) -> Option<Dock> {
        self.dock
    }
    pub fn edge(&self) -> Option<Edge> {
        self.edge
    }
    fn parse(value: &Value) -> Result<Self> {
        let fields = object(
            value,
            &[
                "paneId",
                "name",
                "kind",
                "format",
                "content",
                "title",
                "size",
                "ttlMs",
                "collapsed",
                "dock",
                "edge",
            ],
            &["paneId", "name", "kind", "format", "content"],
        )?;
        let pane = id(fields, "paneId")?;
        let name = Name::parse(text(fields, "name")?)?;
        let kind = Kind::parse(text(fields, "kind")?)?;
        let format = Format::parse(text(fields, "format")?)?;
        let title = fields
            .get("title")
            .map(|v| Title::parse(v.as_str().ok_or(Error::Invalid)?))
            .transpose()?;
        let size = kind.size(unsigned(fields, "size")?)?;
        let ttl_ms = unsigned(fields, "ttlMs")?;
        if ttl_ms.is_some_and(|v| !(limits::TTL_MIN_MS..=limits::TTL_MAX_MS).contains(&v)) {
            return Err(Error::Invalid);
        }
        let collapsed = boolean(fields, "collapsed", false)?;
        let dock = fields
            .get("dock")
            .map(|v| Dock::parse(v.as_str().ok_or(Error::Invalid)?))
            .transpose()?;
        let edge = fields
            .get("edge")
            .map(|v| Edge::parse(v.as_str().ok_or(Error::Invalid)?))
            .transpose()?;
        if (kind != Kind::Panel && dock.is_some()) || (kind != Kind::Band && edge.is_some()) {
            return Err(Error::Invalid);
        }
        // Allocate the only stored content copy after all other fields validate.
        let content = Content::new(text(fields, "content")?)?;
        Ok(Self {
            pane,
            name,
            kind,
            format,
            content,
            title,
            size,
            ttl_ms,
            collapsed,
            dock,
            edge,
        })
    }
}
impl fmt::Debug for Set {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Set")
            .field("pane", &self.pane)
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("format", &self.format)
            .field("content_bytes", &self.content.bytes())
            .field("title", &self.title)
            .field("size", &self.size)
            .field("ttl_ms", &self.ttl_ms)
            .field("collapsed", &self.collapsed)
            .field("dock", &self.dock)
            .field("edge", &self.edge)
            .finish()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Close {
    Named { pane: Id, name: Name },
    All { pane: Id },
}
#[derive(Clone, Debug)]
pub struct Send {
    pane: Id,
    name: Name,
    data: Data,
}
impl Send {
    pub fn pane(&self) -> Id {
        self.pane
    }
    pub fn name(&self) -> &Name {
        &self.name
    }
    pub fn data(&self) -> &Data {
        &self.data
    }
}
#[derive(Clone, Debug)]
pub enum Command {
    Set(Set),
    List(Id),
    Close(Close),
    Features,
    Send(Send),
}
impl Command {
    pub fn parse(method: &str, bytes: &[u8]) -> Result<Self> {
        let value = native::parse(
            bytes,
            Limits {
                input_bytes: limits::REQUEST_BYTES,
                output_bytes: limits::REQUEST_BYTES,
                max_depth: limits::REQUEST_DEPTH,
                max_nodes: limits::REQUEST_NODES,
            },
        )
        .map_err(crate::json_error)?;
        Self::from_value(method, Some(&value))
    }
    pub fn from_value(method: &str, params: Option<&Value>) -> Result<Self> {
        if !matches!(
            method,
            "display.set" | "display.list" | "display.close" | "display.features" | "display.send"
        ) {
            return Err(Error::Unsupported);
        }
        if let Some(params) = params {
            bounded(
                params,
                limits::REQUEST_BYTES,
                limits::REQUEST_DEPTH,
                limits::REQUEST_NODES,
            )?;
        }
        if method == "display.features" {
            if let Some(value) = params {
                object(value, &[], &[])?;
            }
            return Ok(Self::Features);
        }
        let value = params.ok_or(Error::Invalid)?;
        Ok(match method {
            "display.set" => Self::Set(Set::parse(value)?),
            "display.list" => Self::List(id(object(value, &["paneId"], &["paneId"])?, "paneId")?),
            "display.close" => {
                let fields = object(value, &["paneId", "name", "all"], &["paneId"])?;
                let pane = id(fields, "paneId")?;
                Self::Close(match (fields.get("name"), fields.get("all")) {
                    (Some(name), None) => Close::Named {
                        pane,
                        name: Name::parse(name.as_str().ok_or(Error::Invalid)?)?,
                    },
                    (None, Some(Value::Bool(true))) => Close::All { pane },
                    _ => return Err(Error::Invalid),
                })
            }
            "display.send" => {
                let fields = object(
                    value,
                    &["paneId", "name", "data"],
                    &["paneId", "name", "data"],
                )?;
                Self::Send(Send {
                    pane: id(fields, "paneId")?,
                    name: Name::parse(text(fields, "name")?)?,
                    data: Data::from_value(fields.get("data").expect("required"))?,
                })
            }
            _ => unreachable!("method validated"),
        })
    }
}
