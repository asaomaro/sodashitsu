#![cfg(all(feature = "io", target_os = "linux"))]
mod common;
use common::{Temp, run};
use sodashitsu_persist::{
    Kind, TargetEffect,
    atomic::PreparedWrite,
    file::{BoundedFile, ParentDir, ReadPolicy},
};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
};

#[tokio::test]
async fn prepared_artifacts_are_private_and_do_not_consume_the_registration_commit() {
    let temp = Temp::new();
    let root = temp.0.clone();
    run(move |ctx| {
        let dir = ParentDir::open(ctx, &root)?;
        for (name, executable, mode) in [("asset", false, 0o600), ("native", true, 0o700)] {
            let meta = dir.create_artifact_file(ctx, Path::new(name), b"payload", executable)?;
            assert_eq!(meta.mode, mode);
            assert_eq!(
                BoundedFile::open_at(ctx, &dir, Path::new(name), ReadPolicy::private(7)?)?
                    .read_stable(ctx)?,
                b"payload"
            );
        }
        let report = PreparedWrite::prepare(ctx, &dir, Path::new("registration"), b"current")?
            .commit(ctx, None)?;
        assert!(report.replaced);
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(fs::read(temp.0.join("registration")).unwrap(), b"current");
}
#[tokio::test]
async fn artifacts_never_overwrite_existing_files_links_or_special_entries() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("file"), b"original").unwrap();
    symlink("file", root.join("link")).unwrap();
    fs::create_dir(root.join("directory")).unwrap();
    nix::unistd::mkfifo(
        &root.join("fifo"),
        nix::sys::stat::Mode::S_IRUSR | nix::sys::stat::Mode::S_IWUSR,
    )
    .unwrap();
    run(move |ctx| {
        let dir = ParentDir::open(ctx, &root)?;
        for name in ["file", "link", "directory", "fifo"] {
            let error = dir
                .create_artifact_file(ctx, Path::new(name), b"new", false)
                .unwrap_err();
            assert_eq!(error.effect, TargetEffect::None);
        }
        for name in ["../escape", "/absolute", "file/", "file/.", ".", ""] {
            assert_eq!(
                dir.create_artifact_file(ctx, Path::new(name), b"new", false)
                    .unwrap_err()
                    .kind,
                Kind::InvalidPath
            );
        }
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(fs::read(temp.0.join("file")).unwrap(), b"original");
    assert!(
        fs::symlink_metadata(temp.0.join("link"))
            .unwrap()
            .is_symlink()
    );
}
#[tokio::test]
async fn artifact_size_and_directory_privacy_are_enforced_before_creating_a_file() {
    let temp = Temp::new();
    let root = temp.0.clone();
    run(move |ctx| {
        let dir = ParentDir::open(ctx, &root)?;
        let bytes = vec![0; 8 * 1024 * 1024];
        assert_eq!(
            dir.create_artifact_file(ctx, Path::new("exact"), &bytes, false)?
                .len,
            bytes.len() as u64
        );
        let bytes = vec![0; 8 * 1024 * 1024 + 1];
        assert_eq!(
            dir.create_artifact_file(ctx, Path::new("over"), &bytes, false)
                .unwrap_err()
                .kind,
            Kind::TooLarge
        );
        assert!(!root.join("over").exists());
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            dir.create_artifact_file(ctx, Path::new("public"), b"", false)
                .unwrap_err()
                .kind,
            Kind::Permissions
        );
        assert!(!root.join("public").exists());
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn bounded_directory_names_are_complete_independent_and_do_not_follow_entries() {
    let temp = Temp::new();
    let root = temp.0.clone();
    for i in 0..1024 {
        fs::write(root.join(format!("file{i:04}")), b"").unwrap();
    }
    run(move |ctx| {
        let dir = ParentDir::open(ctx, &root)?;
        let names = dir.entry_names(ctx, 1024)?;
        assert_eq!(names.len(), 1024);
        assert_eq!(dir.entry_names(ctx, 1024)?, names);
        assert_eq!(dir.entry_names(ctx, 1023).unwrap_err().kind, Kind::TooLarge);
        for limit in [0, 1025, usize::MAX] {
            assert_eq!(
                dir.entry_names(ctx, limit).unwrap_err().kind,
                Kind::InvalidLimit
            );
        }
        symlink("/unreadable/no-follow", root.join("extra-link")).unwrap();
        assert_eq!(dir.entry_names(ctx, 1024).unwrap_err().kind, Kind::TooLarge);
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn literal_listing_includes_special_and_non_utf8_names_without_opening_them() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let temp = Temp::new();
    let root = temp.0.clone();
    let raw = OsString::from_vec(vec![0xff, 0xfe]);
    fs::write(root.join(&raw), b"").unwrap();
    symlink("/does-not-exist/no-follow", root.join("link")).unwrap();
    nix::unistd::mkfifo(&root.join("fifo"), nix::sys::stat::Mode::S_IRUSR).unwrap();
    run(move |ctx| {
        let parent = ParentDir::open(ctx, &root)?;
        let mut expected = vec![raw, OsString::from("link"), OsString::from("fifo")];
        expected.sort();
        assert_eq!(parent.entry_names(ctx, 3)?, expected);
        Ok(())
    })
    .await
    .unwrap();
}
