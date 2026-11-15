//! Trusted selectors and captured workspace bindings for current registration IO.
use super::{
    model::{Folder, is_uuid},
    runtime::Error,
};
use crate::registration::Scope;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistrationTarget {
    User,
    Project { workspace_id: String },
}
impl RegistrationTarget {
    pub fn project(workspace_id: impl Into<String>) -> Result<Self, Error> {
        let target = Self::Project {
            workspace_id: workspace_id.into(),
        };
        target.validate()?;
        Ok(target)
    }
    pub fn scope(&self) -> Scope {
        match self {
            Self::User => Scope::User,
            Self::Project { .. } => Scope::Project,
        }
    }
    pub(super) fn validate(&self) -> Result<(), Error> {
        if let Self::Project { workspace_id } = self
            && !is_uuid(workspace_id)
        {
            return Err(Error::Scope);
        }
        Ok(())
    }
}
/// Private fields prevent a caller from manufacturing a captured authority.
#[derive(Clone, PartialEq, Eq)]
pub struct BoundRegistration {
    pub(super) epoch: u64,
    pub(super) target: RegistrationTarget,
    pub(super) folder: Option<Folder>,
    pub(super) root: Option<String>,
}
impl BoundRegistration {
    pub fn target(&self) -> &RegistrationTarget {
        &self.target
    }
    pub fn root(&self) -> Option<&str> {
        self.root.as_deref()
    }
}
impl fmt::Debug for BoundRegistration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BoundRegistration")
            .field("scope", &self.target.scope())
            .finish_non_exhaustive()
    }
}
