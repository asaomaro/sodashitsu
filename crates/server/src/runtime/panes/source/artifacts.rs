//! Fixed-size, transient ownership fingerprints. Never saved or used as grants.
use sha2::{Digest, Sha256};
use sodashitsu_domain::{PaneContent, SessionDocument, ViewBinding};
use std::collections::BTreeMap;
use uuid::Uuid;
pub(super) struct Version {
    digest: [u8; 32],
    pub epoch: u64,
}
pub(super) type Versions = BTreeMap<Uuid, Version>;
fn text(hash: &mut Sha256, text: &str) {
    hash.update((text.len() as u64).to_le_bytes());
    hash.update(text.as_bytes());
}
pub(super) fn next(document: &SessionDocument, before: &Versions, revision: u64) -> Versions {
    let mut versions = BTreeMap::new();
    for workspace in &document.snapshot().workspaces {
        for tab in &workspace.tabs {
            let mut insert = |id: Uuid, pane: Uuid, key: &str, view: Option<&ViewBinding>| {
                let mut hash = Sha256::new();
                hash.update(workspace.id.as_bytes());
                hash.update(tab.id.as_bytes());
                hash.update(pane.as_bytes());
                hash.update(id.as_bytes());
                text(&mut hash, &workspace.cwd);
                text(&mut hash, key);
                match &workspace.project_dir {
                    Some(project) => {
                        hash.update([1]);
                        text(&mut hash, project);
                    }
                    None => hash.update([0]),
                }
                match view {
                    Some(view) => {
                        hash.update([1]);
                        text(&mut hash, &view.view_id);
                        hash.update([view.target as u8, view.placement as u8]);
                    }
                    None => hash.update([0]),
                }
                let digest: [u8; 32] = hash.finalize().into();
                let epoch = before
                    .get(&id)
                    .filter(|old| old.digest == digest)
                    .map_or(revision, |old| old.epoch);
                versions.insert(id, Version { digest, epoch });
            };
            for pane in &tab.panes {
                if let PaneContent::App { binding } = &pane.content {
                    insert(binding.id, pane.id, &binding.extension_key, None);
                }
            }
            for view in &tab.views {
                insert(view.id, view.pane_id, &view.extension_key, Some(view));
            }
        }
    }
    versions
}
