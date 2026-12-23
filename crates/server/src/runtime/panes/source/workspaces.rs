//! Transient PJ-only fingerprints. No authority or persistence lives here.
use sodashitsu_domain::SessionDocument;
use std::collections::BTreeMap;
use uuid::Uuid;
pub(super) struct Version {
    project: Option<String>,
    pub epoch: u64,
    fallback: Option<String>,
    pub command_epoch: u64,
}

impl Version {
    pub fn command_path(&self) -> &str {
        self.project
            .as_deref()
            .or(self.fallback.as_deref())
            .expect("workspace has a project or its initial cwd")
    }
}
pub(super) type Versions = BTreeMap<Uuid, Version>;
pub(super) fn next(document: &SessionDocument, before: &Versions, revision: u64) -> Versions {
    document
        .snapshot()
        .workspaces
        .iter()
        .map(|workspace| {
            let previous = before.get(&workspace.id);
            let epoch = previous
                .filter(|old| old.project == workspace.project_dir)
                .map_or(revision, |old| old.epoch);
            let fallback = workspace
                .project_dir
                .is_none()
                .then(|| workspace.cwd.clone());
            let command_epoch = previous
                .filter(|old| old.epoch == epoch && old.fallback == fallback)
                .map_or(revision, |old| old.command_epoch);
            (
                workspace.id,
                Version {
                    project: workspace.project_dir.clone(),
                    epoch,
                    fallback,
                    command_epoch,
                },
            )
        })
        .collect()
}
#[cfg(all(test, target_os = "linux"))]
mod tests;
