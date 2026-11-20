use super::*;
use crate::operation::{OperationPool, Outcome};
use std::{
    fs,
    os::unix::{
        ffi::OsStringExt,
        fs::{DirBuilderExt, PermissionsExt, symlink},
    },
    time::Duration,
};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let root =
            std::env::temp_dir().join(crate::atomic::random_name("soda-directory-").unwrap());
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        Self(root)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
async fn run(work: impl FnOnce(&Context) -> Result<()> + Send + 'static) {
    assert!(matches!(
        OperationPool::new()
            .start(Duration::from_secs(5), work)
            .unwrap()
            .wait()
            .await,
        Outcome::Finished(Ok(()))
    ));
}
fn cutoff() -> Instant {
    Instant::now() + Duration::from_secs(2)
}

#[tokio::test]
async fn exact_open_rejects_link_components_on_open_and_revalidation() {
    let f = Fixture::new();
    let home = f.0.join("home");
    let root = home.join("records");
    let alias = f.0.join("alias");
    fs::create_dir_all(&root).unwrap();
    symlink(&home, &alias).unwrap();
    symlink(&root, f.0.join("linked-records")).unwrap();
    run(move |ctx| {
        let open = ParentDir::open_exact(ctx, &root)?;
        assert!(ParentDir::open_exact(ctx, &alias.join("records")).is_err());
        assert!(ParentDir::open_exact(ctx, &f.0.join("linked-records")).is_err());
        assert_eq!(
            ParentDir::open(ctx, &alias.join("records"))?.identity(),
            open.identity()
        );
        let moved = f.0.join("moved");
        fs::rename(&home, &moved).unwrap();
        symlink(&moved, &home).unwrap();
        assert!(open.verify_current(ctx).is_err());
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn final_directory_open_observes_symlink_retarget_before_open() {
    let f = Fixture::new();
    let original = f.0.join("original");
    let replacement = f.0.join("replacement");
    let logical = f.0.join("logical");
    fs::create_dir(&original).unwrap();
    fs::create_dir(&replacement).unwrap();
    symlink(&original, &logical).unwrap();
    run(move |ctx| {
        let pinned = ParentDir::open_with_policy(ctx, &logical, DirectoryPolicy::project())?;
        let expected = pinned.stable_handle(ctx)?;
        pinned.verify_logical_name(ctx, &expected)?;
        let result = pinned.verify_logical_name_before_open(ctx, &expected, || {
            // Leave the original canonical name and inode present.
            fs::remove_file(&logical).unwrap();
            symlink(&replacement, &logical).unwrap();
        });
        assert_eq!(
            result.err().map(|error| error.kind),
            Some(Kind::ParentChanged)
        );
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn rejects_stop_after_directory_verification() {
    use crate::operation::CancelDecision;
    use std::{process::Command, sync::mpsc};
    use tokio::sync::oneshot;

    let pool = OperationPool::new();
    for expected in [Kind::Cancelled, Kind::TimedOut] {
        let fixture = Fixture::new();
        let project = fixture.0.clone();
        let (entered, ready) = oneshot::channel();
        let (resume, release) = mpsc::channel();
        let (reported, result) = oneshot::channel();
        let operation = pool
            .start(Duration::from_millis(600), move |context| {
                let root = ParentDir::open(context, &project)?;
                let mut command = Command::new("/usr/bin/touch");
                command.arg("launched");
                let child = root.spawn_in_checked(context, &mut command, || {
                    entered.send(()).unwrap();
                    release.recv_timeout(Duration::from_secs(5)).unwrap();
                    Ok(())
                });
                let stopped = match child {
                    Ok(mut child) => {
                        assert!(child.wait().unwrap().success());
                        None
                    }
                    Err(error) => Some(error.kind),
                };
                reported.send(stopped).unwrap();
                Ok(())
            })
            .unwrap();
        let cancellation = operation.cancellation();
        ready.await.unwrap();
        if expected == Kind::Cancelled {
            assert_eq!(cancellation.cancel(), CancelDecision::Cancelled);
        } else {
            tokio::time::sleep(Duration::from_millis(650)).await;
        }
        resume.send(()).unwrap();
        operation.wait().await;
        cancellation.settled().await;
        assert_eq!(result.await.unwrap(), Some(expected));
        assert!(!fixture.0.join("launched").exists());
        assert_eq!(pool.in_flight(), 0);
    }
}

#[tokio::test]
async fn private_default_rejects_shared_parent_but_project_policy_keeps_its_mode() {
    let f = Fixture::new();
    fs::set_permissions(&f.0, fs::Permissions::from_mode(0o770)).unwrap();
    run(move |ctx| {
        assert_eq!(
            ParentDir::open(ctx, &f.0).unwrap_err().kind,
            Kind::Permissions
        );
        let project = ParentDir::open_with_policy(ctx, &f.0, DirectoryPolicy::project())?;
        assert_eq!(project.metadata(ctx)?.mode, 0o770);
        Ok(())
    })
    .await;
}
#[tokio::test]
async fn directory_policy_is_inherited_and_rechecked_after_mode_change() {
    let f = Fixture::new();
    fs::DirBuilder::new()
        .mode(0o750)
        .create(f.0.join("child"))
        .unwrap();
    run(move |ctx| {
        let private = ParentDir::open(ctx, &f.0)?;
        let private_child = ParentDir::open_child(ctx, &private, Path::new("child"))?;
        let project = ParentDir::open_with_policy(ctx, &f.0, DirectoryPolicy::project())?;
        let project_child = ParentDir::open_child(ctx, &project, Path::new("child"))?;
        fs::set_permissions(f.0.join("child"), fs::Permissions::from_mode(0o770)).unwrap();
        assert_eq!(
            private_child.verify_current(ctx).unwrap_err().kind,
            Kind::Permissions
        );
        assert_eq!(
            ParentDir::open_child(ctx, &private, Path::new("child"))
                .unwrap_err()
                .kind,
            Kind::Permissions
        );
        project_child.verify_current(ctx)?;
        assert_eq!(project_child.metadata(ctx)?.mode, 0o770);
        Ok(())
    })
    .await;
}
#[tokio::test]
async fn explicit_directory_owner_and_invalid_policy_are_not_ignored() {
    let f = Fixture::new();
    run(move |ctx| {
        let wrong_uid = current_uid()?.checked_add(1).unwrap();
        let policy = DirectoryPolicy {
            expected_uid: Some(wrong_uid),
            forbidden_mode: 0,
        };
        assert_eq!(
            ParentDir::open_with_policy(ctx, &f.0, policy)
                .unwrap_err()
                .kind,
            Kind::WrongOwner
        );
        let policy = DirectoryPolicy {
            expected_uid: None,
            forbidden_mode: 0o10000,
        };
        assert_eq!(
            ParentDir::open_with_policy(ctx, &f.0, policy)
                .unwrap_err()
                .kind,
            Kind::InvalidLimit
        );
        Ok(())
    })
    .await;
}
#[tokio::test]
async fn pinned_names_are_independent_bounded_and_keep_literal_non_utf8_names() {
    let f = Fixture::new();
    for name in [
        OsString::from("aa"),
        OsString::from("bb"),
        OsString::from_vec(vec![0xff, b'x']),
    ] {
        fs::write(f.0.join(name), b"x").unwrap();
    }
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &f.0)?;
        let mut first = parent.names(ctx, 3, 6, cutoff())?;
        assert!(!first.limited);
        assert_eq!(first.names.len(), 3);
        assert!(first.names.contains(&OsString::from_vec(vec![0xff, b'x'])));
        let mut second = parent.names(ctx, 3, 6, cutoff())?;
        first.names.sort();
        second.names.sort();
        assert_eq!(first.names, second.names);
        let count = parent.names(ctx, 2, 6, cutoff())?;
        assert!(count.limited);
        assert_eq!(count.names.len(), 2);
        let bytes = parent.names(ctx, 3, 3, cutoff())?;
        assert!(bytes.limited);
        assert_eq!(bytes.names.len(), 1);
        let elapsed = parent.names(ctx, 3, 6, Instant::now() - Duration::from_secs(1))?;
        assert!(elapsed.limited);
        assert!(elapsed.names.is_empty());
        assert_eq!(
            parent.names(ctx, 0, 6, cutoff()).err().unwrap().kind,
            Kind::InvalidLimit
        );
        assert_eq!(
            parent
                .names(ctx, 3, usize::MAX, cutoff())
                .err()
                .unwrap()
                .kind,
            Kind::InvalidLimit
        );
        Ok(())
    })
    .await;
}
#[tokio::test]
async fn metadata_never_follows_links_or_blocks_on_fifo_and_includes_hardlink_count() {
    let f = Fixture::new();
    fs::write(f.0.join("file"), b"hello").unwrap();
    fs::hard_link(f.0.join("file"), f.0.join("hard")).unwrap();
    symlink("file", f.0.join("link")).unwrap();
    nix::unistd::mkfifo(&f.0.join("pipe"), nix::sys::stat::Mode::S_IRUSR).unwrap();
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &f.0)?;
        assert_eq!(
            parent.entry_metadata(ctx, Path::new("link"))?.file_type,
            FileType::Symlink
        );
        assert_eq!(
            parent.entry_metadata(ctx, Path::new("pipe"))?.file_type,
            FileType::Other
        );
        let file = parent.entry_metadata(ctx, Path::new("file"))?;
        assert_eq!(file.file_type, FileType::Regular);
        assert_eq!(file.links, 2);
        let opened =
            BoundedFile::open_at(ctx, &parent, Path::new("file"), ReadPolicy::private(10)?)?;
        assert_eq!(opened.metadata().links, 2);
        assert_eq!(opened.read_stable(ctx)?, b"hello");
        assert_eq!(
            parent
                .entry_metadata(ctx, Path::new("../file"))
                .unwrap_err()
                .kind,
            Kind::InvalidPath
        );
        Ok(())
    })
    .await;
}
#[tokio::test]
async fn root_replacement_rejects_names_and_metadata_from_a_stale_parent() {
    let f = Fixture::new();
    fs::DirBuilder::new()
        .mode(0o700)
        .create(f.0.join("project"))
        .unwrap();
    fs::write(f.0.join("project/owned"), b"old").unwrap();
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &f.0.join("project"))?;
        fs::rename(f.0.join("project"), f.0.join("old")).unwrap();
        fs::DirBuilder::new()
            .mode(0o700)
            .create(f.0.join("project"))
            .unwrap();
        fs::write(f.0.join("project/other"), b"new").unwrap();
        assert_eq!(
            parent.names(ctx, 10, 1024, cutoff()).err().unwrap().kind,
            Kind::ParentChanged
        );
        assert_eq!(
            parent
                .entry_metadata(ctx, Path::new("owned"))
                .unwrap_err()
                .kind,
            Kind::ParentChanged
        );
        Ok(())
    })
    .await;
}
