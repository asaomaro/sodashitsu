use super::*;
use sodashitsu_persist::{
    TargetEffect,
    operation::{OperationPool, Outcome},
};
use std::{
    fs,
    os::unix::{
        ffi::OsStringExt,
        fs::{DirBuilderExt, PermissionsExt, symlink},
    },
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
static NEXT: AtomicU64 = AtomicU64::new(0);
pub(super) struct Temp(pub PathBuf);
impl Temp {
    pub(super) fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-workspace-fs-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
pub(super) async fn run<T: Send + 'static>(
    work: impl FnOnce(&Context) -> Result<T> + Send + 'static,
) -> (Result<T>, TargetEffect, bool) {
    let op = OperationPool::new()
        .start(Duration::from_secs(10), move |ctx| Ok(work(ctx)))
        .unwrap();
    let monitor = op.cancellation();
    let result = match op.wait().await {
        Outcome::Finished(Ok(result)) => result,
        Outcome::Finished(Err(error)) => Err(persistence(error)),
        other => panic!("unexpected owned outcome: {other:?}"),
    };
    let actual = monitor.settled().await;
    (result, actual.effect, actual.cleanup_incomplete)
}
pub(super) async fn ticket(root: PathBuf, file: &str) -> ReadTicket {
    let file = file.to_owned();
    run(move |ctx| {
        let p = project(ctx, &root)?;
        Ok(read(ctx, &p, &FilePath::parse(&file)?)?.ticket)
    })
    .await
    .0
    .unwrap()
}
fn cutoff() -> Instant {
    Instant::now() + Duration::from_secs(4)
}
#[tokio::test]
async fn stable_read_keeps_bom_crlf_empty_text_and_original_metadata() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o770)).unwrap();
    fs::create_dir(root.join("dir")).unwrap();
    let file = "dir/日本\".txt";
    let bytes = "\u{feff}first\r\n日本語";
    fs::write(root.join(file), bytes).unwrap();
    fs::write(root.join("empty"), b"").unwrap();
    run(move |ctx| {
        let p = project(ctx, &root)?;
        let result = read(ctx, &p, &FilePath::parse(file)?)?;
        assert_eq!(result.text.as_str(), bytes);
        assert_eq!(result.ticket.version(), &Version::of(bytes.as_bytes()));
        assert!(result.ticket.writable());
        assert_eq!(result.ticket.metadata().links, 1);
        assert_eq!(read(ctx, &p, &FilePath::parse("empty")?)?.text.as_str(), "");
        assert_eq!(
            fs::metadata(&root).unwrap().permissions().mode() & 0o777,
            0o770
        );
        Ok(())
    })
    .await
    .0
    .unwrap();
}
#[tokio::test]
async fn read_rejects_invalid_utf8_nul_excess_bytes_links_and_fifo() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("invalid"), [0xff]).unwrap();
    fs::write(root.join("nul"), b"a\0b").unwrap();
    fs::write(root.join("large"), vec![b'x'; limits::TEXT_BYTES + 1]).unwrap();
    fs::write(root.join("hard"), b"one").unwrap();
    fs::hard_link(root.join("hard"), root.join("second")).unwrap();
    symlink("large", root.join("link")).unwrap();
    nix_fifo(&root.join("fifo"));
    run(move |ctx| {
        let p = project(ctx, &root)?;
        for file in ["invalid", "nul", "large", "hard", "second", "link", "fifo"] {
            assert!(read(ctx, &p, &FilePath::parse(file)?).is_err(), "{file}");
        }
        Ok(())
    })
    .await
    .0
    .unwrap();
}
fn nix_fifo(path: &Path) {
    nix::unistd::mkfifo(path, nix::sys::stat::Mode::S_IRUSR).unwrap();
}
#[tokio::test]
async fn configured_git_root_and_relative_directory_links_are_rejected() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::create_dir(root.join(".git")).unwrap();
    fs::write(root.join(".git/config"), b"private").unwrap();
    symlink(".git", root.join("alias")).unwrap();
    fs::create_dir(root.join("real")).unwrap();
    fs::write(root.join("real/text"), b"real").unwrap();
    symlink("real", root.join("shortcut")).unwrap();
    run(move |ctx| {
        assert!(project(ctx, &root.join(".git")).is_err());
        assert!(project(ctx, &root.join("alias")).is_err());
        let p = project(ctx, &root)?;
        assert!(read(ctx, &p, &FilePath::parse("shortcut/text")?).is_err());
        Ok(())
    })
    .await
    .0
    .unwrap();
}
#[tokio::test]
async fn root_replacement_invalidates_read_list_and_search() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::create_dir(root.join("project")).unwrap();
    fs::write(root.join("project/file"), b"before").unwrap();
    run(move |ctx| {
        let p = project(ctx, &root.join("project"))?;
        fs::rename(root.join("project"), root.join("old")).unwrap();
        fs::create_dir(root.join("project")).unwrap();
        fs::write(root.join("project/file"), b"other").unwrap();
        assert!(matches!(
            read(ctx, &p, &FilePath::parse("file")?),
            Err(Error::Changed)
        ));
        assert!(matches!(
            list(ctx, &p, &RelativePath::parse("")?, cutoff()),
            Err(Error::Changed)
        ));
        assert!(matches!(
            search(
                ctx,
                &p,
                &RelativePath::parse("")?,
                &Query::parse("file")?,
                SearchMode::Name,
                true,
                cutoff()
            ),
            Err(Error::Changed)
        ));
        Ok(())
    })
    .await
    .0
    .unwrap();
}
#[tokio::test]
async fn listing_reports_skips_and_orders_native_literal_entries() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::create_dir(root.join("dir")).unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    fs::create_dir(root.join(".soda-tmp-other")).unwrap();
    fs::write(root.join("b"), b"b").unwrap();
    fs::write(root.join("a"), b"a").unwrap();
    fs::write(root.join(std::ffi::OsString::from_vec(vec![0xff])), b"x").unwrap();
    symlink("a", root.join("link")).unwrap();
    nix_fifo(&root.join("fifo"));
    run(move |ctx| {
        let p = project(ctx, &root)?;
        let result = list(ctx, &p, &RelativePath::parse("")?, cutoff())?;
        assert_eq!(
            result
                .entries()
                .iter()
                .map(|e| e.name().as_str())
                .collect::<Vec<_>>(),
            ["dir", "a", "b"]
        );
        assert_eq!(*result.skipped(), 5);
        assert!(!result.limited());
        Ok(())
    })
    .await
    .0
    .unwrap();
}
#[tokio::test]
async fn elapsed_soft_cutoff_returns_verified_partial_results() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("file"), b"hit").unwrap();
    run(move |ctx| {
        let p = project(ctx, &root)?;
        let elapsed = Instant::now() - Duration::from_secs(1);
        let result = list(ctx, &p, &RelativePath::parse("")?, elapsed)?;
        assert!(*result.limited());
        assert!(result.entries().is_empty());
        let result = search(
            ctx,
            &p,
            &RelativePath::parse("")?,
            &Query::parse("hit")?,
            SearchMode::Text,
            false,
            elapsed,
        )?;
        assert!(*result.limited());
        assert!(result.matches().is_empty());
        Ok(())
    })
    .await
    .0
    .unwrap();
}
#[tokio::test]
async fn literal_name_and_text_search_obey_case_line_and_utf8_snippet() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::create_dir(root.join("docs")).unwrap();
    fs::write(
        root.join("docs/ReadMe.TXT"),
        format!("first\n{}", "日本".repeat(300)),
    )
    .unwrap();
    run(move |ctx| {
        let p = project(ctx, &root)?;
        let empty = RelativePath::parse("")?;
        let found = search(
            ctx,
            &p,
            &empty,
            &Query::parse("readme")?,
            SearchMode::Name,
            false,
            cutoff(),
        )?;
        assert_eq!(found.matches().len(), 1);
        assert_eq!(found.matches()[0].path().as_str(), "docs/ReadMe.TXT");
        assert_eq!(*found.matches()[0].line(), None);
        let absent = search(
            ctx,
            &p,
            &empty,
            &Query::parse("readme")?,
            SearchMode::Name,
            true,
            cutoff(),
        )?;
        assert!(absent.matches().is_empty());
        let text = search(
            ctx,
            &p,
            &empty,
            &Query::parse("日本")?,
            SearchMode::Text,
            true,
            cutoff(),
        )?;
        assert_eq!(text.matches().len(), 1);
        assert_eq!(*text.matches()[0].line(), Some(2));
        let snippet = text.matches()[0].snippet().as_ref().unwrap().as_str();
        assert_eq!(snippet.len(), 498);
        assert!(snippet.is_char_boundary(snippet.len()));
        Ok(())
    })
    .await
    .0
    .unwrap();
}
#[tokio::test]
async fn text_search_skips_binary_large_dependency_and_management_entries() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("yes"), b"hit").unwrap();
    fs::write(root.join("binary"), [0xff]).unwrap();
    fs::write(root.join("nul"), b"hit\0").unwrap();
    fs::write(root.join("large"), vec![b'x'; limits::TEXT_BYTES + 1]).unwrap();
    for name in ["node_modules", ".git"] {
        fs::create_dir(root.join(name)).unwrap();
        fs::write(root.join(name).join("hidden"), b"hit").unwrap();
    }
    symlink("yes", root.join("link")).unwrap();
    run(move |ctx| {
        let p = project(ctx, &root)?;
        let found = search(
            ctx,
            &p,
            &RelativePath::parse("")?,
            &Query::parse("hit")?,
            SearchMode::Text,
            true,
            cutoff(),
        )?;
        assert_eq!(found.matches().len(), 1);
        assert_eq!(found.matches()[0].path().as_str(), "yes");
        assert_eq!(*found.skipped(), 6);
        Ok(())
    })
    .await
    .0
    .unwrap();
}
#[tokio::test]
async fn search_result_and_depth_limits_are_explicit() {
    let temp = Temp::new();
    let root = temp.0.clone();
    fs::write(root.join("hits"), "hit\n".repeat(150)).unwrap();
    let mut deep = root.clone();
    for _ in 0..25 {
        deep = deep.join("d");
        fs::create_dir(&deep).unwrap();
    }
    fs::write(deep.join("needle"), b"x").unwrap();
    run(move |ctx| {
        let p = project(ctx, &root)?;
        let empty = RelativePath::parse("")?;
        let text = search(
            ctx,
            &p,
            &empty,
            &Query::parse("hit")?,
            SearchMode::Text,
            true,
            cutoff(),
        )?;
        assert_eq!(text.matches().len(), 100);
        assert!(*text.limited());
        let name = search(
            ctx,
            &p,
            &empty,
            &Query::parse("needle")?,
            SearchMode::Name,
            true,
            cutoff(),
        )?;
        assert!(name.matches().is_empty());
        assert!(*name.limited());
        Ok(())
    })
    .await
    .0
    .unwrap();
}

#[tokio::test]
async fn metadata_scan_stops_at_soft_cutoff_before_spending_verification_budget() {
    let temp = Temp::new();
    let root = temp.0.clone();
    for name in ["a", "b", "c"] {
        fs::write(root.join(name), b"text").unwrap();
    }
    run(move |ctx| {
        let p = project(ctx, &root)?;
        let start = Instant::now();
        let cutoff = start + Duration::from_secs(3600);
        let mut calls = 0;
        let result = list_with_clock(ctx, &p, &RelativePath::parse("")?, cutoff, || {
            calls += 1;
            if calls == 1 { start } else { cutoff }
        })?;
        assert_eq!(result.entries().len(), 1);
        assert!(*result.limited());
        assert_eq!(calls, 2);
        Ok(())
    })
    .await
    .0
    .unwrap();
}

#[tokio::test]
async fn scoped_read_distinguishes_an_already_pinned_root_replacement_from_a_missing_file() {
    let temp = Temp::new();
    let root = temp.0.join("project");
    let original = temp.0.join("original");
    fs::create_dir_all(root.join("dir")).unwrap();
    fs::write(root.join("dir/file"), "original").unwrap();
    run(move |ctx| {
        let expected = project_instance(ctx, &root)?;
        let pinned = open_project(ctx, &root)?;
        fs::rename(&root, &original).unwrap();
        fs::create_dir_all(root.join("dir")).unwrap();
        fs::write(root.join("dir/file"), "replacement").unwrap();
        let result = read_from_scoped_root(
            ctx,
            &root,
            &expected,
            pinned,
            &FilePath::parse("dir/file")?,
            4096,
        );
        fs::rename(&root, root.with_extension("replacement")).unwrap();
        fs::rename(original, &root).unwrap();
        assert_eq!(result.unwrap_err(), Error::Stale);
        assert_eq!(
            read_scoped_bounded(
                ctx,
                &root,
                &expected,
                &FilePath::parse("dir/missing")?,
                4096
            )
            .unwrap_err(),
            Error::NotFound,
        );
        Ok(())
    })
    .await
    .0
    .unwrap();
}

#[tokio::test]
async fn lower_directory_checks_keep_root_invalidation_without_marking_a_missing_child() {
    let temp = Temp::new();
    let root = temp.0.join("project");
    let former = temp.0.join("former");
    fs::create_dir_all(root.join("dir")).unwrap();
    fs::write(root.join("file"), "contents").unwrap();
    run(move |ctx| {
        for operation in ["handle", "child", "entry"] {
            let invalidated = AtomicBool::new(false);
            let pinned = open_project(ctx, &root)?.observe_invalidation(&invalidated);
            assert!(ParentDir::open_child(ctx, &pinned, Path::new("missing")).is_err());
            assert!(!invalidated.load(Ordering::Relaxed));
            fs::rename(&root, &former).unwrap();
            fs::create_dir(&root).unwrap();
            let failed = match operation {
                "handle" => pinned.stable_handle(ctx).is_err(),
                "child" => ParentDir::open_child(ctx, &pinned, Path::new("dir")).is_err(),
                "entry" => pinned.entry_metadata(ctx, Path::new("file")).is_err(),
                _ => unreachable!(),
            };
            fs::remove_dir(&root).unwrap();
            fs::rename(&former, &root).unwrap();
            pinned.verify_current(ctx).map_err(persistence)?;
            assert!(failed && invalidated.load(Ordering::Relaxed), "{operation}");
        }
        Ok(())
    })
    .await
    .0
    .unwrap();
}

#[tokio::test]
async fn scoped_list_uses_the_existing_order_and_entry_rules_for_the_expected_root() {
    let temp = Temp::new();
    let root = temp.0.join("project");
    let previous = temp.0.join("previous");
    fs::create_dir_all(root.join("docs/folder")).unwrap();
    fs::write(root.join("docs/日本語"), b"fixture").unwrap();
    symlink("日本語", root.join("docs/link")).unwrap();

    run(move |ctx| {
        let expected = project_instance(ctx, &root)?;
        let spec = project(ctx, &root)?;
        let directory = RelativePath::parse("docs")?;
        let result = list_scoped(ctx, &root, &expected, &directory, cutoff())?;
        assert_eq!(
            result.encode()?,
            list(ctx, &spec, &directory, cutoff())?.encode()?
        );
        assert_eq!(result.entries().len(), 2);
        assert_eq!(result.entries()[0].kind(), &EntryKind::Directory);
        assert_eq!(result.entries()[1].name().as_str(), "日本語");
        assert_eq!(*result.skipped(), 1);
        assert_eq!(
            list_scoped(
                ctx,
                &root,
                &expected,
                &RelativePath::parse("missing")?,
                cutoff()
            )
            .unwrap_err(),
            Error::NotFound
        );
        fs::rename(&root, &previous).unwrap();
        fs::create_dir_all(root.join("docs/folder")).unwrap();
        assert_eq!(
            list_scoped(ctx, &root, &expected, &directory, cutoff()).unwrap_err(),
            Error::Stale
        );
        Ok(())
    })
    .await
    .0
    .unwrap();
}

#[tokio::test]
async fn scoped_list_rejects_a_root_replacement_observed_during_enumeration() {
    let temp = Temp::new();
    let root = temp.0.join("project");
    let previous = temp.0.join("previous");
    let replacement = temp.0.join("replacement");
    fs::create_dir(&root).unwrap();
    for name in ["a", "b"] {
        fs::write(root.join(name), b"fixture").unwrap();
    }

    run(move |ctx| {
        let expected = project_instance(ctx, &root)?;
        let pinned = open_project(ctx, &root)?;
        let now = Instant::now();
        let mut entries = 0;
        let result = list_from_scoped_root(
            ctx,
            pinned,
            &expected,
            &RelativePath::parse("")?,
            cutoff(),
            || {
                entries += 1;
                match entries {
                    1 => {
                        fs::rename(&root, &previous).unwrap();
                        fs::create_dir(&root).unwrap();
                    }
                    2 => {
                        fs::rename(&root, &replacement).unwrap();
                        fs::rename(&previous, &root).unwrap();
                    }
                    _ => unreachable!("two fixture names"),
                }
                now
            },
        );
        assert_eq!(entries, 2);
        assert_eq!(result.unwrap_err(), Error::Stale);
        Ok(())
    })
    .await
    .0
    .unwrap();
}

#[tokio::test]
async fn scoped_subdirectory_list_rejects_a_root_swap_observed_in_the_child() {
    let temp = Temp::new();
    let root = temp.0.join("project");
    let previous = temp.0.join("previous");
    let replacement = temp.0.join("replacement");
    fs::create_dir_all(root.join("docs")).unwrap();
    for name in ["a", "b"] {
        fs::write(root.join("docs").join(name), b"fixture").unwrap();
    }

    run(move |ctx| {
        let expected = project_instance(ctx, &root)?;
        let pinned = open_project(ctx, &root)?;
        let now = Instant::now();
        let mut entries = 0;
        let result = list_from_scoped_root(
            ctx,
            pinned,
            &expected,
            &RelativePath::parse("docs")?,
            cutoff(),
            || {
                entries += 1;
                match entries {
                    1 => {
                        fs::rename(&root, &previous).unwrap();
                        fs::create_dir_all(root.join("docs")).unwrap();
                    }
                    2 => {
                        fs::rename(&root, &replacement).unwrap();
                        fs::rename(&previous, &root).unwrap();
                    }
                    _ => unreachable!("two fixture names"),
                }
                now
            },
        );
        if previous.exists() {
            fs::rename(&root, &replacement).unwrap();
            fs::rename(&previous, &root).unwrap();
        }
        assert_eq!(result.unwrap_err(), Error::Stale);
        Ok(())
    })
    .await
    .0
    .unwrap();
}
