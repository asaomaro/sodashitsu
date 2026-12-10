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

use super::{
    Controller,
    actions::WriteTicket,
    reconcile::{CheckError, Files},
};
use crate::{
    registration::{RegistrationEdit, RegistrationEditKind},
    store::{
        StoreResult,
        edit::{ConfigLocation, ConfigSnapshot, SourceVersion},
    },
};

impl BoundRegistration {
    fn location(&self, files: &Files) -> ConfigLocation {
        match &self.target {
            RegistrationTarget::User => files.user_registration_location(),
            RegistrationTarget::Project { .. } => ConfigLocation::Project {
                root: self.root.as_ref().expect("resolved project binding").into(),
            },
        }
    }
}
/// A read of the captured source, including fixed diagnostic failures.
/// Getting this value never grants permission to execute an extension.
pub struct RegistrationRead {
    binding: BoundRegistration,
    location: ConfigLocation,
    result: StoreResult<ConfigSnapshot>,
}
impl RegistrationRead {
    pub fn target(&self) -> &RegistrationTarget {
        self.binding.target()
    }
    pub fn root(&self) -> Option<&str> {
        self.binding.root()
    }
    pub fn path(&self) -> std::path::PathBuf {
        self.location.path()
    }
    pub fn result(&self) -> &StoreResult<ConfigSnapshot> {
        &self.result
    }
}
impl fmt::Debug for RegistrationRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegistrationRead")
            .field("scope", &self.target().scope())
            .field("ready", &self.result.is_ok())
            .finish_non_exhaustive()
    }
}
impl Controller {
    pub fn bound_registration_targets(&self) -> Vec<BoundRegistration> {
        self.shared.registry.bound_registration_targets()
    }
    pub fn registration_binding_is_current(&self, binding: &BoundRegistration) -> bool {
        self.shared
            .registry
            .registration_binding_is_current(binding)
    }
    pub fn bind_registration(
        &self,
        target: &RegistrationTarget,
    ) -> Result<BoundRegistration, Error> {
        self.shared.registry.registration_target(target)
    }
    pub fn registration_location(&self, binding: &BoundRegistration) -> ConfigLocation {
        binding.location(&self.shared.files)
    }
    pub fn registration_io_pool(&self) -> sodashitsu_persist::operation::OperationPool {
        self.shared.files.pool().clone()
    }
    /// Trusted caller starts one nonblocking operation; no file IO or auth locks in `start`.
    pub fn start_bound_registration_write(
        &self,
        client: &str,
        binding: &BoundRegistration,
        start: impl FnOnce(&ConfigLocation) -> StoreResult<crate::store::WriteOperation>,
    ) -> Result<WriteTicket, Error> {
        self.screen(client)?;
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        let location = binding.location(&self.shared.files);
        self.screen(client)?;
        self.shared
            .start_registration_write(binding, || start(&location))
    }
    /// Trusted read; the product HTTP owner authenticates the caller.
    pub async fn read_registration(
        &self,
        target: RegistrationTarget,
    ) -> Result<RegistrationRead, Error> {
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        let binding = self.shared.registry.registration_target(&target)?;
        let location = binding.location(&self.shared.files);
        let result = self
            .shared
            .files
            .read(
                binding.epoch,
                self.shared
                    .files
                    .registration_store()
                    .inspect(location.clone()),
            )
            .await?
            .ok_or(Error::Check(CheckError::Transient))?;
        if self.shared.registry.registration_target(&target)? != binding {
            return Err(Error::StaleRegistration);
        }
        Ok(RegistrationRead {
            binding,
            location,
            result,
        })
    }
    pub fn edit_registration(
        &self,
        client: &str,
        target: RegistrationTarget,
        version: SourceVersion,
        edit: RegistrationEdit,
    ) -> Result<WriteTicket, Error> {
        self.screen(client)?;
        edit.validate(target.scope())
            .map_err(|_| Error::Store(crate::store::StoreError::InvalidInput))?;
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        let binding = self.shared.registry.registration_target(&target)?;
        let location = binding.location(&self.shared.files);
        let id = edit.id().to_owned();
        let isolate = edit.kind() != RegistrationEditKind::Add;
        let replacement = edit.entry().cloned();
        self.screen(client)?;
        let ticket = self.shared.start_registration_write(&binding, || {
            self.shared
                .files
                .registration_store()
                .edit(location, version, edit)
        })?;
        if isolate {
            self.shared.isolate(ticket.epoch, |desired| {
                desired.scope == target.scope()
                    && desired.root == binding.root
                    && desired.entry.id() == id
                    && replacement
                        .as_ref()
                        .is_none_or(|entry| entry != &desired.entry)
            });
        }
        Ok(ticket)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::{
        controller::model::{RootBinding, SessionSnapshot, Workspace},
        store::StoreError,
    };
    use std::{
        collections::BTreeMap,
        os::unix::fs::{DirBuilderExt, PermissionsExt},
        path::PathBuf,
    };
    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[tokio::test]
    async fn current_reads_do_not_publish_initialize_or_repair_any_source() {
        let temp = Temp(std::env::temp_dir().join(format!(
            "soda-registration-read-{}",
            super::super::model::RunId::new().unwrap().as_str()
        )));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&temp.0)
            .unwrap();
        let controller = Controller::new(super::super::Options::new(
            temp.0.clone(),
            temp.0.clone(),
            temp.0.clone(),
        ))
        .unwrap();
        let epoch = controller.shared.registry.begin().unwrap();
        let mut watch = controller.watch();
        watch.borrow_and_update();
        let user = controller
            .read_registration(RegistrationTarget::User)
            .await
            .unwrap();
        assert!(!user.result().as_ref().unwrap().exists());
        assert_eq!(std::fs::read_dir(&temp.0).unwrap().count(), 0);
        assert!(!watch.has_changed().unwrap());
        let project = temp.0.join("project");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&project)
            .unwrap();
        let id = super::super::model::RunId::new()
            .unwrap()
            .as_str()
            .to_owned();
        let workspace = Workspace {
            id: id.clone(),
            cwd: project.to_str().unwrap().into(),
            project_dir: Some(project.to_str().unwrap().into()),
        };
        controller
            .shared
            .registry
            .publish(SessionSnapshot {
                workspaces: vec![workspace.clone()],
                panes: vec![],
            })
            .unwrap();
        controller
            .shared
            .registry
            .publish_roots(
                epoch,
                BTreeMap::from([(
                    id.clone(),
                    RootBinding {
                        folder: workspace.folder(),
                        root: Some(project.to_str().unwrap().into()),
                    },
                )]),
            )
            .unwrap();
        let value = controller
            .read_registration(RegistrationTarget::project(id).unwrap())
            .await
            .unwrap();
        assert_eq!(value.root(), project.to_str());
        assert_eq!(value.path(), project.join(".soda/extensions.json"));
        assert!(!value.result().as_ref().unwrap().exists());
        assert!(!project.join(".soda").exists());
        assert!(!watch.has_changed().unwrap());
        let invalid = br#"{"schema_version":99,"extensions":[]}"#;
        std::fs::write(user.path(), invalid).unwrap();
        std::fs::set_permissions(user.path(), std::fs::Permissions::from_mode(0o600)).unwrap();
        let value = controller
            .read_registration(RegistrationTarget::User)
            .await
            .unwrap();
        assert_eq!(
            value.result().as_ref().unwrap_err(),
            &StoreError::ConfigurationInvalid
        );
        assert_eq!(std::fs::read(user.path()).unwrap(), invalid);
        assert!(!watch.has_changed().unwrap());
        assert!(!format!("{value:?}").contains(temp.0.to_str().unwrap()));
        assert!(controller.stop().await.complete);
    }
}
