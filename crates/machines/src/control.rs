use crate::{
    Error, RemoteDirectory, Result, codec, id, limits, nonnil, token::ResumeToken, wire::Kind,
};
use serde_json::{Value, json};
use uuid::Uuid;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Summary,
    TerminalClient,
    GraphAgent,
}
impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Summary => "summary",
            Self::TerminalClient => "terminal-client",
            Self::GraphAgent => "graph-agent",
        }
    }
    fn parse(v: &Value) -> Result<Self> {
        match codec::text(v)? {
            "summary" => Ok(Self::Summary),
            "terminal-client" => Ok(Self::TerminalClient),
            "graph-agent" => Ok(Self::GraphAgent),
            _ => Err(Error::Invalid),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelKind {
    Http,
    Ws,
    Summary,
    OperatorRequests,
    TerminalFileDownload,
    Desktop,
    Cdp,
    GraphAgent,
}
impl ChannelKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Ws => "ws",
            Self::Summary => "summary",
            Self::OperatorRequests => "operator-requests",
            Self::TerminalFileDownload => "terminal-file-download",
            Self::Desktop => "desktop",
            Self::Cdp => "cdp",
            Self::GraphAgent => "graph-agent",
        }
    }
    fn parse(v: &Value) -> Result<Self> {
        match codec::text(v)? {
            "http" => Ok(Self::Http),
            "ws" => Ok(Self::Ws),
            "summary" => Ok(Self::Summary),
            "operator-requests" => Ok(Self::OperatorRequests),
            "terminal-file-download" => Ok(Self::TerminalFileDownload),
            "desktop" => Ok(Self::Desktop),
            "cdp" => Ok(Self::Cdp),
            "graph-agent" => Ok(Self::GraphAgent),
            _ => Err(Error::Invalid),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Closed,
    Cancelled,
    Expired,
    Changed,
    Invalid,
    Unavailable,
}
impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
            Self::Changed => "changed",
            Self::Invalid => "invalid",
            Self::Unavailable => "unavailable",
        }
    }
    fn parse(v: &Value) -> Result<Self> {
        match codec::text(v)? {
            "closed" => Ok(Self::Closed),
            "cancelled" => Ok(Self::Cancelled),
            "expired" => Ok(Self::Expired),
            "changed" => Ok(Self::Changed),
            "invalid" => Ok(Self::Invalid),
            "unavailable" => Ok(Self::Unavailable),
            _ => Err(Error::Invalid),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    Invalid,
    Unsupported,
    Busy,
    Changed,
    Unavailable,
    Closed,
    Expired,
    Unauthorized,
}
impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Invalid => "invalid",
            Self::Unsupported => "unsupported",
            Self::Busy => "busy",
            Self::Changed => "changed",
            Self::Unavailable => "unavailable",
            Self::Closed => "closed",
            Self::Expired => "expired",
            Self::Unauthorized => "unauthorized",
        }
    }
    fn parse(v: &Value) -> Result<Self> {
        match codec::text(v)? {
            "invalid" => Ok(Self::Invalid),
            "unsupported" => Ok(Self::Unsupported),
            "busy" => Ok(Self::Busy),
            "changed" => Ok(Self::Changed),
            "unavailable" => Ok(Self::Unavailable),
            "closed" => Ok(Self::Closed),
            "expired" => Ok(Self::Expired),
            "unauthorized" => Ok(Self::Unauthorized),
            _ => Err(Error::Invalid),
        }
    }
}
pub const GRAPH_AGENT_CAPABILITY: &str = "graph-agent-v1";
pub const GRAPH_APPROVAL_DELEGATE_CAPABILITY: &str = "graph-approval-delegate-v1";
pub const CDP_VIEW_CAPABILITY: &str = "cdp-view-v1";
pub const DESKTOP_VIEW_CAPABILITY: &str = "desktop-view-v1";
pub const OPERATOR_REQUESTS_CAPABILITY: &str = "operator-requests-v1";
pub const PANE_QUESTIONS_CAPABILITY: &str = "pane-questions-v1";
pub const DROPPED_FILE_UPLOAD_CAPABILITY: &str = "dropped-file-upload-v1";
pub const TERMINAL_FILE_DOWNLOAD_CAPABILITY: &str = "terminal-file-download-v1";
pub const GIT_READ_CAPABILITY: &str = "git-read-v1";
pub const CAPABILITIES: [&str; 14] = [
    "workspace-v1",
    "terminal-v1",
    "files-read-v1",
    "work-read-v1",
    "agent-observe-v1",
    OPERATOR_REQUESTS_CAPABILITY,
    PANE_QUESTIONS_CAPABILITY,
    DROPPED_FILE_UPLOAD_CAPABILITY,
    TERMINAL_FILE_DOWNLOAD_CAPABILITY,
    GIT_READ_CAPABILITY,
    DESKTOP_VIEW_CAPABILITY,
    CDP_VIEW_CAPABILITY,
    GRAPH_AGENT_CAPABILITY,
    GRAPH_APPROVAL_DELEGATE_CAPABILITY,
];
/// Control values can contain private capabilities: intentionally no Debug/Serialize.
pub enum Control {
    Connect {
        state_dir: RemoteDirectory,
    },
    Attach {
        expected_instance_id: Uuid,
    },
    Hello {
        server_instance_id: Uuid,
        capabilities: Vec<String>,
    },
    RealmOpen {
        request_id: Uuid,
        role: Role,
    },
    RealmReady {
        request_id: Uuid,
        role: Role,
        realm_id: Uuid,
        resume_token: ResumeToken,
        remaining_ms: u64,
    },
    RealmResume {
        request_id: Uuid,
        realm_id: Uuid,
        resume_token: ResumeToken,
    },
    RealmClose {
        request_id: Uuid,
        realm_id: Uuid,
    },
    RealmClosed {
        request_id: Uuid,
        realm_id: Uuid,
    },
    Open {
        request_id: Uuid,
        realm_id: Uuid,
        kind: ChannelKind,
    },
    Opened {
        request_id: Uuid,
    },
    HalfClose,
    Close {
        reason: Reason,
    },
    Closed,
    Window {
        consumed: u64,
    },
    Ping {
        id: Uuid,
    },
    Pong {
        id: Uuid,
    },
    Error {
        request_id: Uuid,
        code: ErrorCode,
    },
    Goaway {
        reason: Reason,
    },
}
impl Control {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Connect { .. } => Kind::Connect,
            Self::Attach { .. } => Kind::Attach,
            Self::Hello { .. } => Kind::Hello,
            Self::RealmOpen { .. } => Kind::RealmOpen,
            Self::RealmReady { .. } => Kind::RealmReady,
            Self::RealmResume { .. } => Kind::RealmResume,
            Self::RealmClose { .. } => Kind::RealmClose,
            Self::RealmClosed { .. } => Kind::RealmClosed,
            Self::Open { .. } => Kind::Open,
            Self::Opened { .. } => Kind::Opened,
            Self::HalfClose => Kind::HalfClose,
            Self::Close { .. } => Kind::Close,
            Self::Closed => Kind::Closed,
            Self::Window { .. } => Kind::Window,
            Self::Ping { .. } => Kind::Ping,
            Self::Pong { .. } => Kind::Pong,
            Self::Error { .. } => Kind::Error,
            Self::Goaway { .. } => Kind::Goaway,
        }
    }
    pub fn parse(kind: Kind, bytes: &[u8]) -> Result<Self> {
        if matches!(kind, Kind::HalfClose | Kind::Closed) {
            if !bytes.is_empty() {
                return Err(Error::Invalid);
            }
            return Ok(if kind == Kind::HalfClose {
                Self::HalfClose
            } else {
                Self::Closed
            });
        }
        if kind == Kind::Window {
            let consumed = u64::from_be_bytes(bytes.try_into().map_err(|_| Error::Invalid)?);
            if consumed == 0 {
                return Err(Error::Invalid);
            }
            return Ok(Self::Window { consumed });
        }
        if kind == Kind::Data {
            return Err(Error::Invalid);
        }
        let v: Value = codec::parse(bytes, codec::budget(kind.max_payload(), 4, 64))?;
        let uuid = |key: &str| id(codec::text(&v[key])?);
        let token = || ResumeToken::parse(codec::text(&v["resume_token"])?);
        let keys = |names: &[&str]| codec::keys(&v, names);
        let version = || {
            if v["version"].as_u64() == Some(1) {
                Ok(())
            } else {
                Err(Error::Invalid)
            }
        };
        Ok(match kind {
            Kind::Connect => {
                keys(&["version", "state_dir"])?;
                version()?;
                Self::Connect {
                    state_dir: RemoteDirectory::parse(codec::text(&v["state_dir"])?)?,
                }
            }
            Kind::Attach => {
                keys(&["version", "expected_instance_id"])?;
                version()?;
                Self::Attach {
                    expected_instance_id: uuid("expected_instance_id")?,
                }
            }
            Kind::Hello => {
                keys(&[
                    "version",
                    "api_version",
                    "server_instance_id",
                    "capabilities",
                ])?;
                version()?;
                if v["api_version"].as_u64() != Some(1) {
                    return Err(Error::Invalid);
                }
                let caps = v["capabilities"].as_array().ok_or(Error::Invalid)?;
                if caps.len() < 2 || caps.len() > CAPABILITIES.len() {
                    return Err(Error::Invalid);
                }
                let mut capabilities = Vec::with_capacity(caps.len());
                let mut next = 0;
                for cap in caps {
                    let text = codec::text(cap)?;
                    let position = CAPABILITIES
                        .iter()
                        .position(|c| *c == text)
                        .ok_or(Error::Invalid)?;
                    if position < next || (capabilities.len() < 2 && position != capabilities.len())
                    {
                        return Err(Error::Invalid);
                    }
                    next = position + 1;
                    capabilities.push(text.to_owned());
                }
                Self::Hello {
                    server_instance_id: uuid("server_instance_id")?,
                    capabilities,
                }
            }
            Kind::RealmOpen => {
                keys(&["request_id", "role"])?;
                Self::RealmOpen {
                    request_id: uuid("request_id")?,
                    role: Role::parse(&v["role"])?,
                }
            }
            Kind::RealmReady => {
                keys(&[
                    "request_id",
                    "role",
                    "realm_id",
                    "resume_token",
                    "remaining_ms",
                ])?;
                let remaining_ms = v["remaining_ms"]
                    .as_u64()
                    .filter(|n| (1..=86_400_000).contains(n))
                    .ok_or(Error::Invalid)?;
                Self::RealmReady {
                    request_id: uuid("request_id")?,
                    role: Role::parse(&v["role"])?,
                    realm_id: uuid("realm_id")?,
                    resume_token: token()?,
                    remaining_ms,
                }
            }
            Kind::RealmResume => {
                keys(&["request_id", "realm_id", "resume_token"])?;
                Self::RealmResume {
                    request_id: uuid("request_id")?,
                    realm_id: uuid("realm_id")?,
                    resume_token: token()?,
                }
            }
            Kind::RealmClose | Kind::RealmClosed => {
                keys(&["request_id", "realm_id"])?;
                let request_id = uuid("request_id")?;
                let realm_id = uuid("realm_id")?;
                if kind == Kind::RealmClose {
                    Self::RealmClose {
                        request_id,
                        realm_id,
                    }
                } else {
                    Self::RealmClosed {
                        request_id,
                        realm_id,
                    }
                }
            }
            Kind::Open => {
                keys(&["request_id", "realm_id", "kind"])?;
                Self::Open {
                    request_id: uuid("request_id")?,
                    realm_id: uuid("realm_id")?,
                    kind: ChannelKind::parse(&v["kind"])?,
                }
            }
            Kind::Opened => {
                keys(&["request_id", "credit"])?;
                if v["credit"].as_u64() != Some(limits::CREDIT as u64) {
                    return Err(Error::Invalid);
                }
                Self::Opened {
                    request_id: uuid("request_id")?,
                }
            }
            Kind::Close | Kind::Goaway => {
                keys(&["reason"])?;
                let reason = Reason::parse(&v["reason"])?;
                if kind == Kind::Close {
                    Self::Close { reason }
                } else {
                    Self::Goaway { reason }
                }
            }
            Kind::Ping | Kind::Pong => {
                keys(&["id"])?;
                let id = uuid("id")?;
                if kind == Kind::Ping {
                    Self::Ping { id }
                } else {
                    Self::Pong { id }
                }
            }
            Kind::Error => {
                keys(&["request_id", "code"])?;
                Self::Error {
                    request_id: uuid("request_id")?,
                    code: ErrorCode::parse(&v["code"])?,
                }
            }
            _ => return Err(Error::Invalid),
        })
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        // Bound the only publicly constructible variable-size control before cloning it.
        if let Self::Hello { capabilities, .. } = self {
            if !(2..=CAPABILITIES.len()).contains(&capabilities.len()) {
                return Err(Error::Invalid);
            }
            let mut next = 0;
            for (i, cap) in capabilities.iter().enumerate() {
                let position = CAPABILITIES
                    .iter()
                    .position(|known| *known == cap)
                    .ok_or(Error::Invalid)?;
                if position < next || (i < 2 && position != i) {
                    return Err(Error::Invalid);
                }
                next = position + 1;
            }
        }
        let v = match self {
            Self::Connect { state_dir } => json!({"version":1,"state_dir":state_dir}),
            Self::Attach {
                expected_instance_id,
            } => json!({"version":1,"expected_instance_id":expected_instance_id}),
            Self::Hello {
                server_instance_id,
                capabilities,
            } => {
                json!({"version":1,"api_version":1,"server_instance_id":server_instance_id,"capabilities":capabilities})
            }
            Self::RealmOpen { request_id, role } => {
                json!({"request_id":request_id,"role":role.as_str()})
            }
            Self::RealmReady {
                request_id,
                role,
                realm_id,
                resume_token,
                remaining_ms,
            } => {
                json!({"request_id":request_id,"role":role.as_str(),"realm_id":realm_id,"resume_token":resume_token.wire_text(),"remaining_ms":remaining_ms})
            }
            Self::RealmResume {
                request_id,
                realm_id,
                resume_token,
            } => {
                json!({"request_id":request_id,"realm_id":realm_id,"resume_token":resume_token.wire_text()})
            }
            Self::RealmClose {
                request_id,
                realm_id,
            }
            | Self::RealmClosed {
                request_id,
                realm_id,
            } => json!({"request_id":request_id,"realm_id":realm_id}),
            Self::Open {
                request_id,
                realm_id,
                kind,
            } => json!({"request_id":request_id,"realm_id":realm_id,"kind":kind.as_str()}),
            Self::Opened { request_id } => json!({"request_id":request_id,"credit":limits::CREDIT}),
            Self::Close { reason } | Self::Goaway { reason } => json!({"reason":reason.as_str()}),
            Self::Ping { id } | Self::Pong { id } => json!({"id":id}),
            Self::Error { request_id, code } => {
                json!({"request_id":request_id,"code":code.as_str()})
            }
            Self::Window { consumed } => {
                if *consumed == 0 {
                    return Err(Error::Invalid);
                }
                return Ok(consumed.to_be_bytes().to_vec());
            }
            Self::HalfClose | Self::Closed => return Ok(Vec::new()),
        };
        let bytes = codec::encode(&v, codec::budget(self.kind().max_payload(), 4, 64))?;
        // Public enum constructors must satisfy exactly the same contract as ingress.
        Self::parse(self.kind(), &bytes)?;
        Ok(bytes)
    }
}
/// Checks immutable frame metadata; current owner/phase/correlation is the host's job.
pub(crate) fn validate_id(id: Uuid) -> Result<()> {
    nonnil(id).map(|_| ())
}
