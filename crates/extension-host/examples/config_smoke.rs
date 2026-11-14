//! An isolated, non-executing configuration/approval/state round trip.
#[cfg(target_os = "linux")]
mod linux {
    use sodashitsu_extension_host::{
        approval::{self, Lookup},
        config::{ConfigLoad, Scope},
        state::StateLoad,
        store::{
            StoreError, StoreResult, WriteOperation, WriteOutcome, WriteReport,
            approval::ApprovalStore, config::ConfigStore, root::resolve_project_root,
            state::StateStore,
        },
    };
    use sodashitsu_persist::{
        Error, Kind, Result, Stage,
        atomic::PreparedWrite,
        file::ParentDir,
        operation::{Operation, OperationPool, Outcome},
    };
    use sodashitsu_protocol::raw_json::Utf16String;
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
    fn entry(mut load: ConfigLoad) -> sodashitsu_extension_host::config::ValidatedEntry {
        assert!(load.problem.is_none());
        assert_eq!(load.entries.len(), 1);
        load.entries.remove(0)
    }
    pub async fn run() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let root = PathBuf::from(std::env::args_os().nth(1).ok_or("expected isolated root")?);
        let pool = OperationPool::new();
        let config = ConfigStore::new(pool.clone());
        const BODY: &[u8] = br#"{"extensions":[{"id":"hello","command":"echo fixture-only"}]}"#;
        put(&pool, root.clone(), "extensions.json", BODY).await?;
        assert_eq!(
            entry(finish(config.load_user(root.join("extensions.json"))).await?)
                .entry()
                .id,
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
        let digest = approval::entry_digest(&root_key, validated.entry());
        let approvals = ApprovalStore::new(root.clone(), pool.clone());
        assert!(matches!(
            finish(approvals.load())
                .await?
                .lookup(&root_key, "hello", digest),
            Lookup::None { .. }
        ));
        let at = || Utf16String::from("2026-11-14T00:00:00.000Z"); // Injected smoke clock, captured before each operation.
        written(approvals.decide_approved(root_key.clone(), validated.clone(), digest, at()))
            .await?;
        assert!(matches!(
            finish(approvals.load())
                .await?
                .lookup(&root_key, "hello", digest),
            Lookup::Approved
        ));
        written(approvals.decide_denied(root_key.clone(), "hello".into(), digest, at())).await?;
        assert!(matches!(
            finish(approvals.load())
                .await?
                .lookup(&root_key, "hello", digest),
            Lookup::Approved
        ));
        written(approvals.revoke_approved_only(root_key.clone(), "hello".into())).await?;
        assert!(matches!(
            finish(approvals.load())
                .await?
                .lookup(&root_key, "hello", digest),
            Lookup::Denied
        ));
        written(approvals.revoke(root_key.clone(), "hello".into())).await?;
        assert!(matches!(
            finish(approvals.load())
                .await?
                .lookup(&root_key, "hello", digest),
            Lookup::None { .. }
        ));
        let key = Utf16String::from(
            approval::instance_key(Scope::Project, Some(&root_key), "hello")?.as_str(),
        );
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
        const FUTURE: &[u8] = br#"{"version":2,"keep":"future-record"}"#;
        put(&pool, root.clone(), "extension-approvals.json", FUTURE).await?;
        assert_eq!(
            written(approvals.decide_approved(root_key, validated, digest, at()))
                .await
                .unwrap_err(),
            StoreError::ApprovalFuture
        );
        assert_eq!(
            std::fs::read(root.join("extension-approvals.json"))?,
            FUTURE
        );
        assert!(!approvals.is_writing());
        assert!(!state.is_writing());
        assert_eq!(pool.in_flight(), 0);
        assert!(!root.join("extension-approvals.json.lock").exists());
        println!(
            "config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed"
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
