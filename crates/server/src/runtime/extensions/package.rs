//! The product supplies verification; the host's default remains fail-closed.
use sodashitsu_extension_host::{
    controller::{
        reconcile::Desired,
        runtime::{Executable, LaunchResolver, Registered},
    },
    launch::PrepareError,
    registration::Scope,
};
use sodashitsu_extension_package::managed::{ConfigLocation, verify_in};
use sodashitsu_persist::operation::Context;
use std::path::PathBuf;

pub(super) struct Checked {
    state_directory: PathBuf,
}
impl Checked {
    pub(super) fn new(state_directory: PathBuf) -> Self {
        Self { state_directory }
    }
}
impl LaunchResolver for Checked {
    fn select(&self, desired: &Desired) -> Result<Executable, PrepareError> {
        Registered.select(desired)
    }
    fn select_checked(&self, desired: &Desired, ctx: &Context) -> Result<Executable, PrepareError> {
        if desired.entry.package().is_some() {
            let location = match desired.scope {
                Scope::User if desired.root.is_none() => ConfigLocation::User {
                    directory: self.state_directory.clone(),
                },
                Scope::Project => ConfigLocation::Project {
                    root: desired
                        .root
                        .as_ref()
                        .ok_or(PrepareError::PackageUnverified)?
                        .into(),
                },
                _ => return Err(PrepareError::PackageUnverified),
            };
            verify_in(ctx, &location, &desired.entry)
                .map_err(|_| PrepareError::PackageUnverified)?;
        }
        // All controller approval/epoch/scope checks still happen before and
        // after prepare. This adapter only verifies and chooses an executable.
        Registered.select(desired)
    }
}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    use super::*;
    use serde_json::json;
    use sodashitsu_extension_host::{
        controller::model::Decision,
        registration::{Document, Entry},
        trust,
    };
    use sodashitsu_extension_package::{
        Builder, Manifest,
        managed::{Action, ManagedId, Store},
    };
    use sodashitsu_persist::operation::{Operation, OperationPool, Outcome};
    use std::{fs, os::unix::fs::DirBuilderExt, path::Path, time::Duration};
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "soda-package-resolver-{}",
                sodashitsu_domain::new_id().unwrap()
            ));
            fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn desired(entry: Entry, root: Option<String>, path: PathBuf) -> Desired {
        let scope = entry.scope();
        let digest = trust::fingerprint(root.as_deref(), &entry).unwrap();
        Desired {
            entry,
            key: "fixture".into(),
            digest,
            scope,
            root,
            config_path: path,
            decision: if scope == Scope::User {
                Decision::Eligible
            } else {
                Decision::Pending
            },
            disabled_by_user: false,
            group_writable: false,
        }
    }
    async fn result<T>(op: Operation<sodashitsu_extension_package::managed::Result<T>>) -> T {
        match op.wait().await {
            Outcome::Finished(Ok(Ok(value))) => value,
            other => panic!("unexpected {other:?}"),
        }
    }
    async fn installed(root: &Temp, project: bool) -> (ConfigLocation, Desired) {
        let location = if project {
            ConfigLocation::Project {
                root: root.0.clone(),
            }
        } else {
            ConfigLocation::User {
                directory: root.0.clone(),
            }
        };
        let manifest=Manifest::parse(json!({"schema_version":1,"id":"fixture","version":"1.0.0","name":"fixture","description":"resolver contract","execution":{"kind":"native","entry":"program","target":{"os":"linux","arch":std::env::consts::ARCH}},"files":[{"path":"program","executable":true}]}).to_string().as_bytes()).unwrap();
        let mut builder = Builder::new(manifest);
        builder.push("program", b"inert fixture bytes").unwrap();
        let input = root.0.join("input.sodaplugin");
        fs::write(&input, builder.finish().unwrap()).unwrap();
        let store = Store::new(OperationPool::new());
        result(store.install(location.clone(), input).unwrap().operation).await;
        result(
            store
                .change(
                    location.clone(),
                    ManagedId::parse("fixture").unwrap(),
                    Action::Enable,
                )
                .unwrap(),
        )
        .await;
        let document =
            Document::parse(&fs::read(location.path()).unwrap(), location.scope()).unwrap();
        let entry = document.entries()[0].clone();
        let binding = if project {
            Some(root.0.to_str().unwrap().into())
        } else {
            None
        };
        let path = location.path();
        (location, desired(entry, binding, path))
    }
    async fn select(resolver: Checked, entry: Desired) -> Result<Executable, PrepareError> {
        match OperationPool::new()
            .start(Duration::from_secs(5), move |ctx| {
                Ok(resolver.select_checked(&entry, ctx))
            })
            .unwrap()
            .wait()
            .await
        {
            Outcome::Finished(Ok(result)) => result,
            other => panic!("unexpected {other:?}"),
        }
    }
    #[tokio::test]
    async fn actual_verifier_selects_only_the_installed_current_user_and_project_root() {
        for project in [false, true] {
            let root = Temp::new();
            let unrelated_state = Temp::new();
            let (_, entry) = installed(&root, project).await;
            let expected = match entry.entry.execution() {
                sodashitsu_extension_host::registration::Execution::Native { program, .. } => {
                    PathBuf::from(program)
                }
                _ => panic!("fixture"),
            };
            let state = if project {
                unrelated_state.0.clone()
            } else {
                root.0.clone()
            };
            match select(Checked::new(state), entry).await.unwrap() {
                Executable::Native { program, .. } => assert_eq!(program, expected),
                _ => panic!("native"),
            }
        }
    }
    #[tokio::test]
    async fn actual_verifier_rejects_tamper_missing_metadata_and_wrong_state_directory() {
        let root = Temp::new();
        let (_, entry) = installed(&root, false).await;
        let reference = entry.entry.package().unwrap();
        let folder = root.0.join("packages").join(reference.install_id());
        let other = Temp::new();
        assert!(matches!(
            select(Checked::new(other.0.clone()), entry.clone()).await,
            Err(PrepareError::PackageUnverified)
        ));
        fs::write(folder.join("payload/program"), b"tampered").unwrap();
        assert!(matches!(
            select(Checked::new(root.0.clone()), entry.clone()).await,
            Err(PrepareError::PackageUnverified)
        ));
        fs::remove_file(folder.join("package.header")).unwrap();
        assert!(matches!(
            select(Checked::new(root.0.clone()), entry).await,
            Err(PrepareError::PackageUnverified)
        ));
    }
    #[tokio::test]
    async fn actual_verifier_rejects_contradictory_managed_scope_and_preserves_normal_registration()
    {
        let root = Temp::new();
        let (_, mut entry) = installed(&root, false).await;
        entry.root = Some(root.0.to_str().unwrap().into());
        assert!(matches!(
            select(Checked::new(root.0.clone()), entry).await,
            Err(PrepareError::PackageUnverified)
        ));
        let entry=Entry::from_value(json!({"id":"normal","execution":{"kind":"native","program":"/ordinary/program","args":["literal"]}}),Scope::User).unwrap();
        let desired = desired(entry, None, root.0.join("extensions.json"));
        assert!(
            matches!(select(Checked::new(root.0.clone()),desired).await,Ok(Executable::Native{program,..}) if program==Path::new("/ordinary/program"))
        );
        let project_root = Temp::new();
        let (_, mut project) = installed(&project_root, true).await;
        project.root = None;
        assert!(matches!(
            select(Checked::new(root.0.clone()), project).await,
            Err(PrepareError::PackageUnverified)
        ));
    }
}
