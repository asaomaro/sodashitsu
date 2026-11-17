//! Transient PJ-only fingerprints. No authority or persistence lives here.
use sodashitsu_domain::SessionDocument;
use std::collections::BTreeMap;
use uuid::Uuid;
pub(super) struct Version {
    project: Option<String>,
    pub epoch: u64,
}
pub(super) type Versions = BTreeMap<Uuid, Version>;
pub(super) fn next(document: &SessionDocument, before: &Versions, revision: u64) -> Versions {
    document
        .snapshot()
        .workspaces
        .iter()
        .map(|workspace| {
            let epoch = before
                .get(&workspace.id)
                .filter(|old| old.project == workspace.project_dir)
                .map_or(revision, |old| old.epoch);
            (
                workspace.id,
                Version {
                    project: workspace.project_dir.clone(),
                    epoch,
                },
            )
        })
        .collect()
}
#[cfg(all(test, target_os = "linux"))]
mod tests;
