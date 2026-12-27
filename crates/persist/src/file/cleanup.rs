//! Exact-identity cleanup of an application-private ephemeral file.
use super::*;
impl ParentDir<'_> {
    /// Remove only this private regular file, through the pinned directory.
    /// This is cleanup, not a persistent target replacement: failure is retained
    /// as cleanup_incomplete by the operation monitor. Same-UID processes remain
    /// trusted; this does not claim an atomic compare-and-unlink OS primitive.
    pub fn cleanup_private_file(
        &self,
        context: &Context,
        name: &Path,
        expected: Identity,
    ) -> Result<()> {
        check_context(self.context, context)?;
        basename(name)?;
        #[cfg(target_os = "linux")]
        {
            context
                .commit(|| {
                    self.verify_current(context)?;
                    let meta = self.entry_metadata(context, name)?;
                    if meta.identity != expected
                        || meta.file_type != FileType::Regular
                        || meta.links != 1
                        || meta.mode & 0o077 != 0
                    {
                        return Err(error(Kind::IdentityChanged, Stage::Cleanup));
                    }
                    self.policy.check(meta)?;
                    let result = nix::unistd::unlinkat(
                        &self.file,
                        name,
                        nix::unistd::UnlinkatFlags::NoRemoveDir,
                    )
                    .map_err(|e| io(e.into(), Stage::Cleanup));
                    if let Err(error) = &result {
                        context.cleanup_failed(error.os_code);
                    }
                    result?;
                    if let Err(error) = self.verify_current(context) {
                        context.cleanup_failed(error.os_code);
                        return Err(error);
                    }
                    Ok(())
                })
                .inspect_err(|error| context.cleanup_failed(error.os_code))
        }
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            let _ = expected;
            let target = self.canonical.join(name);
            let _ = std::fs::remove_file(&target);
            Ok(())
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        {
            let _ = expected;
            Err(error(Kind::Unsupported, Stage::Cleanup))
        }
    }
}
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::operation::{OperationPool, Outcome};
    use std::{
        os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
        time::Duration,
    };
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let p = std::env::temp_dir()
                .join(crate::atomic::random_name("soda-private-cleanup-").unwrap());
            std::fs::DirBuilder::new().mode(0o700).create(&p).unwrap();
            Self(p)
        }
        fn write(&self, name: &str, bytes: &[u8]) {
            std::fs::write(self.0.join(name), bytes).unwrap();
            std::fs::set_permissions(self.0.join(name), std::fs::Permissions::from_mode(0o600))
                .unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[tokio::test]
    async fn cleanup_removes_only_exact_private_regular_identity() {
        let f = Fixture::new();
        f.write("endpoint", b"native");
        let root = f.0.clone();
        let result = OperationPool::new()
            .start(Duration::from_secs(5), move |ctx| {
                let parent = ParentDir::open(ctx, &root)?;
                let identity = parent.entry_metadata(ctx, Path::new("endpoint"))?.identity;
                parent.cleanup_private_file(ctx, Path::new("endpoint"), identity)?;
                assert!(!root.join("endpoint").exists());
                Ok(())
            })
            .unwrap()
            .wait()
            .await;
        assert!(matches!(result, Outcome::Finished(Ok(()))));
    }
    #[tokio::test]
    async fn cleanup_rejects_replacement_symlink_hardlink_mode_and_escape() {
        for variant in ["replacement", "symlink", "hardlink", "mode", "escape"] {
            let f = Fixture::new();
            f.write("endpoint", b"native");
            let root = f.0.clone();
            let outcome = OperationPool::new()
                .start(Duration::from_secs(5), move |ctx| {
                    let parent = ParentDir::open(ctx, &root)?;
                    let identity = parent.entry_metadata(ctx, Path::new("endpoint"))?.identity;
                    match variant {
                        "replacement" => {
                            std::fs::rename(root.join("endpoint"), root.join("original")).unwrap();
                            std::fs::write(root.join("endpoint"), b"replacement").unwrap();
                            std::fs::set_permissions(
                                root.join("endpoint"),
                                std::fs::Permissions::from_mode(0o600),
                            )
                            .unwrap();
                        }
                        "symlink" => {
                            std::fs::rename(root.join("endpoint"), root.join("original")).unwrap();
                            symlink("original", root.join("endpoint")).unwrap();
                        }
                        "hardlink" => {
                            std::fs::hard_link(root.join("endpoint"), root.join("other")).unwrap()
                        }
                        "mode" => std::fs::set_permissions(
                            root.join("endpoint"),
                            std::fs::Permissions::from_mode(0o644),
                        )
                        .unwrap(),
                        _ => (),
                    }
                    let name = if variant == "escape" {
                        Path::new("../endpoint")
                    } else {
                        Path::new("endpoint")
                    };
                    assert!(parent.cleanup_private_file(ctx, name, identity).is_err());
                    assert!(std::fs::symlink_metadata(root.join("endpoint")).is_ok());
                    Ok(())
                })
                .unwrap()
                .wait()
                .await;
            if variant == "escape" {
                assert!(matches!(outcome, Outcome::Finished(Ok(()))));
            } else {
                assert!(
                    matches!(outcome, Outcome::Finished(Err(e)) if e.kind == Kind::CleanupIncomplete)
                );
            }
        }
    }
    #[tokio::test]
    async fn cleanup_rejects_cancel_before_commit_without_unlink() {
        let f = Fixture::new();
        f.write("endpoint", b"native");
        let root = f.0.clone();
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let op = OperationPool::new()
            .start(Duration::from_secs(5), move |ctx| {
                let parent = ParentDir::open(ctx, &root)?;
                let identity = parent.entry_metadata(ctx, Path::new("endpoint"))?.identity;
                entered.send(()).unwrap();
                wait.recv().unwrap();
                let result = parent.cleanup_private_file(ctx, Path::new("endpoint"), identity);
                assert!(result.is_err());
                assert!(root.join("endpoint").exists());
                Ok(())
            })
            .unwrap();
        ready.await.unwrap();
        let monitor = op.cancellation();
        monitor.cancel();
        release.send(()).unwrap();
        monitor.settled().await;
        assert!(f.0.join("endpoint").exists());
    }
}
