use crate::{Error, Result, limits};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sodashitsu_protocol::json::{self, Limits};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Claude,
    Codex,
    Muse,
    Agy,
    Copilot,
    Bob,
    Grok,
    Cursor,
}

impl From<sodashitsu_protocol::agent_report::Engine> for Kind {
    fn from(engine: sodashitsu_protocol::agent_report::Engine) -> Self {
        use sodashitsu_protocol::agent_report::Engine;
        match engine {
            Engine::Claude => Self::Claude,
            Engine::Codex => Self::Codex,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Idle,
    Working,
    Blocked,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    ScreenIdle,
    ScreenWorking,
    ScreenBlocked,
    None,
}
impl Evidence {
    pub fn state(self) -> State {
        match self {
            Self::ScreenIdle => State::Idle,
            Self::ScreenWorking => State::Working,
            Self::ScreenBlocked => State::Blocked,
            Self::None => State::Unknown,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Observed,
    Unrecognized,
    Unknown,
    NotRunning,
    Stale,
    Unsupported,
}

fn id(value: &str) -> Result<Uuid> {
    let id = Uuid::parse_str(value).map_err(|_| Error::Invalid)?;
    if id.is_nil() || value != id.hyphenated().to_string() {
        return Err(Error::Invalid);
    }
    Ok(id)
}
fn ids(workspace: Uuid, pane: Uuid, run: Uuid) -> Result<()> {
    if workspace.is_nil()
        || pane.is_nil()
        || run.is_nil()
        || workspace == pane
        || workspace == run
        || pane == run
    {
        Err(Error::Invalid)
    } else {
        Ok(())
    }
}
fn decode(bytes: &[u8], max: usize) -> Result<Value> {
    let value = json::parse(
        bytes,
        Limits {
            input_bytes: max,
            output_bytes: max,
            max_depth: 4,
            max_nodes: 48,
        },
    )
    .map_err(|e| match e {
        json::Error::InvalidJson | json::Error::DuplicateKey => Error::Invalid,
        _ => Error::Limit,
    })?;
    if !value.is_object() {
        return Err(Error::Invalid);
    }
    Ok(value)
}
fn encode(value: &impl Serialize, max: usize) -> Result<Vec<u8>> {
    // All fields are private, fixed-size scalars/enums; no unbounded text can reach this encoder.
    let bytes = serde_json::to_vec(value).map_err(|_| Error::Invalid)?;
    if bytes.len() > max {
        return Err(Error::Limit);
    }
    Ok(bytes)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Request {
    workspace_id: Uuid,
    pane_id: Uuid,
    run_id: Uuid,
}
impl Request {
    pub fn new(workspace_id: Uuid, pane_id: Uuid, run_id: Uuid) -> Result<Self> {
        ids(workspace_id, pane_id, run_id)?;
        Ok(Self {
            workspace_id,
            pane_id,
            run_id,
        })
    }
    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }
    pub fn pane_id(&self) -> Uuid {
        self.pane_id
    }
    pub fn run_id(&self) -> Uuid {
        self.run_id
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::parse_value(decode(bytes, limits::REQUEST_BYTES)?)
    }

    /// Validate a value from an already size-bounded transport.
    pub fn parse_value(value: Value) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            workspace_id: String,
            pane_id: String,
            run_id: String,
        }
        let raw: Raw = serde_json::from_value(value).map_err(|_| Error::Invalid)?;
        Self::new(id(&raw.workspace_id)?, id(&raw.pane_id)?, id(&raw.run_id)?)
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        encode(self, limits::REQUEST_BYTES)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Agent {
    id: Uuid,
    kind: Kind,
    state: State,
    evidence: Evidence,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<sodashitsu_protocol::agent_names::AgentName>,
}
impl Agent {
    pub fn new(id: Uuid, kind: Kind, evidence: Evidence) -> Result<Self> {
        if id.is_nil() {
            return Err(Error::Invalid);
        }
        Ok(Self {
            id,
            kind,
            state: evidence.state(),
            evidence,
            name: None,
        })
    }
    pub fn id(&self) -> Uuid {
        self.id
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn name(&self) -> Option<sodashitsu_protocol::agent_names::AgentName> {
        self.name
    }
    pub fn with_name(mut self, name: Option<sodashitsu_protocol::agent_names::AgentName>) -> Self {
        self.name = name;
        self
    }
    pub fn evidence(&self) -> Evidence {
        self.evidence
    }
    fn parse(value: Value) -> Result<Self> {
        if !value.is_object() {
            return Err(Error::Invalid);
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            id: String,
            kind: Kind,
            state: State,
            evidence: Evidence,
        }
        let name = match value.get("name") {
            None => None,
            Some(v) => Some(serde_json::from_value(v.clone()).map_err(|_| Error::Invalid)?),
        };
        let mut value = value;
        value.as_object_mut().ok_or(Error::Invalid)?.remove("name");
        let raw: Raw = serde_json::from_value(value).map_err(|_| Error::Invalid)?;
        let result = Self::new(id(&raw.id)?, raw.kind, raw.evidence)?.with_name(name);
        if result.state != raw.state {
            return Err(Error::Invalid);
        }
        Ok(result)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Reply {
    version: u8,
    workspace_id: Uuid,
    pane_id: Uuid,
    run_id: Uuid,
    observed_at: u64,
    expires_at: u64,
    status: Status,
    agent: Option<Agent>,
}
impl Reply {
    pub fn new(
        request: Request,
        observed_at: u64,
        status: Status,
        agent: Option<Agent>,
    ) -> Result<Self> {
        if observed_at == 0
            || observed_at > limits::SAFE_INTEGER - limits::FRESH_MS
            || (status == Status::Observed) != agent.is_some()
            || agent.is_some_and(|a| {
                [request.workspace_id, request.pane_id, request.run_id].contains(&a.id)
            })
        {
            return Err(Error::Invalid);
        }
        Ok(Self {
            version: 1,
            workspace_id: request.workspace_id,
            pane_id: request.pane_id,
            run_id: request.run_id,
            observed_at,
            expires_at: observed_at + limits::FRESH_MS,
            status,
            agent,
        })
    }
    pub fn request(&self) -> Request {
        Request {
            workspace_id: self.workspace_id,
            pane_id: self.pane_id,
            run_id: self.run_id,
        }
    }
    pub fn observed_at(&self) -> u64 {
        self.observed_at
    }
    pub fn expires_at(&self) -> u64 {
        self.expires_at
    }
    pub fn status(&self) -> Status {
        self.status
    }
    pub fn agent(&self) -> Option<Agent> {
        self.agent
    }
    pub fn with_agent_name(
        mut self,
        name: Option<sodashitsu_protocol::agent_names::AgentName>,
    ) -> Self {
        self.agent = self.agent.map(|agent| agent.with_name(name));
        self
    }
    pub fn fresh_at(&self, now: u64) -> bool {
        now >= self.observed_at && now < self.expires_at
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            version: u8,
            workspace_id: String,
            pane_id: String,
            run_id: String,
            observed_at: u64,
            expires_at: u64,
            status: Status,
            agent: Value,
        }
        let raw: Raw = serde_json::from_value(decode(bytes, limits::REPLY_BYTES)?)
            .map_err(|_| Error::Invalid)?;
        let agent = if raw.agent.is_null() {
            None
        } else {
            Some(Agent::parse(raw.agent)?)
        };
        let result = Self::new(
            Request::new(id(&raw.workspace_id)?, id(&raw.pane_id)?, id(&raw.run_id)?)?,
            raw.observed_at,
            raw.status,
            agent,
        )?;
        if raw.version != 1 || raw.expires_at != result.expires_at {
            return Err(Error::Invalid);
        }
        Ok(result)
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        encode(self, limits::REPLY_BYTES)
    }
}

#[cfg(test)]
mod tests;
