use super::*;
use crate::fs::tests::{Temp, run, ticket};
use sodashitsu_persist::{
    TargetEffect,
    operation::{CancelDecision, OperationPool, Outcome},
};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

async fn scoped_ticket(root: PathBuf, file: &'static str) -> ScopedReadTicket {
    run(move |ctx| {
        let instance = project_instance(ctx, &root)?;
        Ok(read_scoped_bounded(ctx, &root, &instance, &FilePath::parse(file)?, 4096)?.ticket)
    })
    .await
    .0
    .unwrap()
}

#[tokio::test]
async fn scoped_save_replaces_the_read_version_and_returns_the_new_version() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::create_dir(root.join("docs")).unwrap();
    fs::write(root.join("docs/note"), b"old").unwrap();
    let ticket = scoped_ticket(root.clone(), "docs/note").await;
    let path = ticket.file.path.clone();
    let expected = ticket.instance.clone();
    let (saved, effect, cleanup) = run(move |ctx| {
        let replacement = Text::parse("新しい\r\n")?;
        let version = save_scoped(ctx, &ticket, &replacement, || Ok(()))?;
        let saved = read_scoped_bounded(ctx, &root, &expected, &path, 4096)?;
        assert_eq!(saved.text, replacement);
        assert_eq!(saved.ticket.file.version, version);
        Ok(version)
    })
    .await;
    assert_eq!(saved.unwrap(), Version::of("新しい\r\n".as_bytes()));
    assert_eq!(effect, TargetEffect::Replaced);
    assert!(!cleanup);
    assert_eq!(fs::read_dir(temp.0.join("docs")).unwrap().count(), 1);
}

#[tokio::test]
async fn scoped_edit_reserves_management_files_through_a_project_alias() {
    let temp = Temp::new();
    let project = temp.0.join("project");
    let alias = temp.0.join("alias");
    let managed = temp.0.join(".SoDa");
    let relocated = managed.join("project");
    fs::create_dir(&project).unwrap();
    fs::create_dir(&managed).unwrap();
    fs::write(project.join("note"), b"before").unwrap();
    symlink(&project, &alias).unwrap();
    let issued = scoped_ticket(alias.clone(), "note").await;
    assert!(issued.writable());

    fs::rename(&project, &relocated).unwrap();
    fs::remove_file(&alias).unwrap();
    symlink(&relocated, &alias).unwrap();
    let read = scoped_ticket(alias, "note").await;
    assert!(!read.writable(), "the physical root is reserved");

    let (result, effect, cleanup) =
        run(move |context| save_scoped(context, &issued, &Text::parse("after")?, || Ok(()))).await;
    assert_eq!(result, Err(Error::Unsupported));
    assert_eq!(effect, TargetEffect::None);
    assert!(!cleanup);
    assert_eq!(fs::read(relocated.join("note")).unwrap(), b"before");
    assert_eq!(fs::read_dir(relocated).unwrap().count(), 1);
}

#[tokio::test]
async fn scoped_save_rejects_a_replaced_project_before_permission() {
    let temp = Temp::new();
    let root = temp.0.join("project");
    let previous = temp.0.join("previous");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("note"), b"same bytes").unwrap();
    let ticket = scoped_ticket(root.clone(), "note").await;
    fs::rename(&root, &previous).unwrap();
    fs::create_dir(&root).unwrap();
    fs::write(root.join("note"), b"same bytes").unwrap();

    let (saved, effect, cleanup) = run(move |ctx| {
        save_scoped(ctx, &ticket, &Text::parse("new")?, || {
            panic!("a different project cannot reach permission")
        })
    })
    .await;
    assert_eq!(saved, Err(Error::Stale));
    assert_eq!(effect, TargetEffect::None);
    assert!(!cleanup);
    assert_eq!(fs::read(root.join("note")).unwrap(), b"same bytes");
    assert_eq!(fs::read(previous.join("note")).unwrap(), b"same bytes");
}

#[tokio::test]
async fn scoped_save_rechecks_the_handle_even_with_the_same_project_stat() {
    let temp = Temp::new();
    let root = temp.0.join("project");
    let other = temp.0.join("other");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&other).unwrap();
    fs::write(root.join("note"), b"original").unwrap();
    let mut ticket = scoped_ticket(root.clone(), "note").await;

    let (saved, effect, cleanup) = run(move |ctx| {
        let other = project_instance(ctx, &other)?;
        assert_ne!(ticket.instance.stat, other.stat);
        assert!(ticket.instance.handle != other.handle);
        ticket.instance.handle = other.handle;
        save_scoped(ctx, &ticket, &Text::parse("new")?, || Ok(()))
    })
    .await;
    assert_eq!(saved, Err(Error::Stale));
    assert_eq!(effect, TargetEffect::None);
    assert!(!cleanup);
    assert_eq!(fs::read(root.join("note")).unwrap(), b"original");
}

#[tokio::test]
async fn scoped_save_rejects_a_root_or_child_replaced_after_preparation() {
    for (replace_root, expected) in [(false, Error::Changed), (true, Error::Stale)] {
        let temp = Temp::new();
        let root = temp.0.join("project");
        let child = root.join("docs");
        let previous = temp.0.join("previous");
        fs::create_dir_all(&child).unwrap();
        fs::write(child.join("note"), b"original").unwrap();
        let ticket = scoped_ticket(root.clone(), "docs/note").await;
        let (moved, note) = if replace_root {
            (root, "docs/note")
        } else {
            (child, "note")
        };
        let replacement = moved.join(note);
        let original = previous.join(note);
        let (saved, effect, cleanup) = run({
            let previous = previous.clone();
            let replacement = replacement.clone();
            move |ctx| {
                save_scoped_inner(
                    ctx,
                    &ticket,
                    &Text::parse("new")?,
                    || panic!("a replaced directory cannot reach permission"),
                    SaveHooks::after_prepare(|| {
                        fs::rename(&moved, &previous).unwrap();
                        fs::create_dir_all(replacement.parent().unwrap()).unwrap();
                        fs::write(replacement, b"replacement").unwrap();
                    }),
                )
            }
        })
        .await;
        assert_eq!(saved, Err(expected));
        assert_eq!(effect, TargetEffect::None);
        assert!(!cleanup);
        assert_eq!(fs::read(&original).unwrap(), b"original");
        assert_eq!(fs::read(&replacement).unwrap(), b"replacement");
        assert_eq!(fs::read_dir(original.parent().unwrap()).unwrap().count(), 1);
        assert_eq!(
            fs::read_dir(replacement.parent().unwrap()).unwrap().count(),
            1
        );
    }
}

#[tokio::test]
async fn scoped_save_rechecks_mode_and_links_after_a_writable_read() {
    for (change, expected) in [
        ("mode", Error::Changed),
        ("hardlink", Error::Unsupported),
        ("symlink", Error::Unsupported),
    ] {
        let temp = Temp::new();
        let root = temp.0.clone();
        let file = root.join("note");
        let other = root.join("other");
        fs::write(&file, b"original").unwrap();
        let ticket = scoped_ticket(root.clone(), "note").await;
        match change {
            "mode" => fs::set_permissions(&file, fs::Permissions::from_mode(0o1755)).unwrap(),
            "hardlink" => fs::hard_link(&file, &other).unwrap(),
            "symlink" => {
                fs::rename(&file, &other).unwrap();
                std::os::unix::fs::symlink(&other, &file).unwrap();
            }
            _ => unreachable!(),
        }
        let count = fs::read_dir(&root).unwrap().count();
        let (saved, effect, cleanup) = run(move |ctx| {
            save_scoped(ctx, &ticket, &Text::parse("new")?, || {
                panic!("a changed file cannot reach permission")
            })
        })
        .await;
        assert_eq!(saved, Err(expected));
        assert_eq!(effect, TargetEffect::None);
        assert!(!cleanup);
        assert_eq!(fs::read(&file).unwrap(), b"original");
        assert_eq!(fs::read_dir(&root).unwrap().count(), count);
        if change != "mode" {
            assert_eq!(fs::read(other).unwrap(), b"original");
        }
        let metadata = fs::symlink_metadata(file).unwrap();
        match change {
            "mode" => assert_eq!(metadata.mode() & 0o7777, 0o1755),
            "hardlink" => assert_eq!(metadata.nlink(), 2),
            "symlink" => assert!(metadata.file_type().is_symlink()),
            _ => unreachable!(),
        }
    }
}

#[tokio::test]
async fn scoped_save_leaves_the_original_when_current_permission_is_denied() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("note"), b"original").unwrap();
    let ticket = scoped_ticket(root.clone(), "note").await;
    let (saved, effect, cleanup) =
        run(move |ctx| save_scoped(ctx, &ticket, &Text::parse("new")?, || Err(Error::Cancelled)))
            .await;
    assert_eq!(saved, Err(Error::Cancelled));
    assert_eq!(effect, TargetEffect::None);
    assert!(!cleanup);
    assert_eq!(fs::read(root.join("note")).unwrap(), b"original");
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[tokio::test]
async fn scoped_save_distinguishes_a_precommit_deadline_from_an_owned_commit() {
    for committing in [false, true] {
        let temp = Temp::new();
        let root = temp.0.clone();
        fs::write(root.join("note"), b"original").unwrap();
        let ticket = scoped_ticket(root.clone(), "note").await;
        let pool = OperationPool::with_limit(1).unwrap();
        let (enter, entered) = tokio::sync::oneshot::channel();
        let (release, released) = std::sync::mpsc::channel();
        let operation = pool
            .start(Duration::from_secs(1), move |ctx| {
                let pause = || {
                    enter.send(()).unwrap();
                    released.recv_timeout(Duration::from_secs(6)).unwrap();
                };
                let text = Text::parse("new").unwrap();
                let saved = if committing {
                    save_scoped(ctx, &ticket, &text, || {
                        pause();
                        Ok(())
                    })
                } else {
                    save_scoped_inner(
                        ctx,
                        &ticket,
                        &text,
                        || panic!("expired preparation cannot be authorized"),
                        SaveHooks::after_prepare(pause),
                    )
                };
                Ok(saved)
            })
            .unwrap();
        entered.await.unwrap();
        let owner = operation.cancellation();
        let outcome = operation.wait().await;
        assert_eq!(pool.in_flight(), 1);
        assert_eq!(fs::read(root.join("note")).unwrap(), b"original");
        if committing {
            let Outcome::CommitInProgress(pending) = outcome else {
                panic!("deadline discarded the accepted commit: {outcome:?}");
            };
            assert_eq!(owner.cancel(), CancelDecision::CommitInProgress);
            release.send(()).unwrap();
            assert_eq!(pending.wait().await.unwrap(), Ok(Version::of(b"new")));
        } else {
            assert!(matches!(outcome, Outcome::TimedOut(_)));
            release.send(()).unwrap();
        }
        let settled = owner.settled().await;
        assert!(!settled.cleanup_incomplete);
        if committing {
            assert_eq!(settled.effect, TargetEffect::Replaced);
            assert_eq!(fs::read(root.join("note")).unwrap(), b"new");
        } else {
            assert_eq!(settled.effect, TargetEffect::None);
            assert_eq!(fs::read(root.join("note")).unwrap(), b"original");
        }
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
        assert_eq!(pool.in_flight(), 0);
    }
}

#[tokio::test]
async fn scoped_save_refuses_permission_when_final_recheck_exhausts_the_deadline() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("note"), b"original").unwrap();
    let ticket = scoped_ticket(root.clone(), "note").await;
    let checked = Arc::new(AtomicBool::new(false));
    let called = checked.clone();
    let (enter, entered) = tokio::sync::oneshot::channel();
    let (release, released) = std::sync::mpsc::channel();
    let operation = OperationPool::new()
        .start(Duration::from_secs(1), move |ctx| {
            Ok(save_scoped_inner(
                ctx,
                &ticket,
                &Text::parse("new").unwrap(),
                || {
                    called.store(true, Ordering::Release);
                    Ok(())
                },
                SaveHooks {
                    after_prepare: || {},
                    after_final_read: || {
                        enter.send(()).unwrap();
                        released.recv_timeout(Duration::from_secs(6)).unwrap();
                    },
                },
            ))
        })
        .unwrap();
    entered.await.unwrap();
    let owner = operation.cancellation();
    let Outcome::CommitInProgress(pending) = operation.wait().await else {
        panic!("the operation must still own the commit section");
    };
    release.send(()).unwrap();
    assert_eq!(pending.wait().await.unwrap(), Err(Error::TimedOut));
    assert!(!checked.load(Ordering::Acquire));
    let settled = owner.settled().await;
    assert_eq!(settled.effect, TargetEffect::None);
    assert!(!settled.cleanup_incomplete);
    assert_eq!(fs::read(root.join("note")).unwrap(), b"original");
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[tokio::test]
async fn scoped_save_reports_replacement_even_when_cleanup_fails() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("note"), b"original").unwrap();
    let ticket = scoped_ticket(root.clone(), "note").await;
    let (saved, effect, cleanup) = run({
        let root = root.clone();
        move |ctx| {
            save_scoped_inner(
                ctx,
                &ticket,
                &Text::parse("new")?,
                || Ok(()),
                SaveHooks::after_prepare(|| leave_unowned_entry(&root)),
            )
        }
    })
    .await;
    assert!(saved.is_err());
    assert_eq!(effect, TargetEffect::Replaced);
    assert!(cleanup);
    assert_eq!(fs::read(root.join("note")).unwrap(), b"new");
}

fn leave_unowned_entry(root: &Path) {
    let temporary = fs::read_dir(root)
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
}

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
            || leave_unowned_entry(&inject),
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
