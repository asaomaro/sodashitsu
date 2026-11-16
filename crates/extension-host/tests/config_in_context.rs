#![cfg(all(feature = "store", target_os = "linux", target_env = "gnu"))]
mod store_common;
use sodashitsu_extension_host::{
    registration::{Entry, RegistrationEdit, Scope},
    store::{
        StoreError,
        edit::{ConfigLocation, edit_in, inspect_in},
    },
};
use sodashitsu_persist::{Error, Kind, Stage};
use std::{fs, path::Path};
use store_common::{Temp, directory, mode, run};
fn entry(scope: Scope) -> Entry {
    Entry::from_value(serde_json::json!({"id":"test","execution":{"kind":"native","program":"/private/native"},"enabled":false}),scope).unwrap()
}

#[tokio::test]
async fn one_context_can_prepare_artifacts_then_cas_register_and_read_them() {
    for scope in [Scope::User, Scope::Project] {
        let temp = Temp::new();
        let root = temp.0.clone();
        run(move |ctx| {
            let location = match scope {
                Scope::User => ConfigLocation::User {
                    directory: root.clone(),
                },
                Scope::Project => ConfigLocation::Project { root: root.clone() },
            };
            let before = inspect_in(ctx, &location).unwrap();
            assert!(!before.exists());
            let dir = sodashitsu_persist::file::ParentDir::open(ctx, &root)?;
            dir.create_artifact_file(ctx, Path::new("artifact"), b"prepared", false)?;
            let mut checked = false;
            let report = edit_in(
                ctx,
                &location,
                before.version(),
                &RegistrationEdit::add(entry(scope)),
                || {
                    checked = true;
                    assert_eq!(fs::read(root.join("artifact")).unwrap(), b"prepared");
                    Ok(())
                },
            )
            .unwrap();
            assert!(report.changed && checked);
            let current = inspect_in(ctx, &location).unwrap();
            assert!(current.exists());
            assert_eq!(current.document().entries().len(), 1);
            Ok(())
        })
        .await
        .unwrap();
    }
}
#[tokio::test]
async fn final_predicate_failure_preserves_registration_and_completed_artifacts() {
    let temp = Temp::new();
    let root = temp.0.clone();
    run(move |ctx| {
        let location = ConfigLocation::User {
            directory: root.clone(),
        };
        let before = inspect_in(ctx, &location).unwrap();
        let dir = sodashitsu_persist::file::ParentDir::open(ctx, &root)?;
        dir.create_artifact_file(ctx, Path::new("artifact"), b"retained", false)?;
        let error = edit_in(
            ctx,
            &location,
            before.version(),
            &RegistrationEdit::add(entry(Scope::User)),
            || Err(Error::new(Kind::ConditionChanged, Stage::Commit)),
        )
        .unwrap_err();
        assert!(matches!(
            error,
            StoreError::Persistence(Error {
                kind: Kind::ConditionChanged,
                ..
            })
        ));
        assert!(!location.path().exists());
        assert_eq!(fs::read(root.join("artifact")).unwrap(), b"retained");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn synchronous_edits_reject_scope_and_stale_source_without_calling_final_predicate() {
    let temp = Temp::new();
    let root = temp.0.clone();
    run(move |ctx| {
        let location = ConfigLocation::User {
            directory: root.clone(),
        };
        let before = inspect_in(ctx, &location).unwrap();
        let error = edit_in(
            ctx,
            &location,
            before.version(),
            &RegistrationEdit::add(entry(Scope::Project)),
            || panic!("invalid scope reached commit"),
        )
        .unwrap_err();
        assert_eq!(error, StoreError::InvalidInput);
        fs::write(location.path(), br#"{"schema_version":1,"extensions":[]}"#).unwrap();
        mode(location.path(), 0o600);
        let error = edit_in(
            ctx,
            &location,
            before.version(),
            &RegistrationEdit::add(entry(Scope::User)),
            || panic!("stale source reached commit"),
        )
        .unwrap_err();
        assert_eq!(error, StoreError::ConfigurationChanged);
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn context_read_is_strict_and_never_initializes_project_metadata() {
    let temp = Temp::new();
    let root = temp.0.clone();
    run(move |ctx| {
        let location = ConfigLocation::Project { root: root.clone() };
        assert!(!inspect_in(ctx, &location).unwrap().exists());
        assert!(!inspect_in(ctx, &location).unwrap().scope_directory_exists());
        let before = inspect_in(ctx, &location).unwrap();
        assert_eq!(before.scope_directory_metadata(), None);
        let root_identity = before.root_metadata().identity;
        assert!(!root.join(".soda").exists());
        directory(root.join(".soda"));
        assert!(inspect_in(ctx, &location).unwrap().scope_directory_exists());
        let current = inspect_in(ctx, &location).unwrap();
        assert_eq!(current.root_metadata().identity, root_identity);
        assert!(current.scope_directory_metadata().is_some());
        fs::write(location.path(), b"invalid").unwrap();
        mode(location.path(), 0o600);
        assert!(matches!(
            inspect_in(ctx, &location),
            Err(StoreError::ConfigurationInvalid)
        ));
        assert_eq!(fs::read(location.path()).unwrap(), b"invalid");
        Ok(())
    })
    .await
    .unwrap();
}
