//! Checked persistent deletion through a caller publication guard.
//! Same-UID processes remain trusted; Linux has no compare-and-unlink syscall.
use super::*;
impl ParentDir<'_> {
    pub fn delete_checked_with_publication(
        &self,
        context: &Context,
        name: &Path,
        expected: Metadata,
        expected_bytes: &[u8],
        publish: impl FnOnce(Box<dyn FnOnce() -> Result<()> + '_>) -> Result<()>,
    ) -> Result<()> {
        check_context(self.context, context)?;
        basename(name)?;
        #[cfg(unix)]
        {
            context.commit(|| {
                self.verify_current(context)?;
                let file = BoundedFile::open_at(
                    context,
                    self,
                    name,
                    ReadPolicy::private(expected_bytes.len().max(1))?,
                )?;
                if file.metadata() != expected || file.read_stable(context)? != expected_bytes {
                    return Err(error(Kind::IdentityChanged, Stage::Commit));
                }
                self.verify_current(context)?;
                if self.entry_metadata(context, name)? != expected {
                    return Err(error(Kind::IdentityChanged, Stage::Commit));
                }
                let mut removed = false;
                publish(Box::new(|| {
                    context.set_effect(crate::TargetEffect::Unknown);
                    nix::unistd::unlinkat(
                        &self.file,
                        name,
                        nix::unistd::UnlinkatFlags::NoRemoveDir,
                    )
                    .map_err(|e| io(e.into(), Stage::Commit))?;
                    context.set_effect(crate::TargetEffect::Replaced);
                    removed = true;
                    Ok(())
                }))?;
                if !removed {
                    return Err(error(Kind::ConditionChanged, Stage::Commit));
                }
                Ok(())
            })
        }
        #[cfg(target_os = "windows")]
        {
            context.commit(|| {
                self.verify_current(context)?;
                let file = BoundedFile::open_at(
                    context,
                    self,
                    name,
                    ReadPolicy::private(expected_bytes.len().max(1))?,
                )?;
                if file.metadata() != expected || file.read_stable(context)? != expected_bytes {
                    return Err(error(Kind::IdentityChanged, Stage::Commit));
                }
                self.verify_current(context)?;
                if self.entry_metadata(context, name)? != expected {
                    return Err(error(Kind::IdentityChanged, Stage::Commit));
                }
                let target = self.path().join(name);
                let mut removed = false;
                publish(Box::new(|| {
                    context.set_effect(crate::TargetEffect::Unknown);
                    std::fs::remove_file(&target).map_err(|e| io(e, Stage::Commit))?;
                    context.set_effect(crate::TargetEffect::Replaced);
                    removed = true;
                    Ok(())
                }))?;
                if !removed {
                    return Err(error(Kind::ConditionChanged, Stage::Commit));
                }
                Ok(())
            })
        }
        #[cfg(not(any(unix, target_os = "windows")))]
        {
            let _ = (expected, expected_bytes, publish);
            Err(error(Kind::Unsupported, Stage::Commit))
        }
    }
}
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::operation::{OperationPool, Outcome};
    use std::{
        os::unix::fs::{DirBuilderExt, PermissionsExt},
        time::Duration,
    };
    #[tokio::test]
    async fn checked_delete_tracks_effect_and_honors_publication_rejection() {
        let dir = std::env::temp_dir()
            .join(crate::atomic::random_name("soda-statusline-delete-").unwrap());
        std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, b"original").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        for allow in [false, true] {
            let dir = dir.clone();
            let operation = OperationPool::new()
                .start(Duration::from_secs(5), move |ctx| {
                    let parent = ParentDir::open(ctx, &dir)?;
                    let name = Path::new("settings.json");
                    let metadata = parent.entry_metadata(ctx, name)?;
                    parent.delete_checked_with_publication(
                        ctx,
                        name,
                        metadata,
                        b"original",
                        |effect| {
                            if allow {
                                effect()
                            } else {
                                Err(error(Kind::ConditionChanged, Stage::Commit))
                            }
                        },
                    )
                })
                .unwrap();
            let cancellation = operation.cancellation();
            let result = operation.wait().await;
            let settled = cancellation.settled().await;
            if allow {
                assert!(matches!(result, Outcome::Finished(Ok(()))));
                assert_eq!(settled.effect, crate::TargetEffect::Replaced);
                assert!(!path.exists());
            } else {
                assert!(matches!(result, Outcome::Finished(Err(_))));
                assert_eq!(settled.effect, crate::TargetEffect::None);
                assert_eq!(std::fs::read(&path).unwrap(), b"original");
            }
        }
        std::fs::remove_dir(dir).unwrap();
    }
}
