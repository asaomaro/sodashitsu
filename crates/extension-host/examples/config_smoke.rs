//! An isolated, non-executing configuration/approval/state round trip.
#[cfg(target_os = "linux")]
mod linux {
    use sodashitsu_extension_host::{
        registration::{Entry, RegistrationEdit, Scope},
        state::StateLoad,
        store::{
            StoreError, StoreResult, WriteOperation, WriteOutcome, WriteReport,
            approval::ApprovalStore,
            config::{ConfigLoad, ConfigStore},
            edit::{ConfigEditStore, ConfigLocation},
            root::resolve_project_root,
            state::StateStore,
        },
        trust::{self, Lookup},
    };
    use sodashitsu_persist::{
        Error, Kind, Result, Stage,
        atomic::PreparedWrite,
        file::ParentDir,
        operation::{Operation, OperationPool, Outcome},
    };
    use std::{
        path::{Path, PathBuf},
        time::Duration,
    };
    async fn finish<T>(op: Result<Operation<T>>) -> Result<T> {
        match op?.wait().await {
            Outcome::Finished(r) => r,
            _ => Err(Error::new(Kind::TimedOut, Stage::Operation)),
        }
    }
    async fn written(op: StoreResult<WriteOperation>) -> StoreResult<WriteReport> {
        match op?.wait().await {
            WriteOutcome::Finished(r) => r,
            WriteOutcome::CommitInProgress(p) => p.wait().await,
            _ => Err(StoreError::Persistence(Error::new(
                Kind::TimedOut,
                Stage::Operation,
            ))),
        }
    }
    async fn put(
        pool: &OperationPool,
        parent: PathBuf,
        name: &'static str,
        bytes: &'static [u8],
    ) -> Result<()> {
        finish(pool.start(Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::create_private(ctx, &parent)?;
            PreparedWrite::prepare(ctx, &parent, Path::new(name), bytes)?.commit(ctx, None)?;
            Ok(())
        }))
        .await
    }
    fn entry(mut load: ConfigLoad) -> Entry {
        assert!(load.problem.is_none());
        assert_eq!(load.entries.len(), 1);
        load.entries.remove(0)
    }
    pub async fn run() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let root = PathBuf::from(std::env::args_os().nth(1).ok_or("expected isolated root")?);
        let pool = OperationPool::new();
        let config = ConfigStore::new(pool.clone());
        const BODY: &[u8] = br#"{"schema_version":1,"extensions":[{"id":"hello","execution":{"kind":"native","program":"/fixture"}}]}"#;
        put(&pool, root.clone(), "extensions.json", BODY).await?;
        assert_eq!(
            entry(finish(config.load_user(root.join("extensions.json"))).await?).id(),
            "hello"
        );
        let project = root.join("project");
        put(&pool, project.join(".soda"), "extensions.json", BODY).await?;
        let path = project.clone();
        let canonical = finish(pool.start(Duration::from_secs(10), move |ctx| {
            resolve_project_root(ctx, &path, true)
        }))
        .await?
        .ok_or("project root missing")?;
        let loaded = finish(config.load_project(canonical.clone())).await?;
        assert!(!loaded.group_writable);
        let validated = entry(loaded.config);
        let root_key = canonical.to_str().ok_or("non UTF8 root")?.to_owned();
        let digest = trust::fingerprint(Some(&root_key), &validated)?;
        let approvals = ApprovalStore::new(root.clone(), pool.clone());
        assert!(matches!(
            finish(approvals.load())
                .await?
                .document
                .lookup(&root_key, "hello", digest),
            Lookup::Pending { .. }
        ));
        let at = || 42; // Injected native clock.
        written(approvals.decide_approved(root_key.clone(), validated.clone(), digest, at()))
            .await?;
        assert!(matches!(
            finish(approvals.load())
                .await?
                .document
                .lookup(&root_key, "hello", digest),
            Lookup::Approved
        ));
        written(approvals.decide_denied(root_key.clone(), "hello".into(), digest, at())).await?;
        assert!(matches!(
            finish(approvals.load())
                .await?
                .document
                .lookup(&root_key, "hello", digest),
            Lookup::Denied
        ));
        written(approvals.revoke_approved_only(root_key.clone(), "hello".into())).await?;
        assert!(matches!(
            finish(approvals.load())
                .await?
                .document
                .lookup(&root_key, "hello", digest),
            Lookup::Denied
        ));
        written(approvals.revoke(root_key.clone(), "hello".into())).await?;
        assert!(matches!(
            finish(approvals.load())
                .await?
                .document
                .lookup(&root_key, "hello", digest),
            Lookup::Pending { .. }
        ));
        let key = trust::instance_key(Some(&root_key), &validated)?;
        let state = StateStore::new(root.clone(), pool.clone());
        written(state.set_disabled(key.clone(), true, vec![key.clone()])).await?;
        let StateLoad::Ok(keys) = finish(state.load()).await? else {
            return Err("state fail closed".into());
        };
        assert!(keys.contains(&key));
        written(state.set_disabled(key.clone(), false, vec![key.clone()])).await?;
        let StateLoad::Ok(keys) = finish(state.load()).await? else {
            return Err("state fail closed".into());
        };
        assert!(!keys.contains(&key));
        const FUTURE: &[u8] = br#"{"schema_version":2,"records":[]}"#;
        put(&pool, root.clone(), "extension-approvals.json", FUTURE).await?;
        assert_eq!(
            written(approvals.decide_approved(root_key, validated, digest, at()))
                .await
                .unwrap_err(),
            StoreError::ApprovalInvalid
        );
        assert_eq!(
            std::fs::read(root.join("extension-approvals.json"))?,
            FUTURE
        );
        // The public current edit API is exercised in both actual locations.
        let edits = ConfigEditStore::new(pool.clone());
        for location in [
            ConfigLocation::User {
                directory: root.clone(),
            },
            ConfigLocation::Project {
                root: canonical.clone(),
            },
        ] {
            let first = finish(edits.inspect(location.clone())).await??;
            assert!(first.exists());
            let hello = first.document().entries()[0].clone();
            assert!(
                !written(edits.edit(
                    location.clone(),
                    first.version().clone(),
                    RegistrationEdit::replace("hello", hello)
                ))
                .await?
                .changed
            );
            let additional = Entry::from_value(
                serde_json::json!({"id":"added","execution":{"kind":"javascript","script":"/fixture.js"}}),
                location.scope(),
            )?;
            written(edits.edit(
                location.clone(),
                first.version().clone(),
                RegistrationEdit::add(additional),
            ))
            .await?;
            assert_eq!(
                written(edits.edit(
                    location.clone(),
                    first.version().clone(),
                    RegistrationEdit::remove("hello")
                ))
                .await
                .unwrap_err(),
                StoreError::ConfigurationChanged
            );
            let next = finish(edits.inspect(location.clone())).await??;
            assert_eq!(next.document().entries().len(), 2);
            written(edits.edit(
                location.clone(),
                next.version().clone(),
                RegistrationEdit::remove("added"),
            ))
            .await?;
            let restored = finish(edits.inspect(location.clone())).await??;
            assert_eq!(restored.document().entries().len(), 1);
            let loaded = if location.scope() == Scope::User {
                finish(config.load_user(location.path())).await?
            } else {
                finish(config.load_project(canonical.clone())).await?.config
            };
            assert_eq!(entry(loaded).id(), "hello");
        }
        // Reading a new project does not create .soda; explicit edit does.
        let new_project = root.join("new-project");
        std::fs::create_dir(&new_project)?;
        let location = ConfigLocation::Project {
            root: new_project.clone(),
        };
        let empty = finish(edits.inspect(location.clone())).await??;
        assert!(!empty.exists());
        assert!(!new_project.join(".soda").exists());
        let native = Entry::from_value(
            serde_json::json!({"id":"new","execution":{"kind":"native","program":"/fixture"}}),
            Scope::Project,
        )?;
        written(edits.edit(
            location.clone(),
            empty.version().clone(),
            RegistrationEdit::add(native),
        ))
        .await?;
        let saved = finish(edits.inspect(location.clone())).await??;
        written(edits.edit(
            location.clone(),
            saved.version().clone(),
            RegistrationEdit::remove("new"),
        ))
        .await?;
        let empty = finish(edits.inspect(location)).await??;
        assert!(empty.exists());
        assert!(empty.document().entries().is_empty());
        assert!(!edits.is_writing());
        assert!(!approvals.is_writing());
        assert!(!state.is_writing());
        assert_eq!(pool.in_flight(), 0);
        assert!(!root.join("extension-approvals.json.lock").exists());
        println!(
            "config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation; versioned add/replace/remove/conflict/no-op/missing-project/empty-document passed; no extension executed"
        );
        Ok(())
    }
}
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    linux::run().await
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("unsupported configuration store platform");
    std::process::exit(2)
}
