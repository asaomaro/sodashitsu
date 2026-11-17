use crate::{Id, Kind, RelativePath, Result, codec};
use serde::Serialize;
use serde_json::Value;
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Target {
    pane_id: Id,
    instance_id: Id,
}
impl Target {
    pub fn new(pane_id: Id, instance_id: Id) -> Self {
        Self {
            pane_id,
            instance_id,
        }
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(codec::parse(bytes)?)
    }
    /// Input must originate in a duplicate-rejecting parser.
    pub fn from_value(value: Value) -> Result<Self> {
        codec::keys(&value, &["pane_id", "instance_id"])?;
        Ok(Self::new(
            codec::id(&value["pane_id"])?,
            codec::id(&value["instance_id"])?,
        ))
    }
    pub fn pane_id(&self) -> Id {
        self.pane_id
    }
    pub fn instance_id(&self) -> Id {
        self.instance_id
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Prepare {
    pane_id: Id,
    instance_id: Id,
    kind: Kind,
    task_file: RelativePath,
}
impl Prepare {
    pub fn new(target: Target, kind: Kind, task_file: RelativePath) -> Self {
        Self {
            pane_id: target.pane_id,
            instance_id: target.instance_id,
            kind,
            task_file,
        }
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(codec::parse(bytes)?)
    }
    /// Input must originate in a duplicate-rejecting parser.
    pub fn from_value(value: Value) -> Result<Self> {
        codec::keys(&value, &["pane_id", "instance_id", "kind", "task_file"])?;
        Ok(Self::new(
            Target::new(
                codec::id(&value["pane_id"])?,
                codec::id(&value["instance_id"])?,
            ),
            Kind::parse(codec::text(&value["kind"])?)?,
            codec::path(&value["task_file"])?,
        ))
    }
    pub fn target(&self) -> Target {
        Target::new(self.pane_id, self.instance_id)
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn task_file(&self) -> &RelativePath {
        &self.task_file
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TaskRef {
    task_id: Id,
}
impl TaskRef {
    pub fn new(task_id: Id) -> Self {
        Self { task_id }
    }
    pub fn task_id(&self) -> Id {
        self.task_id
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(codec::parse(bytes)?)
    }
    /// Input must originate in a duplicate-rejecting parser.
    pub fn from_value(value: Value) -> Result<Self> {
        codec::keys(&value, &["task_id"])?;
        Ok(Self::new(codec::id(&value["task_id"])?))
    }
}
