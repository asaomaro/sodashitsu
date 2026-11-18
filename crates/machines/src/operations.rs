mod book;
use crate::{Error, RemoteDirectory, Result, Target, codec, id, limits, nonnil, profile};
pub use book::{Admission, Book, Failure, Record, SaveEffect, Status};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Add {
        label: String,
        target: Target,
        remote_state_dir: RemoteDirectory,
    },
    Replace {
        machine_id: Uuid,
        label: String,
        target: Target,
        remote_state_dir: RemoteDirectory,
    },
    Rename {
        machine_id: Uuid,
        label: String,
    },
    Enable {
        machine_id: Uuid,
    },
    Disable {
        machine_id: Uuid,
    },
    Remove {
        machine_id: Uuid,
    },
    Reconnect {
        machine_id: Uuid,
    },
}
impl Change {
    fn validate(&self) -> Result<()> {
        match self {
            Self::Add { label, .. } => profile::label(label),
            Self::Replace {
                machine_id, label, ..
            }
            | Self::Rename { machine_id, label } => {
                nonnil(*machine_id)?;
                profile::label(label)?;
                if label == &machine_id.to_string() {
                    return Err(Error::Invalid);
                }
                Ok(())
            }
            Self::Enable { machine_id }
            | Self::Disable { machine_id }
            | Self::Remove { machine_id }
            | Self::Reconnect { machine_id } => nonnil(*machine_id).map(|_| ()),
        }
    }
    pub fn machine_id(&self) -> Option<Uuid> {
        match self {
            Self::Add { .. } => None,
            Self::Replace { machine_id, .. }
            | Self::Rename { machine_id, .. }
            | Self::Enable { machine_id }
            | Self::Disable { machine_id }
            | Self::Remove { machine_id }
            | Self::Reconnect { machine_id } => Some(*machine_id),
        }
    }
    fn parse(v: &Value) -> Result<Self> {
        let kind = codec::text(&v["kind"])?;
        let machine = || id(codec::text(&v["machine_id"])?);
        let name = || codec::text(&v["label"]).map(String::from);
        let target = || Target::parse(codec::text(&v["target"])?);
        let dir = || RemoteDirectory::parse(codec::text(&v["remote_state_dir"])?);
        let result = match kind {
            "add" => {
                codec::keys(v, &["kind", "label", "target", "remote_state_dir"])?;
                Self::Add {
                    label: name()?,
                    target: target()?,
                    remote_state_dir: dir()?,
                }
            }
            "replace" => {
                codec::keys(
                    v,
                    &["kind", "machine_id", "label", "target", "remote_state_dir"],
                )?;
                Self::Replace {
                    machine_id: machine()?,
                    label: name()?,
                    target: target()?,
                    remote_state_dir: dir()?,
                }
            }
            "rename" => {
                codec::keys(v, &["kind", "machine_id", "label"])?;
                Self::Rename {
                    machine_id: machine()?,
                    label: name()?,
                }
            }
            "enable" | "disable" | "remove" | "reconnect" => {
                codec::keys(v, &["kind", "machine_id"])?;
                match kind {
                    "enable" => Self::Enable {
                        machine_id: machine()?,
                    },
                    "disable" => Self::Disable {
                        machine_id: machine()?,
                    },
                    "remove" => Self::Remove {
                        machine_id: machine()?,
                    },
                    _ => Self::Reconnect {
                        machine_id: machine()?,
                    },
                }
            }
            _ => return Err(Error::Invalid),
        };
        result.validate()?;
        Ok(result)
    }
    fn value(&self) -> Value {
        match self {
            Self::Add {
                label,
                target,
                remote_state_dir,
            } => {
                json!({"kind":"add","label":label,"target":target,"remote_state_dir":remote_state_dir})
            }
            Self::Replace {
                machine_id,
                label,
                target,
                remote_state_dir,
            } => {
                json!({"kind":"replace","machine_id":machine_id,"label":label,"target":target,"remote_state_dir":remote_state_dir})
            }
            Self::Rename { machine_id, label } => {
                json!({"kind":"rename","machine_id":machine_id,"label":label})
            }
            Self::Enable { machine_id }
            | Self::Disable { machine_id }
            | Self::Remove { machine_id }
            | Self::Reconnect { machine_id } => {
                let kind = match self {
                    Self::Enable { .. } => "enable",
                    Self::Disable { .. } => "disable",
                    Self::Remove { .. } => "remove",
                    _ => "reconnect",
                };
                json!({"kind":kind,"machine_id":machine_id})
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct OperationRef {
    runtime_id: Uuid,
    operation_id: Uuid,
}
impl OperationRef {
    pub fn new(runtime_id: Uuid, operation_id: Uuid) -> Result<Self> {
        nonnil(runtime_id)?;
        nonnil(operation_id)?;
        if runtime_id == operation_id {
            return Err(Error::Invalid);
        }
        Ok(Self {
            runtime_id,
            operation_id,
        })
    }
    pub fn runtime_id(&self) -> Uuid {
        self.runtime_id
    }
    pub fn operation_id(&self) -> Uuid {
        self.operation_id
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let v: Value = codec::parse(bytes, codec::budget(limits::REQUEST_BYTES, 4, 64))?;
        codec::keys(&v, &["runtime_id", "operation_id"])?;
        Self::new(
            id(codec::text(&v["runtime_id"])?)?,
            id(codec::text(&v["operation_id"])?)?,
        )
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        codec::encode(self, codec::budget(limits::REQUEST_BYTES, 4, 64))
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeRequest {
    reference: OperationRef,
    expected_revision: Uuid,
    change: Change,
}
impl ChangeRequest {
    pub fn new(reference: OperationRef, expected_revision: Uuid, change: Change) -> Result<Self> {
        nonnil(expected_revision)?;
        change.validate()?;
        if [reference.runtime_id, reference.operation_id].contains(&expected_revision)
            || change.machine_id().is_some_and(|m| {
                [
                    reference.runtime_id,
                    reference.operation_id,
                    expected_revision,
                ]
                .contains(&m)
            })
        {
            return Err(Error::Invalid);
        }
        let result = Self {
            reference,
            expected_revision,
            change,
        };
        result.encode()?;
        Ok(result)
    }
    pub fn reference(&self) -> OperationRef {
        self.reference
    }
    pub fn expected_revision(&self) -> Uuid {
        self.expected_revision
    }
    pub fn change(&self) -> &Change {
        &self.change
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let v: Value = codec::parse(bytes, codec::budget(limits::REQUEST_BYTES, 4, 64))?;
        codec::keys(
            &v,
            &["runtime_id", "operation_id", "expected_revision", "change"],
        )?;
        Self::new(
            OperationRef::new(
                id(codec::text(&v["runtime_id"])?)?,
                id(codec::text(&v["operation_id"])?)?,
            )?,
            id(codec::text(&v["expected_revision"])?)?,
            Change::parse(&v["change"])?,
        )
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        self.change.validate()?;
        codec::encode(
            &json!({"runtime_id":self.reference.runtime_id,"operation_id":self.reference.operation_id,"expected_revision":self.expected_revision,"change":self.change.value()}),
            codec::budget(limits::REQUEST_BYTES, 4, 64),
        )
    }
}
