//! The native on-disk work binding document. Its contents grant no authority.
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Map, Value, json};
use sodashitsu_domain::MAX_PANES;
use sodashitsu_persist::file::{DIRECTORY_HANDLE_BYTES, DirectoryHandle, Identity};
use sodashitsu_protocol::{
    agent_report::{Engine, SessionId},
    json::{self as native, Limits},
    pane_invocation::parse_id,
};
use sodashitsu_workspace_files::{ProjectDirectory, ProjectInstance};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub(super) const DISK_BYTES: usize = 1024 * 1024;
const LIMITS: Limits = Limits {
    input_bytes: DISK_BYTES,
    output_bytes: DISK_BYTES,
    max_depth: 8,
    max_nodes: 2_048,
};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Binding {
    pub workspace: Uuid,
    pub revision: Uuid,
    pub engine: Engine,
    pub session: SessionId,
    pub target: Uuid,
    pub project: ProjectDirectory,
    pub instance: ProjectInstance,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Document(pub BTreeMap<Uuid, Binding>);

fn field<'a>(fields: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    fields.get(key)?.as_str()
}

fn handle(fields: &Map<String, Value>) -> Option<DirectoryHandle> {
    let encoded = field(fields, "handle")?;
    if encoded.len() > DIRECTORY_HANDLE_BYTES.div_ceil(3) * 4 {
        return None;
    }
    let kind = i32::try_from(fields.get("handle_type")?.as_i64()?).ok()?;
    DirectoryHandle::new(kind, URL_SAFE_NO_PAD.decode(encoded).ok()?)
}

impl Document {
    pub(super) fn parse(bytes: &[u8]) -> Option<Self> {
        let value = native::parse(bytes, LIMITS).ok()?;
        let object = value.as_object()?;
        if object.len() != 2 || object.get("version")?.as_u64()? != 1 {
            return None;
        }
        let records = object.get("bindings")?.as_array()?;
        if records.len() > MAX_PANES {
            return None;
        }
        let mut entries = BTreeMap::new();
        let mut revisions = BTreeSet::new();
        for value in records {
            let fields = value.as_object()?;
            if fields.len() != 11 {
                return None;
            }
            let pane = parse_id(field(fields, "pane_id")?)?;
            let binding = Binding {
                workspace: parse_id(field(fields, "workspace_id")?)?,
                revision: parse_id(field(fields, "revision")?)?,
                engine: Engine::parse(field(fields, "engine")?)?,
                session: SessionId::parse(field(fields, "session_id")?)?,
                target: parse_id(field(fields, "target_workspace_id")?)?,
                project: ProjectDirectory::parse(field(fields, "project_dir")?).ok()?,
                instance: ProjectInstance {
                    stat: Identity {
                        device: fields.get("device")?.as_u64()?,
                        inode: fields.get("inode")?.as_u64()?,
                    },
                    handle: handle(fields)?,
                },
            };
            if !revisions.insert(binding.revision) || entries.insert(pane, binding).is_some() {
                return None;
            }
        }
        Some(Self(entries))
    }

    pub(super) fn encode(&self) -> Option<String> {
        if self.0.len() > MAX_PANES {
            return None;
        }
        let records = self.0.iter().map(|(pane, binding)| {
            json!({
                "pane_id": pane, "workspace_id": binding.workspace, "revision": binding.revision,
                "engine": binding.engine.as_str(), "session_id": binding.session.as_str(),
                "target_workspace_id": binding.target, "project_dir": binding.project.as_str(),
                "device": binding.instance.stat.device, "inode": binding.instance.stat.inode,
                "handle_type": binding.instance.handle.kind(),
                "handle": URL_SAFE_NO_PAD.encode(binding.instance.handle.bytes()),
            })
        }).collect::<Vec<_>>();
        native::encode(&json!({"version": 1, "bindings": records}), LIMITS).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worst_escaped_paths_fit_at_capacity_and_duplicate_records_are_rejected() {
        let project = ProjectDirectory::parse(&format!("/{}", "\\\"".repeat(2047))).unwrap();
        let mut document = Document::default();
        for index in 1..=MAX_PANES as u128 {
            document.0.insert(
                Uuid::from_u128(index),
                Binding {
                    workspace: Uuid::from_u128(500),
                    revision: Uuid::from_u128(index + 100),
                    engine: Engine::Claude,
                    session: SessionId::parse(&"a".repeat(128)).unwrap(),
                    target: Uuid::from_u128(501),
                    project: project.clone(),
                    instance: ProjectInstance {
                        stat: Identity {
                            device: u64::MAX,
                            inode: u64::MAX,
                        },
                        handle: DirectoryHandle::new(1, vec![255; DIRECTORY_HANDLE_BYTES]).unwrap(),
                    },
                },
            );
        }
        let encoded = document.encode().unwrap();
        assert!((512 * 1024..DISK_BYTES).contains(&encoded.len()));
        assert!(Document::parse(encoded.as_bytes()).as_ref() == Some(&document));
        let mut value: Value = serde_json::from_str(&encoded).unwrap();
        let records = value["bindings"].as_array_mut().unwrap();
        records.push(records[0].clone());
        assert!(Document::parse(&serde_json::to_vec(&value).unwrap()).is_none());
        value["bindings"].as_array_mut().unwrap().pop();
        value["bindings"][1]["revision"] = value["bindings"][0]["revision"].clone();
        assert!(Document::parse(&serde_json::to_vec(&value).unwrap()).is_none());
        assert!(Document::parse(br#"{"version":1,"version":1,"bindings":[]}"#).is_none());
    }
}
