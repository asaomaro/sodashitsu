use crate::{Error, Id, Kind, RelativePath, Result, codec};
use serde::{Deserialize, Serialize};
use serde_json::Value;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Preparing,
    Ready,
    Queued,
    Creating,
    Committed,
    Started,
    Failed,
    Cancelled,
    Unknown,
}
impl State {
    pub fn cancel_allowed(self) -> bool {
        matches!(
            self,
            Self::Preparing | Self::Ready | Self::Queued | Self::Creating
        )
    }
    pub fn terminal(self) -> bool {
        matches!(
            self,
            Self::Started | Self::Failed | Self::Cancelled | Self::Unknown
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveEffect {
    None,
    Replaced,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    TaskFileInvalid,
    TaskChanged,
    TaskUnavailable,
    TaskStale,
    TaskCancelled,
    TaskBusy,
    TaskSaveFailed,
    TaskSpawnFailed,
    TaskInternal,
    TaskResultUnknown,
}
/// Typed input is still validated: impossible successful outcomes are rejected.
pub struct StatusInput {
    pub task_id: Id,
    pub kind: Kind,
    pub task_file: RelativePath,
    pub state: State,
    pub pane_id: Option<Id>,
    pub run_id: Option<Id>,
    pub error: Option<ErrorCode>,
    pub save_effect: SaveEffect,
    pub cleanup_incomplete: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Status {
    task_id: Id,
    kind: Kind,
    task_file: RelativePath,
    state: State,
    pane_id: Option<Id>,
    run_id: Option<Id>,
    error: Option<ErrorCode>,
    save_effect: SaveEffect,
    cleanup_incomplete: bool,
    cancel_allowed: bool,
}
impl Status {
    pub fn new(input: StatusInput) -> Result<Self> {
        let StatusInput {
            task_id,
            kind,
            task_file,
            state,
            pane_id,
            run_id,
            error,
            save_effect,
            cleanup_incomplete,
        } = input;
        if run_id.is_some() && pane_id.is_none() {
            return Err(Error::Invalid);
        }
        if save_effect != SaveEffect::None && pane_id.is_none() {
            return Err(Error::Invalid);
        }
        if cleanup_incomplete && save_effect == SaveEffect::None {
            return Err(Error::Invalid);
        }
        match state {
            State::Preparing | State::Ready | State::Queued => {
                if pane_id.is_some()
                    || run_id.is_some()
                    || error.is_some()
                    || save_effect != SaveEffect::None
                    || cleanup_incomplete
                {
                    return Err(Error::Invalid);
                }
            }
            State::Creating => {
                if run_id.is_some() || error.is_some() {
                    return Err(Error::Invalid);
                }
            }
            State::Committed | State::Started => {
                if pane_id.is_none()
                    || run_id.is_none()
                    || error.is_some()
                    || save_effect != SaveEffect::Replaced
                    || cleanup_incomplete
                {
                    return Err(Error::Invalid);
                }
            }
            State::Failed => {
                if error.is_none() {
                    return Err(Error::Invalid);
                }
            }
            State::Cancelled => {
                if error != Some(ErrorCode::TaskCancelled) || run_id.is_some() {
                    return Err(Error::Invalid);
                }
            }
            State::Unknown => {
                if error != Some(ErrorCode::TaskResultUnknown) {
                    return Err(Error::Invalid);
                }
            }
        }
        Ok(Self {
            task_id,
            kind,
            task_file,
            state,
            pane_id,
            run_id,
            error,
            save_effect,
            cleanup_incomplete,
            cancel_allowed: state.cancel_allowed(),
        })
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(codec::parse(bytes)?)
    }
    /// Input must originate in a duplicate-rejecting parser.
    pub fn from_value(value: Value) -> Result<Self> {
        codec::keys(
            &value,
            &[
                "task_id",
                "kind",
                "task_file",
                "state",
                "pane_id",
                "run_id",
                "error",
                "save_effect",
                "cleanup_incomplete",
                "cancel_allowed",
            ],
        )?;
        let status = Self::new(StatusInput {
            task_id: codec::id(&value["task_id"])?,
            kind: Kind::parse(codec::text(&value["kind"])?)?,
            task_file: codec::path(&value["task_file"])?,
            state: serde_json::from_value(value["state"].clone()).map_err(|_| Error::Invalid)?,
            pane_id: codec::optional_id(&value["pane_id"])?,
            run_id: codec::optional_id(&value["run_id"])?,
            error: serde_json::from_value(value["error"].clone()).map_err(|_| Error::Invalid)?,
            save_effect: serde_json::from_value(value["save_effect"].clone())
                .map_err(|_| Error::Invalid)?,
            cleanup_incomplete: value["cleanup_incomplete"]
                .as_bool()
                .ok_or(Error::Invalid)?,
        })?;
        if value["cancel_allowed"].as_bool() != Some(status.cancel_allowed) {
            return Err(Error::Invalid);
        }
        Ok(status)
    }
    pub fn task_id(&self) -> Id {
        self.task_id
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn task_file(&self) -> &RelativePath {
        &self.task_file
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn pane_id(&self) -> Option<Id> {
        self.pane_id
    }
    pub fn run_id(&self) -> Option<Id> {
        self.run_id
    }
    pub fn error(&self) -> Option<ErrorCode> {
        self.error
    }
    pub fn save_effect(&self) -> SaveEffect {
        self.save_effect
    }
    pub fn cleanup_incomplete(&self) -> bool {
        self.cleanup_incomplete
    }
    pub fn cancel_allowed(&self) -> bool {
        self.cancel_allowed
    }
}
