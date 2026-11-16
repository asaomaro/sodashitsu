use crate::{Error, Id, Result, limits, types::*};
use serde::Serialize;
use serde_json::Value;
use std::fmt;

/// An opaque reference, never a permission or a path to execute.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct ExtensionKey(String);
impl ExtensionKey {
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() > limits::KEY_BYTES {
            return Err(Error::Limit);
        }
        if text.is_empty() || text.chars().any(char::is_control) {
            return Err(Error::Invalid);
        }
        Ok(Self(text.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl fmt::Debug for ExtensionKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExtensionKey")
            .field("bytes", &self.0.len())
            .finish()
    }
}

/// Immutable value identity only. Registry/Source/provider guards grant access.
/// ```compile_fail
/// let _: sodashitsu_apps::CallTarget = serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct CallTarget {
    workspace_id: Id,
    tab_id: Id,
    pane_id: Id,
    instance_id: Id,
    run_id: Id,
    registration_version: Id,
    extension_key: ExtensionKey,
}
impl CallTarget {
    pub fn from_value(value: Value) -> Result<Self> {
        bounded(&value, budget(limits::TARGET_BYTES, 2, 16))?;
        let mut map = object(value)?;
        keys(
            &map,
            &[
                "workspace_id",
                "tab_id",
                "pane_id",
                "instance_id",
                "run_id",
                "registration_version",
                "extension_key",
            ],
        )?;
        Ok(Self {
            workspace_id: Id::parse(&text(map.remove("workspace_id"))?)?,
            tab_id: Id::parse(&text(map.remove("tab_id"))?)?,
            pane_id: Id::parse(&text(map.remove("pane_id"))?)?,
            instance_id: Id::parse(&text(map.remove("instance_id"))?)?,
            run_id: Id::parse(&text(map.remove("run_id"))?)?,
            registration_version: Id::parse(&text(map.remove("registration_version"))?)?,
            extension_key: ExtensionKey::parse(&text(map.remove("extension_key"))?)?,
        })
    }
    pub fn workspace_id(&self) -> Id {
        self.workspace_id
    }
    pub fn tab_id(&self) -> Id {
        self.tab_id
    }
    pub fn pane_id(&self) -> Id {
        self.pane_id
    }
    pub fn instance_id(&self) -> Id {
        self.instance_id
    }
    pub fn run_id(&self) -> Id {
        self.run_id
    }
    pub fn registration_version(&self) -> Id {
        self.registration_version
    }
    pub fn extension_key(&self) -> &ExtensionKey {
        &self.extension_key
    }
}
impl fmt::Debug for CallTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CallTarget")
            .field("workspace_id", &self.workspace_id)
            .field("tab_id", &self.tab_id)
            .field("pane_id", &self.pane_id)
            .field("instance_id", &self.instance_id)
            .field("run_id", &self.run_id)
            .field("registration_version", &self.registration_version)
            .finish_non_exhaustive()
    }
}
