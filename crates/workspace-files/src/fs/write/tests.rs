use super::*;
use crate::fs::tests::{Temp, run, ticket};
use sodashitsu_persist::TargetEffect;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
#[tokio::test]
async fn actual_replace_preserves_mode_and_reports_real_effect() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("tool"), b"before").unwrap();
    fs::set_permissions(root.join("tool"), fs::Permissions::from_mode(0o755)).unwrap();
    let ticket = ticket(root.clone(), "tool").await;
    let (result, effect, cleanup) =
        run(move |ctx| save(ctx, &ticket, &Text::parse("")?, || Ok(()))).await;
    assert_eq!(result.unwrap(), Version::of(b""));
    assert_eq!(effect, TargetEffect::Replaced);
    assert!(!cleanup);
    assert!(fs::read(root.join("tool")).unwrap().is_empty());
    assert_eq!(
        fs::metadata(root.join("tool"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o755
    );
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
}
#[tokio::test]
async fn external_content_change_and_same_content_inode_replacement_never_overwrite() {
    for same_bytes in [false, true] {
        let temp = Temp::new();
        let root = temp.0.clone();
        fs::write(root.join("file"), b"before").unwrap();
        let ticket = ticket(root.clone(), "file").await;
        let actual = if same_bytes {
            b"before".as_slice()
        } else {
            b"other".as_slice()
        };
        fs::write(root.join("new"), actual).unwrap();
        fs::rename(root.join("new"), root.join("file")).unwrap();
        let invoked = Arc::new(AtomicBool::new(false));
        let check = invoked.clone();
        let (result, effect, cleanup) = run(move |ctx| {
            save(ctx, &ticket, &Text::parse("after")?, || {
                check.store(true, Ordering::Release);
                Ok(())
            })
        })
        .await;
        assert_eq!(result.unwrap_err(), Error::Changed);
        assert_eq!(effect, TargetEffect::None);
        assert!(!cleanup);
        assert!(!invoked.load(Ordering::Acquire));
        assert_eq!(fs::read(root.join("file")).unwrap(), actual);
    }
}
#[tokio::test]
async fn final_file_recheck_rejects_a_change_after_temp_preparation() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("file"), b"before").unwrap();
    let ticket = ticket(root.clone(), "file").await;
    let changed = root.clone();
    let called = Arc::new(AtomicBool::new(false));
    let invoke = called.clone();
    let (result, effect, cleanup) = run(move |ctx| {
        save_inner(
            ctx,
            &ticket,
            &Text::parse("after")?,
            || {
                invoke.store(true, Ordering::Release);
                Ok(())
            },
            || {
                fs::write(changed.join("file"), b"concurrent").unwrap();
            },
        )
    })
    .await;
    assert_eq!(result.unwrap_err(), Error::Changed);
    assert_eq!(effect, TargetEffect::None);
    assert!(!cleanup);
    assert!(!called.load(Ordering::Acquire));
    assert_eq!(fs::read(root.join("file")).unwrap(), b"concurrent");
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
}
#[tokio::test]
async fn current_predicate_rejection_preserves_original_bytes_and_mode() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("file"), b"before").unwrap();
    fs::set_permissions(root.join("file"), fs::Permissions::from_mode(0o755)).unwrap();
    let ticket = ticket(root.clone(), "file").await;
    let (result, effect, cleanup) =
        run(move |ctx| save(ctx, &ticket, &Text::parse("after")?, || Err(Error::Stale))).await;
    assert_eq!(result.unwrap_err(), Error::Stale);
    assert_eq!(effect, TargetEffect::None);
    assert!(!cleanup);
    assert_eq!(fs::read(root.join("file")).unwrap(), b"before");
    assert_eq!(
        fs::metadata(root.join("file"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o755
    );
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
}
#[tokio::test]
async fn cleanup_failure_is_not_confused_with_absent_replacement() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("file"), b"before").unwrap();
    let ticket = ticket(root.clone(), "file").await;
    let inject = root.clone();
    let (result, effect, cleanup) = run(move |ctx| {
        save_inner(
            ctx,
            &ticket,
            &Text::parse("after")?,
            || Ok(()),
            || {
                let temporary = fs::read_dir(&inject)
                    .unwrap()
                    .map(|e| e.unwrap().path())
                    .find(|p| {
                        p.file_name()
                            .unwrap()
                            .to_str()
                            .unwrap()
                            .starts_with(".soda-tmp-")
                    })
                    .unwrap();
                fs::write(temporary.join("foreign"), b"must not delete").unwrap();
            },
        )
    })
    .await;
    assert!(result.is_err());
    assert_eq!(effect, TargetEffect::Replaced);
    assert!(cleanup);
    assert_eq!(fs::read(root.join("file")).unwrap(), b"after");
}
#[tokio::test]
async fn special_mode_is_readable_but_never_a_writable_ticket() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("file"), b"before").unwrap();
    fs::set_permissions(root.join("file"), fs::Permissions::from_mode(0o1755)).unwrap();
    let ticket = ticket(root.clone(), "file").await;
    assert!(!ticket.writable());
    let (result, effect, _) =
        run(move |ctx| save(ctx, &ticket, &Text::parse("after")?, || Ok(()))).await;
    assert_eq!(result.unwrap_err(), Error::Unsupported);
    assert_eq!(effect, TargetEffect::None);
    assert_eq!(fs::read(root.join("file")).unwrap(), b"before");
}
