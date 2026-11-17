#![cfg(all(feature = "io", target_os = "linux"))]
mod common;
use common::{Temp, run};
use sodashitsu_persist::{
    Error, Kind, Stage, TargetEffect,
    atomic::{CommitMode, PreparedWrite},
    file::{DirectoryPolicy, ParentDir},
    operation::{OperationPool, Outcome},
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, time::Duration};
#[tokio::test]
async fn explicit_mode_keeps_executable_bits_without_changing_project_directory() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o770)).unwrap();
    fs::write(root.join("tool.sh"), b"before").unwrap();
    fs::set_permissions(root.join("tool.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    run(move |ctx| {
        let parent = ParentDir::open_with_policy(ctx, &root, DirectoryPolicy::project())?;
        let write =
            PreparedWrite::prepare_with_mode(ctx, &parent, Path::new("tool.sh"), b"after", 0o755)?;
        assert_eq!(fs::read(root.join("tool.sh")).unwrap(), b"before");
        assert!(write.commit(ctx, None)?.replaced);
        assert_eq!(fs::read(root.join("tool.sh")).unwrap(), b"after");
        assert_eq!(
            fs::metadata(root.join("tool.sh"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o755
        );
        assert_eq!(parent.metadata(ctx)?.mode, 0o770);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn special_or_unknown_mode_bits_fail_before_creating_temporary_entries() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("file"), b"before").unwrap();
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        for mode in [0o1000, 0o2000, 0o4000, 0o10000, u32::MAX] {
            assert_eq!(
                PreparedWrite::prepare_with_mode(ctx, &parent, Path::new("file"), b"after", mode)
                    .unwrap_err()
                    .kind,
                Kind::Permissions
            );
        }
        assert_eq!(fs::read(root.join("file")).unwrap(), b"before");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn explicit_mode_still_obeys_current_predicate_and_reports_no_replacement() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("tool.sh"), b"before").unwrap();
    fs::set_permissions(root.join("tool.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    let checked = root.clone();
    let op = OperationPool::new()
        .start(Duration::from_secs(5), move |ctx| {
            let parent = ParentDir::open(ctx, &root)?;
            let write = PreparedWrite::prepare_with_mode(
                ctx,
                &parent,
                Path::new("tool.sh"),
                b"after",
                0o755,
            )?;
            write.commit_with_check(ctx, None, CommitMode::Replace, || {
                Err(Error::new(Kind::ConditionChanged, Stage::Commit))
            })
        })
        .unwrap();
    let monitor = op.cancellation();
    assert!(matches!(
        op.wait().await,
        Outcome::Finished(Err(Error {
            kind: Kind::ConditionChanged,
            ..
        }))
    ));
    let result = monitor.settled().await;
    assert_eq!(result.effect, TargetEffect::None);
    assert!(!result.cleanup_incomplete);
    assert_eq!(fs::read(checked.join("tool.sh")).unwrap(), b"before");
    assert_eq!(
        fs::metadata(checked.join("tool.sh"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o755
    );
    assert_eq!(fs::read_dir(&checked).unwrap().count(), 1);
}
