//! Resolving terminal names is bounded work, not a grant to open them.
use sha2::{Digest, Sha256};
use sodashitsu_protocol::terminal_files::{Candidate, CandidateKind, ResolveResult};
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub(in crate::runtime) struct Resolved {
    pub logical: PathBuf,
    pub canonical: PathBuf,
    pub revision: String,
    pub size: u64,
    pub file: bool,
    pub stamp: Option<sodashitsu_artifacts::Stamp>,
    pub ctime: (i64, i64),
    pub mode: u32,
}
impl Resolved {
    pub fn response(&self) -> ResolveResult {
        let path = self.logical.to_string_lossy().into_owned();
        if self.file {
            ResolveResult::File {
                path,
                revision: self.revision.clone(),
                size: self.size,
            }
        } else {
            ResolveResult::Directory {
                path,
                revision: self.revision.clone(),
            }
        }
    }
}
fn safe(s: &str) -> bool {
    !s.is_empty() && s.len() <= 4096 && !s.chars().any(char::is_control)
}
fn uri(value: &str, hostname: &str) -> Option<String> {
    if value.len() > 16 * 1024
        || value.contains(['\\', '?', '#'])
        || value.chars().any(char::is_control)
    {
        return None;
    }
    let (scheme, rest) = value.split_once(':')?;
    if !scheme.eq_ignore_ascii_case("file") || !rest.starts_with('/') {
        return None;
    }
    if let Some(authority) = rest.strip_prefix("//") {
        let authority = authority.split('/').next()?;
        if authority.contains(['@', ':']) {
            return None;
        }
    }
    let parsed = url::Url::parse(value).ok()?;
    if parsed.scheme() != "file"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return None;
    }
    let host = parsed.host_str().unwrap_or("");
    if !(host.is_empty()
        || host.eq_ignore_ascii_case("localhost")
        || host.eq_ignore_ascii_case(hostname))
    {
        return None;
    }
    let mut out = Vec::with_capacity(parsed.path().len());
    let mut bytes = parsed.path().bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let a = (bytes.next()? as char).to_digit(16)?;
            let b = (bytes.next()? as char).to_digit(16)?;
            out.push((a * 16 + b) as u8);
        } else {
            out.push(b);
        }
    }
    #[allow(unused_mut)]
    let mut path = String::from_utf8(out).ok()?;
    if path.starts_with("//") || path.starts_with("/\\") {
        return None;
    }
    #[cfg(windows)]
    {
        let b = path.as_bytes();
        if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
            path.remove(0);
        }
    }
    safe(&path).then_some(path)
}
fn logical(
    candidate: &Candidate,
    cwd: Option<&Path>,
    home: Option<&Path>,
    hostname: &str,
) -> Option<PathBuf> {
    let value = match candidate.kind {
        CandidateKind::Path => candidate.value.clone(),
        CandidateKind::FileUri => uri(&candidate.value, hostname)?,
    };
    if !safe(&value) || value.starts_with("//") || value.starts_with("\\\\") {
        return None;
    }
    let path = if let Some(rest) = value.strip_prefix("~/") {
        home?.join(rest)
    } else if value.starts_with('~') {
        return None;
    } else if Path::new(&value).is_absolute() {
        PathBuf::from(&value)
    } else {
        cwd?.join(&value)
    };
    if path.components().count() > 128 || path.to_str()?.len() > 4096 {
        return None;
    }
    Some(path)
}
fn inspect(path: PathBuf, deadline: std::time::Instant) -> Result<Resolved, &'static str> {
    let canonical = fs::canonicalize(&path).map_err(|_| "not_found")?;
    let text = canonical
        .to_str()
        .filter(|s| safe(s))
        .ok_or("unavailable")?;
    if canonical.components().count() > 128 {
        return Err("size_limit");
    }
    let metadata = fs::metadata(&canonical).map_err(|_| "not_found")?;
    let file = metadata.is_file();
    if !file && !metadata.is_dir() {
        return Err("unsupported_kind");
    }
    #[cfg(unix)]
    {
        let access = if file {
            nix::unistd::AccessFlags::R_OK
        } else {
            nix::unistd::AccessFlags::R_OK | nix::unistd::AccessFlags::X_OK
        };
        if nix::unistd::faccessat(
            nix::fcntl::AT_FDCWD,
            &canonical,
            access,
            nix::fcntl::AtFlags::AT_EACCESS,
        )
        .is_err()
        {
            return Err("unavailable");
        }
    }
    #[cfg(unix)]
    let (dev, ino, mtime, mtime_nsec, ctime, mode) = (
        metadata.dev(),
        metadata.ino(),
        metadata.mtime(),
        metadata.mtime_nsec(),
        (metadata.ctime(), metadata.ctime_nsec()),
        metadata.mode(),
    );
    #[cfg(not(unix))]
    let (dev, ino, mtime, mtime_nsec, ctime, mode) = {
        let dur = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .unwrap_or_default();
        let secs = dur.as_secs() as i64;
        let nanos = dur.subsec_nanos() as i64;
        (0u64, 0u64, secs, nanos, (secs, nanos), 0o644u32)
    };
    let stamp = if file && metadata.len() <= 256 * 1024 * 1024 {
        Some(
            sodashitsu_artifacts::Stamp::new(
                metadata.len(),
                dev,
                ino,
                mtime,
                u32::try_from(mtime_nsec).map_err(|_| "unavailable")?,
            )
            .map_err(|_| "unavailable")?,
        )
    } else {
        None
    };
    if std::time::Instant::now() >= deadline {
        return Err("timeout");
    }
    let mut hash = Sha256::new();
    hash.update((text.len() as u64).to_be_bytes());
    hash.update(text.as_bytes());
    hash.update([u8::from(file)]);
    for n in [
        dev,
        ino,
        metadata.len(),
        mtime as u64,
        mtime_nsec as u64,
        ctime.0 as u64,
        ctime.1 as u64,
    ] {
        hash.update(n.to_be_bytes());
    }
    Ok(Resolved {
        logical: path,
        canonical,
        revision: hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
        size: metadata.len(),
        file,
        stamp,
        ctime,
        mode,
    })
}
pub(super) fn resolve(
    candidate: &Candidate,
    cwd: Option<&Path>,
    home: Option<&Path>,
    hostname: &str,
    deadline: std::time::Instant,
) -> Result<Resolved, &'static str> {
    let path = logical(candidate, cwd, home, hostname).ok_or("unavailable")?;
    match inspect(path, deadline) {
        Err("not_found")
            if matches!(candidate.kind, CandidateKind::Path)
                && (candidate.value.starts_with("a/") || candidate.value.starts_with("b/")) =>
        {
            let alternative = Candidate {
                kind: CandidateKind::Path,
                value: candidate.value[2..].to_owned(),
            };
            inspect(
                logical(&alternative, cwd, home, hostname).ok_or("unavailable")?,
                deadline,
            )
        }
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};
    fn candidate(kind: CandidateKind, value: &str) -> Candidate {
        Candidate {
            kind,
            value: value.into(),
        }
    }
    fn get(c: &Candidate, cwd: Option<&Path>) -> Result<Resolved, &'static str> {
        resolve(
            c,
            cwd,
            cwd,
            "testhost",
            Instant::now() + Duration::from_secs(5),
        )
    }
    #[test]
    fn directory_requires_read_and_search_permission() {
        let parent = tempfile::tempdir().unwrap();
        let path = parent.path().join("directory");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("child"), b"data").unwrap();
        let name = path.to_str().unwrap();
        for (mode, ordinary_expected) in [
            (0o000, false),
            (0o400, false),
            (0o100, false),
            (0o500, true),
        ] {
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            let expected = fs::read_dir(&path).is_ok() && fs::metadata(path.join("child")).is_ok();
            if !nix::unistd::Uid::effective().is_root() {
                assert_eq!(expected, ordinary_expected, "mode {mode:o}");
            }
            for kind in [CandidateKind::Path, CandidateKind::FileUri] {
                let value = if matches!(kind, CandidateKind::FileUri) {
                    format!("file:{name}")
                } else {
                    name.to_owned()
                };
                assert_eq!(
                    get(&candidate(kind, &value), None).is_ok(),
                    expected,
                    "mode {mode:o}"
                );
            }
        }
    }
    #[test]
    fn executable_file_still_requires_only_read_permission() {
        let parent = tempfile::tempdir().unwrap();
        let path = parent.path().join("file");
        fs::write(&path, b"data").unwrap();
        for (mode, ordinary_expected) in
            [(0o000, false), (0o100, false), (0o400, true), (0o500, true)]
        {
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            let expected = fs::File::open(&path).is_ok();
            if !nix::unistd::Uid::effective().is_root() {
                assert_eq!(expected, ordinary_expected, "mode {mode:o}");
            }
            assert_eq!(
                get(
                    &candidate(CandidateKind::Path, path.to_str().unwrap()),
                    None
                )
                .is_ok(),
                expected,
                "mode {mode:o}"
            );
        }
    }
    #[test]
    fn cwd_diff_fallback_and_absolute_paths() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), b"hello").unwrap();
        let result = get(&candidate(CandidateKind::Path, "a/a.txt"), Some(dir.path())).unwrap();
        assert_eq!(result.logical, dir.path().join("a.txt"));
        assert_eq!(result.size, 5);
        assert!(get(&candidate(CandidateKind::Path, "a.txt"), None).is_err());
        assert!(
            get(
                &candidate(
                    CandidateKind::Path,
                    dir.path().join("a.txt").to_str().unwrap()
                ),
                None
            )
            .is_ok()
        );
    }
    #[test]
    fn file_uri_rejects_relative_name_even_when_normalization_finds_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ab");
        fs::write(&path, b"data").unwrap();
        let value = format!("file:{}", path.to_str().unwrap().strip_prefix('/').unwrap());
        assert!(get(&candidate(CandidateKind::FileUri, &value), None).is_err());
    }
    #[test]
    fn file_uri_rejects_raw_controls_before_url_normalization() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("ab"), b"data").unwrap();
        let value = format!("file:{}/a\tb", dir.path().to_str().unwrap());
        assert!(get(&candidate(CandidateKind::FileUri, &value), None).is_err());
    }
    #[test]
    fn file_uri_authority_escape_and_unc_are_checked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a b:c\\d");
        fs::write(&path, b"data").unwrap();
        let encoded = path
            .to_str()
            .unwrap()
            .replace(' ', "%20")
            .replace('\\', "%5C");
        for value in [
            format!("file:{encoded}"),
            format!("FILE://testhost{encoded}"),
            format!("file://localhost{encoded}"),
        ] {
            assert_eq!(
                get(&candidate(CandidateKind::FileUri, &value), None)
                    .unwrap()
                    .logical,
                path
            );
        }
        for value in [
            "file://evil/tmp/a",
            "file:///tmp/%ZZ",
            "file:///%2Fhost/path",
            "file:///tmp/a?x",
            "file:///tmp/\\bad",
            "file://@localhost/tmp/a",
            "file://localhost:/tmp/a",
        ] {
            assert!(
                get(&candidate(CandidateKind::FileUri, value), None).is_err(),
                "{value}"
            );
        }
    }
}
