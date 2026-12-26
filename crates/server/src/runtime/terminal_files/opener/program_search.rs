//! Bounded lookup of the fixed desktop opener; None means lookup was incomplete.
use std::{ffi::OsString, path::PathBuf, time::Instant};

pub(super) fn search(
    desktop: bool,
    path: Option<OsString>,
    cwd: Option<PathBuf>,
    deadline: Instant,
) -> Option<Option<PathBuf>> {
    if Instant::now() >= deadline {
        return None;
    }
    #[cfg(windows)]
    {
        let _ = (desktop, path, cwd);
        let win_dir = std::env::var_os("WINDIR")
            .or_else(|| std::env::var_os("SystemRoot"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let explorer = win_dir.join("explorer.exe");
        return Some(explorer.is_file().then_some(explorer));
    }
    #[cfg(not(windows))]
    {
        if !desktop {
            return Some(None);
        }
        let Some(path) = path else {
            return Some(None);
        };
        if path.len() > 32 * 1024 {
            return None;
        }
        let mut dirs = std::env::split_paths(&path);
        for _ in 0..128 {
            let Some(dir) = dirs.next() else {
                return Some(None);
            };
            if Instant::now() >= deadline {
                return None;
            }
            let dir = if dir.is_absolute() {
                dir
            } else {
                cwd.as_ref()?.join(dir)
            };
            #[cfg(target_os = "macos")]
            let candidate = dir.join("open");
            #[cfg(not(target_os = "macos"))]
            let candidate = dir.join("xdg-open");
            if !std::fs::metadata(&candidate).is_ok_and(|m| m.is_file())
                || nix::unistd::faccessat(
                    nix::fcntl::AT_FDCWD,
                    &candidate,
                    nix::unistd::AccessFlags::X_OK,
                    nix::fcntl::AtFlags::AT_EACCESS,
                )
                .is_err()
            {
                continue;
            }
            let resolved = std::fs::canonicalize(candidate).ok()?;
            return (Instant::now() < deadline).then_some(Some(resolved));
        }
        if Instant::now() >= deadline || dirs.next().is_some() {
            None
        } else {
            Some(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::PermissionsExt, time::Duration};
    #[test]
    fn incomplete_path_search_is_unknown_instead_of_opener_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("xdg-open");
        std::fs::write(&bin, b"fixture").unwrap();
        std::fs::set_permissions(bin, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut dirs = vec![dir.path().join("missing"); 128];
        dirs.push(dir.path().to_owned());
        let many = std::env::join_paths(dirs).unwrap();
        assert_eq!(
            search(
                true,
                Some(many),
                None,
                Instant::now() + Duration::from_secs(5)
            ),
            None
        );
    }
    #[test]
    fn complete_search_distinguishes_found_from_absent_and_headless() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("xdg-open");
        std::fs::write(&bin, b"fixture").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o700)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(
            search(true, Some(path.clone()), None, deadline),
            Some(Some(std::fs::canonicalize(&bin).unwrap()))
        );
        assert_eq!(search(false, Some(path), None, deadline), Some(None));
        let empty = std::env::join_paths([dir.path().join("missing")]).unwrap();
        assert_eq!(search(true, Some(empty), None, deadline), Some(None));
    }
    #[test]
    fn oversized_path_search_is_unknown_instead_of_opener_unavailable() {
        let long = OsString::from("x".repeat(32 * 1024 + 1));
        assert_eq!(
            search(
                true,
                Some(long),
                None,
                Instant::now() + Duration::from_secs(5)
            ),
            None
        );
    }
}
