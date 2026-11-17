use super::{Slot, State, now};
use crate::runtime::{Error, Result};
use sodashitsu_domain::{Change, Edit, EditError, SessionDocument};
use std::sync::Arc;
use uuid::Uuid;

impl State {
    pub(super) async fn edit(&mut self, edit: Edit) -> Result<serde_json::Value> {
        let expected = self.current()?;
        let change = expected.plan(edit, now()?).map_err(|error| match error {
            EditError::InvalidInput => Error::InvalidInput,
            EditError::Conflict => Error::Conflict,
            EditError::NotFound => Error::NotFound,
            EditError::Limit => Error::Busy,
            EditError::Entropy => Error::Internal,
        })?;
        if protected(&expected) != protected(&change.document) {
            return Err(Error::Conflict);
        }
        self.apply_change(expected, change).await
    }
    pub(super) async fn apply_change(
        &mut self,
        expected: Arc<SessionDocument>,
        change: Change,
    ) -> Result<serde_json::Value> {
        self.apply_change_report(expected, change).await.result
    }
    pub(super) async fn apply_change_report(
        &mut self,
        expected: Arc<SessionDocument>,
        change: Change,
    ) -> super::super::AppReport {
        let mut publication = None;
        let result = self
            .apply_change_inner(expected, change, &mut publication)
            .await;
        super::super::AppReport {
            result,
            effect: publication
                .as_ref()
                .map_or(sodashitsu_persist::TargetEffect::None, |p| p.saved.effect),
            cleanup_incomplete: publication
                .as_ref()
                .is_some_and(|p| p.saved.cleanup_incomplete),
            published: publication.as_ref().is_some_and(|p| p.published),
        }
    }
    async fn apply_change_inner(
        &mut self,
        expected: Arc<SessionDocument>,
        change: Change,
        actual: &mut Option<super::Publication>,
    ) -> Result<serde_json::Value> {
        super::super::preflight(&change.document).map_err(|_| Error::InvalidInput)?;
        // A Change currently adds at most one pane. Allocate its run IDs before OS IO.
        let terminals: Vec<_> = change
            .added
            .iter()
            .filter(|pane| pane.content.terminal().is_some())
            .collect();
        let runs = terminals
            .iter()
            .map(|_| sodashitsu_domain::new_id().map_err(|_| Error::Internal))
            .collect::<Result<Vec<_>>>()?;
        let mut launched = Vec::new();
        for (pane, run) in terminals.into_iter().zip(runs) {
            match self.launch(pane).await {
                Ok(handle) => launched.push((pane.clone(), run, handle)),
                Err(error) => {
                    rollback(&mut launched).await?;
                    return Err(error);
                }
            }
        }
        // Stop every target before waiting for any one target to settle.
        for id in &change.removed {
            if let Some(handle) = self.slots.get(id).and_then(|slot| slot.handle.as_ref()) {
                handle.stop();
            }
        }
        if change.removed.iter().any(|id| {
            self.slots
                .get(id)
                .and_then(|slot| slot.handle.as_ref())
                .is_some_and(super::Handle::observing)
        }) {
            rollback(&mut launched).await?;
            return Err(Error::Busy);
        }
        let mut incomplete = false;
        for id in &change.removed {
            match self.slots.get_mut(id) {
                Some(slot) => incomplete |= slot.retire().await.is_err(),
                None => {
                    incomplete |= expected
                        .snapshot()
                        .workspaces
                        .iter()
                        .flat_map(|w| &w.tabs)
                        .flat_map(|t| &t.panes)
                        .any(|pane| pane.id == *id && pane.content.terminal().is_some())
                }
            }
        }
        if incomplete {
            rollback(&mut launched).await?;
            return Err(Error::ShutdownIncomplete);
        }
        let publication = match self.publish(expected, change.document.clone()).await {
            Ok(report) => report,
            Err(error) => {
                rollback(&mut launched).await?;
                return Err(error);
            }
        };
        let published = publication.published;
        let saved_result = publication.saved.result;
        *actual = Some(publication);
        if !published {
            rollback(&mut launched).await?;
            return Err(saved_result.err().unwrap_or(Error::Persistence));
        }
        for id in change.removed {
            self.slots.remove(&id);
        }
        for (pane, run, handle) in launched {
            let mut slot = Slot::new(pane);
            slot.run_id = Some(run);
            slot.handle = Some(handle);
            self.slots.insert(slot.pane.id, slot);
        }
        for workspace in &change.document.snapshot().workspaces {
            for tab in &workspace.tabs {
                for pane in &tab.panes {
                    if let Some(slot) = self.slots.get_mut(&pane.id) {
                        slot.pane = pane.clone();
                    }
                }
            }
        }
        saved_result?;
        serde_json::to_value(change.outcome).map_err(|_| Error::Internal)
    }
}
// Compare only app identity/scope and actual view binding metadata. Ordinary
// focus, labels, pane geometry, and unrelated terminal additions remain normal.
#[derive(Clone, Copy, PartialEq)]
struct Scope<'a> {
    id: Uuid,
    cwd: &'a str,
    project: &'a Option<String>,
}
#[derive(PartialEq)]
enum Protected<'a> {
    Main {
        scope: Scope<'a>,
        tab: Uuid,
        pane: Uuid,
        binding: &'a sodashitsu_domain::AppBinding,
    },
    View {
        scope: Scope<'a>,
        tab: Uuid,
        binding: &'a sodashitsu_domain::ViewBinding,
    },
}
fn protected(document: &SessionDocument) -> std::collections::BTreeMap<Uuid, Protected<'_>> {
    let mut bindings = std::collections::BTreeMap::new();
    for w in &document.snapshot().workspaces {
        let scope = Scope {
            id: w.id,
            cwd: &w.cwd,
            project: &w.project_dir,
        };
        for t in &w.tabs {
            for p in &t.panes {
                if let sodashitsu_domain::PaneContent::App { binding } = &p.content {
                    bindings.insert(
                        binding.id,
                        Protected::Main {
                            scope,
                            tab: t.id,
                            pane: p.id,
                            binding,
                        },
                    );
                }
            }
            for binding in &t.views {
                bindings.insert(
                    binding.id,
                    Protected::View {
                        scope,
                        tab: t.id,
                        binding,
                    },
                );
            }
        }
    }
    bindings
}
pub(super) fn workspace_has_apps(w: &sodashitsu_domain::Workspace) -> bool {
    w.tabs.iter().any(|t| {
        !t.views.is_empty()
            || t.panes
                .iter()
                .any(|p| matches!(p.content, sodashitsu_domain::PaneContent::App { .. }))
    })
}
async fn rollback(launched: &mut [(sodashitsu_domain::Pane, Uuid, super::Handle)]) -> Result<()> {
    for (_, _, handle) in launched.iter() {
        handle.stop();
    }
    let mut incomplete = false;
    for (_, _, handle) in launched.iter_mut() {
        incomplete |= match handle.finish().await {
            Ok(final_pane) => {
                !final_pane.owner_joined || !super::snapshot::complete(&final_pane.exit)
            }
            Err(_) => true,
        };
    }
    if incomplete {
        Err(Error::ShutdownIncomplete)
    } else {
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::{
        auth::{Command, Reply, Secret},
        runtime::{Config, Server, ServerHandle, auth_command},
    };
    use serde_json::json;
    use std::{path::PathBuf, sync::Arc, time::Duration};
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "soda-topology-unit-{}",
                sodashitsu_domain::new_id().unwrap()
            ));
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&path)
                .unwrap();
            Self(path)
        }
        fn config(&self) -> Config {
            Config {
                state_dir: self.0.join("state"),
                listen: "127.0.0.1:0".parse().unwrap(),
                tls: None,
            }
        }
        fn program(&self) -> String {
            use std::os::unix::fs::PermissionsExt;
            let program = self.0.join("child.sh");
            std::fs::write(
                &program,
                format!(
                    "#!/bin/sh\necho $$ > '{}'\nexec /bin/cat\n",
                    self.0.join("pid").display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
            program.to_str().unwrap().into()
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    async fn setup(temp: &Temp) -> (ServerHandle, Secret, Uuid) {
        let mut server = Server::start(temp.config()).await.unwrap();
        let token = server.take_initial_token().unwrap();
        let Reply::Login {
            session_id: Some(secret),
        } = auth_command(&server.shared.auth, Command::Login { token })
            .await
            .unwrap()
        else {
            panic!("login failed");
        };
        let created = server
            .shared
            .panes
            .call(
                secret.clone(),
                super::super::super::Operation::Create {
                    cwd: temp.0.to_str().unwrap().into(),
                    shell: "/bin/cat".into(),
                },
            )
            .await
            .unwrap();
        let workspace = serde_json::from_value(created["workspace_id"].clone()).unwrap();
        (server, secret, workspace)
    }
    async fn wait_pid(temp: &Temp) -> u32 {
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Ok(text) = std::fs::read_to_string(temp.0.join("pid"))
                    && let Ok(pid) = text.trim().parse()
                {
                    return pid;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap()
    }
    fn dead(pid: u32) -> bool {
        !std::path::Path::new(&format!("/proc/{pid}")).exists()
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn accepted_add_and_close_survive_callers_cancelled_while_saving() {
        let temp = Temp::new();
        let (server, secret, workspace_id) = setup(&temp).await;
        let shared = server.shared.clone();
        let mut changes = shared.panes.changed();
        let (entered, release) = shared.files.pause_next_domain_save();
        let caller = {
            let shared = shared.clone();
            let secret = secret.clone();
            let shell = temp.program();
            let cwd = temp.0.to_str().unwrap().into();
            tokio::spawn(async move {
                shared
                    .panes
                    .call(
                        secret,
                        super::super::super::Operation::Edit(Edit::AddTab {
                            workspace_id,
                            cwd,
                            shell,
                        }),
                    )
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        let pid = wait_pid(&temp).await;
        assert!(!changes.has_changed().unwrap());
        assert_eq!(
            shared.panes.current().unwrap().snapshot().workspaces[0]
                .tabs
                .len(),
            1
        );
        caller.abort();
        let _ = caller.await;
        drop(release);
        tokio::time::timeout(Duration::from_secs(2), changes.changed())
            .await
            .unwrap()
            .unwrap();
        let after = shared.panes.current().unwrap();
        assert_eq!(after.snapshot().workspaces[0].tabs.len(), 2);
        assert!(!dead(pid));
        let tab_id = after.snapshot().workspaces[0].tabs[1].id;
        let (entered, release) = shared.files.pause_next_domain_save();
        let caller = {
            let shared = shared.clone();
            tokio::spawn(async move {
                shared
                    .panes
                    .call(
                        secret,
                        super::super::super::Operation::Edit(Edit::CloseTab {
                            tab_id,
                            expected_pane_ids: None,
                        }),
                    )
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        assert!(dead(pid), "close must reap before publishing deletion");
        assert_eq!(
            shared.panes.current().unwrap().snapshot().workspaces[0]
                .tabs
                .len(),
            2
        );
        caller.abort();
        let _ = caller.await;
        drop(release);
        tokio::time::timeout(Duration::from_secs(2), changes.changed())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            shared.panes.current().unwrap().snapshot().workspaces[0]
                .tabs
                .len(),
            1
        );
        assert!(server.shutdown().await.unwrap().complete);
        drop(shared);
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn failed_add_save_reaps_spawn_without_publishing_candidate() {
        let temp = Temp::new();
        let (server, secret, workspace_id) = setup(&temp).await;
        let shared = server.shared.clone();
        let before = shared.panes.current().unwrap();
        let changes = shared.panes.changed();
        let (entered, release) = shared.files.pause_next_domain_save();
        let caller = {
            let shared = shared.clone();
            let shell = temp.program();
            let cwd = temp.0.to_str().unwrap().into();
            tokio::spawn(async move {
                shared
                    .panes
                    .call(
                        secret,
                        super::super::super::Operation::Edit(Edit::AddTab {
                            workspace_id,
                            cwd,
                            shell,
                        }),
                    )
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        let pid = wait_pid(&temp).await;
        // Change only this fixture's valid on-disk revision to force the existing CAS boundary.
        let mut disk = serde_json::to_value(&*before).unwrap();
        disk["snapshot"]["saved_ms"] = json!(u64::MAX);
        std::fs::write(
            temp.config().state_dir.join("session.json"),
            serde_json::to_vec(&disk).unwrap(),
        )
        .unwrap();
        drop(release);
        assert!(caller.await.unwrap().is_err());
        assert!(dead(pid));
        assert_eq!(shared.panes.current().unwrap(), before);
        assert!(!changes.has_changed().unwrap());
        assert_eq!(
            shared.clients.status(),
            crate::runtime::lifecycle::Status::Fault
        );
        assert_eq!(server.shutdown().await, Err(Error::Persistence));
        drop(shared);
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn failed_close_save_does_not_publish_deleted_structure() {
        let temp = Temp::new();
        let (server, secret, workspace_id) = setup(&temp).await;
        let shared = Arc::clone(&server.shared);
        let added = shared
            .panes
            .call(
                secret.clone(),
                super::super::super::Operation::Edit(Edit::AddTab {
                    workspace_id,
                    cwd: temp.0.to_str().unwrap().into(),
                    shell: temp.program(),
                }),
            )
            .await
            .unwrap();
        let pid = wait_pid(&temp).await;
        let tab_id = serde_json::from_value(added["tab_id"].clone()).unwrap();
        let before = shared.panes.current().unwrap();
        let changes = shared.panes.changed();
        let (entered, release) = shared.files.pause_next_domain_save();
        let caller = {
            let shared = shared.clone();
            tokio::spawn(async move {
                shared
                    .panes
                    .call(
                        secret,
                        super::super::super::Operation::Edit(Edit::CloseTab {
                            tab_id,
                            expected_pane_ids: None,
                        }),
                    )
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        assert!(dead(pid));
        let mut disk = serde_json::to_value(&*before).unwrap();
        disk["snapshot"]["saved_ms"] = json!(u64::MAX);
        std::fs::write(
            temp.config().state_dir.join("session.json"),
            serde_json::to_vec(&disk).unwrap(),
        )
        .unwrap();
        drop(release);
        assert!(caller.await.unwrap().is_err());
        assert_eq!(shared.panes.current().unwrap(), before);
        assert!(!changes.has_changed().unwrap());
        assert_eq!(
            shared.clients.status(),
            crate::runtime::lifecycle::Status::Fault
        );
        assert_eq!(server.shutdown().await, Err(Error::Persistence));
        drop(shared);
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn queued_close_checks_latest_pane_set_before_any_process_cleanup() {
        let temp = Temp::new();
        let (server, secret, _) = setup(&temp).await;
        let shared = server.shared.clone();
        let doc = shared.panes.current().unwrap();
        let tab = &doc.snapshot().workspaces[0].tabs[0];
        let tab_id = tab.id;
        let pane_id = tab.panes[0].id;
        let (entered, release) = shared.files.pause_next_domain_save();
        let split = {
            let shared = shared.clone();
            let secret = secret.clone();
            let shell = temp.program();
            let cwd = temp.0.to_str().unwrap().into();
            tokio::spawn(async move {
                shared
                    .panes
                    .call(
                        secret,
                        super::super::super::Operation::Edit(Edit::SplitPane {
                            pane_id,
                            direction: sodashitsu_domain::Direction::Right,
                            ratio: 0.5,
                            cwd,
                            shell,
                        }),
                    )
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        let close = {
            let shared = shared.clone();
            let secret = secret.clone();
            tokio::spawn(async move {
                shared
                    .panes
                    .call(
                        secret,
                        super::super::super::Operation::Edit(Edit::CloseTab {
                            tab_id,
                            expected_pane_ids: Some(vec![pane_id]),
                        }),
                    )
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), async {
            while shared.panes.send.capacity() == 32 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        drop(release);
        let split = split.await.unwrap().unwrap();
        assert_eq!(close.await.unwrap(), Err(Error::Conflict));
        let second = serde_json::from_value(split["pane_id"].clone()).unwrap();
        for pane in [pane_id, second] {
            let info = shared
                .panes
                .call(secret.clone(), super::super::super::Operation::Status(pane))
                .await
                .unwrap();
            assert_eq!(info["status"], "running");
            assert!(!dead(info["pid"].as_u64().unwrap() as u32));
        }
        assert!(server.shutdown().await.unwrap().complete);
        drop(shared);
    }
}
