//! Current native core session model. Validation never starts processes or performs IO.
pub mod graph_layout;
pub mod graph_links;
mod model;
mod operations;
mod workspace_organization;
pub use operations::{
    AppEdit, Change, Edge, Edit, EditError, EditOutcome, TaskPane, default_workspace_label,
    nearest_parent_split,
};
pub use workspace_organization::{
    OrganizationContainer, OrganizationDestination, OrganizationDirection, OrganizationEdit,
    OrganizationItem, OrganizationProjectedItem, OrganizationProjection,
};
mod validate;
pub use model::*;
use serde::{Deserialize, Serialize};
use std::io::Write;
use uuid::Uuid;
pub const GRAPH_COORDINATE_LIMIT: f64 = 1_000_000.0;
pub const MAX_PANES: usize = 64;
pub const MAX_VIEWS: usize = 64;
pub const MAX_TAB_VIEWS: usize = 8;
pub const MAX_EXTENSION_KEY_BYTES: usize = 2048;
pub const MAX_PROJECT_BYTES: usize = 4096;
pub const MAX_DOCUMENT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_JSON_DEPTH: usize = 48;
pub const MAX_LAYOUT_DEPTH: usize = 16;
pub const MAX_ENTITIES: usize = 8192;
pub const MAX_TEXT_BYTES: usize = 16 * 1024;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidJson,
    InvalidSession,
    LimitExceeded,
    Entropy,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidJson => "invalid session JSON",
            Self::InvalidSession => "invalid session",
            Self::LimitExceeded => "session exceeds budget",
            Self::Entropy => "session ID generation failed",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
pub fn new_id() -> Result<Uuid> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| Error::Entropy)?;
    Ok(uuid::Builder::from_random_bytes(bytes).into_uuid())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    schema_version: u16,
    snapshot: Snapshot,
    #[serde(default, deserialize_with = "optional_canonical_uuid")]
    ungrouped_before_group_id: Option<Uuid>,
}
#[derive(Serialize)]
struct View<'a> {
    schema_version: u16,
    snapshot: &'a Snapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    ungrouped_before_group_id: Option<Uuid>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SessionDocument(Snapshot, Vec<DesktopBinding>, Option<Uuid>);

/// Private, persistent desktop ownership metadata. It is deliberately omitted
/// from the public session representation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopBinding {
    #[serde(deserialize_with = "canonical_uuid")]
    pub device_id: Uuid,
    #[serde(deserialize_with = "canonical_uuid")]
    pub binding_revision: Uuid,
    pub engine: DesktopEngine,
    #[serde(deserialize_with = "canonical_uuid")]
    pub workspace_id: Uuid,
    #[serde(deserialize_with = "canonical_uuid")]
    pub tab_id: Uuid,
    #[serde(deserialize_with = "canonical_uuid")]
    pub pane_id: Uuid,
    #[serde(deserialize_with = "canonical_uuid")]
    pub run_id: Uuid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesktopEngine {
    Claude,
    Codex,
}

fn canonical_uuid<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Uuid, D::Error> {
    let text = String::deserialize(d)?;
    let id = Uuid::parse_str(&text).map_err(serde::de::Error::custom)?;
    if id.is_nil() || id.to_string() != text {
        return Err(serde::de::Error::custom("expected canonical non-nil UUID"));
    }
    Ok(id)
}

fn optional_canonical_uuid<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Uuid>, D::Error> {
    Option::<String>::deserialize(d)?
        .map(|text| {
            let id = Uuid::parse_str(&text).map_err(serde::de::Error::custom)?;
            if id.is_nil() || id.to_string() != text {
                return Err(serde::de::Error::custom("expected canonical non-nil UUID"));
            }
            Ok(id)
        })
        .transpose()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StorageWire {
    schema_version: u16,
    snapshot: Snapshot,
    #[serde(default)]
    desktop_bindings: Vec<DesktopBinding>,
    #[serde(default, deserialize_with = "optional_canonical_uuid")]
    ungrouped_before_group_id: Option<Uuid>,
}

#[derive(Serialize)]
struct StorageView<'a> {
    schema_version: u16,
    snapshot: &'a Snapshot,
    #[serde(skip_serializing_if = "<[DesktopBinding]>::is_empty")]
    desktop_bindings: &'a [DesktopBinding],
    #[serde(skip_serializing_if = "Option::is_none")]
    ungrouped_before_group_id: Option<Uuid>,
}
impl Serialize for SessionDocument {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        View {
            schema_version: 1,
            snapshot: &self.0,
            ungrouped_before_group_id: self.2,
        }
        .serialize(serializer)
    }
}
impl SessionDocument {
    pub fn new(snapshot: Snapshot) -> Result<Self> {
        validate::snapshot(&snapshot)?;
        let doc = Self(snapshot, Vec::new(), None);
        // The same serialized byte budget applies to public typed construction.
        doc.write_to(BoundedWriter { data: None, len: 0 })?;
        Ok(doc)
    }
    pub fn empty(saved_ms: u64) -> Self {
        Self(Snapshot::empty(saved_ms), Vec::new(), None)
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let wire = Self::decode_current(bytes)?;
        let mut doc = Self::new(wire.snapshot)?;
        doc.set_ungrouped_before_group_id(wire.ungrouped_before_group_id)?;
        Ok(doc)
    }

    /// Decode the current on-disk format, including private metadata.
    pub fn parse_storage(bytes: &[u8]) -> Result<Self> {
        budget_depth(bytes)?;
        let wire: StorageWire = serde_json::from_slice(bytes).map_err(|_| Error::InvalidJson)?;
        if wire.schema_version != 1 {
            return Err(Error::InvalidSession);
        }
        let mut doc = Self::new(wire.snapshot)?;
        doc.set_desktop_bindings(wire.desktop_bindings)?;
        doc.set_ungrouped_before_group_id(wire.ungrouped_before_group_id)?;
        Ok(doc)
    }

    pub fn ungrouped_before_group_id(&self) -> Option<Uuid> {
        self.2
    }

    pub fn set_ungrouped_before_group_id(&mut self, id: Option<Uuid>) -> Result<()> {
        if id.is_some_and(|id| !self.0.groups.iter().any(|group| group.id == id)) {
            return Err(Error::InvalidSession);
        }
        let previous = self.2;
        self.2 = id;
        if self.write_to(BoundedWriter { data: None, len: 0 }).is_err()
            || self.to_storage_json().is_err()
        {
            self.2 = previous;
            return Err(Error::LimitExceeded);
        }
        Ok(())
    }

    pub fn desktop_bindings(&self) -> &[DesktopBinding] {
        &self.1
    }

    pub fn set_desktop_bindings(&mut self, bindings: Vec<DesktopBinding>) -> Result<()> {
        use std::collections::HashSet;
        if bindings.len() > 64 {
            return Err(Error::LimitExceeded);
        }
        let (mut devices, mut panes, mut runs) = (HashSet::new(), HashSet::new(), HashSet::new());
        for b in &bindings {
            if [
                b.device_id,
                b.binding_revision,
                b.workspace_id,
                b.tab_id,
                b.pane_id,
                b.run_id,
            ]
            .iter()
            .any(Uuid::is_nil)
                || !devices.insert(b.device_id)
                || !panes.insert(b.pane_id)
                || !runs.insert(b.run_id)
            {
                return Err(Error::InvalidSession);
            }
        }
        let mut writer = BoundedWriter { data: None, len: 0 };
        serde_json::to_writer(
            &mut writer,
            &StorageView {
                schema_version: 1,
                snapshot: &self.0,
                ungrouped_before_group_id: self.2,
                desktop_bindings: &bindings,
            },
        )
        .map_err(|_| Error::LimitExceeded)?;
        self.1 = bindings;
        Ok(())
    }

    pub fn to_storage_json(&self) -> Result<Vec<u8>> {
        let mut writer = BoundedWriter {
            data: Some(Vec::new()),
            len: 0,
        };
        serde_json::to_writer(
            &mut writer,
            &StorageView {
                schema_version: 1,
                snapshot: &self.0,
                ungrouped_before_group_id: self.2,
                desktop_bindings: &self.1,
            },
        )
        .map_err(|_| Error::LimitExceeded)?;
        Ok(writer.data.expect("byte writer"))
    }

    /// Read one configured project from a remote document. The caller
    /// validates the path against the remote server's filesystem rules.
    pub fn configured_project(bytes: &[u8], workspace: Uuid) -> Result<Option<String>> {
        let mut matches = Self::decode_current(bytes)?
            .snapshot
            .workspaces
            .into_iter()
            .filter(|candidate| candidate.id == workspace);
        let project = matches.next().and_then(|candidate| candidate.project_dir);
        if matches.next().is_some() {
            return Err(Error::InvalidSession);
        }
        Ok(project)
    }

    fn decode_current(bytes: &[u8]) -> Result<Wire> {
        budget_depth(bytes)?;
        let wire: Wire = serde_json::from_slice(bytes).map_err(|_| Error::InvalidJson)?;
        if wire.schema_version != 1 {
            return Err(Error::InvalidSession);
        }
        Ok(wire)
    }
    pub fn snapshot(&self) -> &Snapshot {
        &self.0
    }
    pub fn into_snapshot(self) -> Snapshot {
        self.0
    }
    pub fn to_json(&self) -> Result<Vec<u8>> {
        Ok(self
            .write_to(BoundedWriter {
                data: Some(Vec::new()),
                len: 0,
            })?
            .data
            .expect("byte writer"))
    }
    fn write_to(&self, mut writer: BoundedWriter) -> Result<BoundedWriter> {
        serde_json::to_writer(
            &mut writer,
            &View {
                schema_version: 1,
                snapshot: &self.0,
                ungrouped_before_group_id: self.2,
            },
        )
        .map_err(|e| {
            if e.is_io() {
                Error::LimitExceeded
            } else {
                Error::InvalidJson
            }
        })?;
        Ok(writer)
    }
}
struct BoundedWriter {
    data: Option<Vec<u8>>,
    len: usize,
}
impl Write for BoundedWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > MAX_DOCUMENT_BYTES - self.len {
            return Err(std::io::Error::other("session budget"));
        }
        if let Some(data) = &mut self.data {
            data.extend_from_slice(bytes);
        }
        self.len += bytes.len();
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn budget_depth(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(Error::LimitExceeded);
    }
    let (mut string, mut escape, mut depth) = (false, false, 0usize);
    for &b in bytes {
        if string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                string = false;
            }
        } else {
            match b {
                b'"' => string = true,
                b'{' | b'[' => {
                    depth += 1;
                    if depth > MAX_JSON_DEPTH {
                        return Err(Error::LimitExceeded);
                    }
                }
                b'}' | b']' => depth = depth.saturating_sub(1),
                _ => (),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod desktop_binding_tests {
    use super::*;

    fn binding() -> DesktopBinding {
        DesktopBinding {
            device_id: Uuid::from_u128(1),
            binding_revision: Uuid::from_u128(2),
            engine: DesktopEngine::Claude,
            workspace_id: Uuid::from_u128(3),
            tab_id: Uuid::from_u128(4),
            pane_id: Uuid::from_u128(5),
            run_id: Uuid::from_u128(6),
        }
    }

    #[test]
    fn private_binding_roundtrips_without_changing_public_wire() {
        let mut document = SessionDocument::empty(0);
        document.set_desktop_bindings(vec![binding()]).unwrap();
        let bytes = document.to_storage_json().unwrap();
        assert_eq!(SessionDocument::parse_storage(&bytes).unwrap(), document);
        assert!(SessionDocument::parse(&bytes).is_err());
        let public = document.to_json().unwrap();
        assert!(
            SessionDocument::parse(&public)
                .unwrap()
                .desktop_bindings()
                .is_empty()
        );
        assert!(
            !String::from_utf8(public)
                .unwrap()
                .contains("desktop_bindings")
        );
        let edited = document
            .plan(
                Edit::AddWorkspace {
                    cwd: "/tmp".into(),
                    shell: "/bin/sh".into(),
                },
                1,
            )
            .unwrap();
        assert_eq!(edited.document.desktop_bindings(), &[binding()]);
    }

    #[test]
    fn app_and_task_plans_preserve_private_binding() {
        let mut document = SessionDocument::empty(0);
        document.set_desktop_bindings(vec![binding()]).unwrap();
        let document = document
            .plan(
                Edit::AddWorkspace {
                    cwd: "/tmp".into(),
                    shell: "/bin/sh".into(),
                },
                1,
            )
            .unwrap()
            .document;
        let workspace = &document.snapshot().workspaces[0];
        let workspace_id = workspace.id;
        let tab_id = workspace.tabs[0].id;
        let pane_id = workspace.tabs[0].panes[0].id;
        let document = document
            .plan_app(
                AppEdit::SetProject {
                    workspace_id,
                    project_dir: Some("/tmp".into()),
                },
                2,
            )
            .unwrap()
            .document;
        assert_eq!(document.desktop_bindings(), &[binding()]);
        let document = document
            .plan_task_pane(
                TaskPane {
                    workspace_id,
                    tab_id,
                    pane_id,
                    project_dir: "/tmp".into(),
                },
                3,
            )
            .unwrap()
            .document;
        assert_eq!(document.desktop_bindings(), &[binding()]);
    }

    #[test]
    fn storage_rejects_duplicate_and_invalid_binding_ids() {
        let mut document = SessionDocument::empty(0);
        assert!(
            document
                .set_desktop_bindings(vec![binding(), binding()])
                .is_err()
        );
        let mut bad = binding();
        bad.run_id = Uuid::nil();
        assert!(document.set_desktop_bindings(vec![bad]).is_err());
        document.set_desktop_bindings(vec![binding()]).unwrap();
        let bytes = String::from_utf8(document.to_storage_json().unwrap()).unwrap();
        assert!(
            SessionDocument::parse_storage(
                bytes
                    .replace(
                        "00000000-0000-0000-0000-000000000001",
                        "00000000000000000000000000000001"
                    )
                    .as_bytes()
            )
            .is_err()
        );
        assert!(
            SessionDocument::parse_storage(
                bytes
                    .replace("\"schema_version\":1", "\"schema_version\":2")
                    .as_bytes()
            )
            .is_err()
        );
    }
}
