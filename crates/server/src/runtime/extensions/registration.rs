//! Current registration metadata; full Entry payloads live only in bounded jobs.
use super::{
    super::{Error, Result, lifecycle::ConnectionGrant},
    controller_error,
};
use serde::de::Error as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sodashitsu_extension_host::{
    controller::{
        Controller,
        actions::WriteTicket,
        registration::{RegistrationRead, RegistrationTarget},
    },
    registration::{Document, EditError, RegistrationEdit, RegistrationEditKind},
    store::{StoreError, edit::SourceVersion},
};
use uuid::Uuid;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::runtime) enum Target {
    User {},
    Project {
        #[serde(deserialize_with = "canonical_workspace_id")]
        workspace_id: Uuid,
    },
}
fn canonical_workspace_id<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Uuid, D::Error> {
    let text = String::deserialize(deserializer)?;
    let id = Uuid::parse_str(&text).map_err(|_| D::Error::custom("invalid workspace UUID"))?;
    if id.is_nil() || id.to_string() != text {
        return Err(D::Error::custom("invalid workspace UUID"));
    }
    Ok(id)
}
impl Target {
    pub fn core(self) -> Result<RegistrationTarget> {
        match self {
            Self::User {} => Ok(RegistrationTarget::User),
            Self::Project { workspace_id } if !workspace_id.is_nil() => {
                RegistrationTarget::project(workspace_id.to_string())
                    .map_err(|_| Error::InvalidInput)
            }
            Self::Project { .. } => Err(Error::InvalidInput),
        }
    }
    pub(super) fn from_core(value: &RegistrationTarget) -> Result<Self> {
        match value {
            RegistrationTarget::User => Ok(Self::User {}),
            RegistrationTarget::Project { workspace_id } => Ok(Self::Project {
                workspace_id: Uuid::parse_str(workspace_id).map_err(|_| Error::Internal)?,
            }),
        }
    }
}
pub(in crate::runtime) struct EditRequest {
    pub operation_id: Uuid,
    pub target: Target,
    pub version: SourceVersion,
    pub edit: RegistrationEdit,
    pub grant: ConnectionGrant,
}
/// Contains no Entry, raw document, path, argv or grant. At most 1 KiB on wire.
#[derive(Clone)]
pub(super) struct Descriptor {
    pub(super) kind: RegistrationEditKind,
    pub(super) target: Target,
    pub(super) id: String,
}
impl Descriptor {
    pub fn key(&self) -> String {
        match self.target {
            Target::User {} => format!("registration:user:{}", self.id),
            Target::Project { workspace_id } => {
                format!("registration:project:{workspace_id}:{}", self.id)
            }
        }
    }
    pub fn value(&self) -> Value {
        let kind = match self.kind {
            RegistrationEditKind::Add => "registration_add",
            RegistrationEditKind::Replace => "registration_replace",
            RegistrationEditKind::Remove => "registration_remove",
        };
        json!({"kind":kind,"target":self.target,"id":self.id,"may_stop_run":self.kind!=RegistrationEditKind::Add})
    }
}
impl EditRequest {
    pub(super) fn descriptor(&self) -> Result<Descriptor> {
        if self.operation_id.is_nil() {
            return Err(Error::InvalidInput);
        }
        let target = self.target.core()?;
        // Use the current model's validation without duplicating its ID/scope rules.
        // A valid replace/remove naturally finds no entry in this empty document;
        // existence is checked against the real source by the owned store write.
        match Document::empty().plan_edit(target.scope(), &self.edit) {
            Ok(_) | Err(EditError::EntryMissing) => {}
            Err(_) => return Err(Error::InvalidInput),
        }
        Ok(Descriptor {
            kind: self.edit.kind(),
            target: self.target,
            id: self.edit.id().to_owned(),
        })
    }
}
pub(super) fn apply(controller: &Controller, request: EditRequest) -> Result<WriteTicket> {
    request.grant.check()?;
    let target = request.target.core()?;
    controller
        .edit_registration(
            &request.grant.id().to_string(),
            target,
            request.version,
            request.edit,
        )
        .map_err(controller_error)
}
pub(super) fn value(read: RegistrationRead) -> Result<Value> {
    let target = Target::from_core(read.target())?;
    let path = read.path();
    let (status, exists, version, document, problem) = match read.result() {
        Ok(snapshot) => (
            "ready",
            Some(snapshot.exists()),
            Some(snapshot.version().as_hex()),
            Some(snapshot.document().to_value()),
            None,
        ),
        Err(error) => {
            let (status, problem) = match error {
                StoreError::ConfigurationInvalid => ("invalid", "configuration_invalid"),
                StoreError::ConfigurationUnreadable => ("unreadable", "configuration_unreadable"),
                StoreError::ConfigurationUnsafe => ("unsafe", "configuration_unsafe"),
                StoreError::ConfigurationChanged => return Err(Error::Conflict),
                StoreError::Persistence(_) => return Err(Error::Unavailable),
                _ => return Err(Error::Internal),
            };
            (status, None, None, None, Some(problem))
        }
    };
    Ok(
        json!({"target":target,"root":read.root(),"path":path.to_string_lossy(),"status":status,"exists":exists,"version":version,"document":document,"problem":problem}),
    )
}
