use super::*;
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;
use crate::source::tests::{Temporary, run};
use serde_json::json;
use std::{fs, os::unix::fs::symlink};

const ID: &str = "1111aaaa-1111-4111-8111-111111111111";

fn manifest(engine: Engine) -> Manifest {
    Manifest::parse(json!({
        "kind":engine.as_str(),
        "session_id":ID,
        "source_pane_id":ID,
        "bytes":1,
        "sha256":"01".repeat(32),
        "memories":[],
        "warnings":[]
    }))
    .unwrap()
}

fn fixed_date() -> Timestamp {
    "2026-10-19T23:59:50Z".parse().unwrap()
}

#[test]
fn project_names_follow_fixed_utf16_and_literal_override_rules() {
    assert_eq!(
        claude_project_name("/tmp/work space", None).unwrap(),
        "-tmp-work-space"
    );
    assert_eq!(
        claude_project_name("/tmp/作業 🙂", None).unwrap(),
        "-tmp------"
    );
    assert_eq!(
        claude_project_name("/default", Some(OsStr::new(""))).unwrap(),
        "-default"
    );
    assert_eq!(
        claude_project_name("/default", Some(OsStr::new("local project 作業"))).unwrap(),
        "local project 作業"
    );
    for path in ["../outside", "a/b", "a\\b", ".", "..", "a\nb", "/absolute"] {
        assert!(
            claude_project_name("/default", Some(OsStr::new(path))).is_none(),
            "{path}"
        );
    }
    assert!(claude_project_name("/default", Some(OsStr::from_bytes(b"\xff"))).is_none());
    let exact = format!("/{}", "h".repeat(199));
    assert_eq!(claude_project_name(&exact, None).unwrap().len(), 200);
    assert!(claude_project_name(&format!("{exact}z"), None).is_none());
    assert!(claude_project_name("/default", Some(OsStr::new(&"é".repeat(100)))).is_some());
    assert!(
        claude_project_name(
            "/default",
            Some(OsStr::new(&format!("{}z", "é".repeat(100))))
        )
        .is_none()
    );
}

#[tokio::test]
async fn history_places_configured_claude_and_utc_codex_under_verified_ancestors() {
    let fixture = Temporary::new();
    let home = fixture.0.join("home");
    let claude = fixture.0.join("nested/claude");
    let codex = fixture.0.join("codex");
    let sources = Sources::new(Some(home), Some(claude.clone()), Some(codex.clone()));
    run(move |ctx| {
        let project = "/tmp/work space";
        let history = sources
            .native_history_at(&manifest(Engine::Claude), project, fixed_date())
            .unwrap();
        assert_eq!(history.presence(ctx)?, NativePresence::Absent);
        let target = history.target(ctx)?;
        assert_eq!(
            target.parent().path(),
            claude.join("projects/-tmp-work-space")
        );
        assert_eq!(target.name(), Path::new(&format!("{ID}.jsonl")));
        target.verify(ctx)?;
        target.sync(ctx)?;
        let history = sources
            .native_history_at(&manifest(Engine::Codex), project, fixed_date())
            .unwrap();
        let target = history.target(ctx)?;
        assert_eq!(target.parent().path(), codex.join("sessions/2026/10/19"));
        assert_eq!(
            target.name(),
            Path::new(&format!("rollout-2026-10-19T23-59-50-{ID}.jsonl"))
        );
        target.verify(ctx)?;
        target.sync(ctx)?;
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn history_protects_default_and_configured_claude_and_old_and_archived_codex() {
    let fixture = Temporary::new();
    let home = fixture.0.join("home");
    let claude = fixture.0.join("configured-claude");
    let codex = fixture.0.join("configured-codex");
    let sources = Sources::new(
        Some(home.clone()),
        Some(claude.clone()),
        Some(codex.clone()),
    );
    let alternate = [
        (
            Engine::Claude,
            home.join(".claude/projects/other-project"),
            format!("{}.JSONL", ID.to_ascii_uppercase()),
        ),
        (
            Engine::Claude,
            claude.join("projects/other-project"),
            format!("{ID}.jsonl"),
        ),
        (
            Engine::Codex,
            codex.join("sessions/2001/01/01"),
            format!("rollout-2001-01-01T00-00-00-{ID}.jsonl"),
        ),
        (
            Engine::Codex,
            codex.join("archived_sessions"),
            format!("rollout-2001-01-01T00-00-00-{ID}.jsonl"),
        ),
    ];
    run(move |ctx| {
        for (engine, parent, name) in alternate {
            let history = sources
                .native_history_at(&manifest(engine), "/target", fixed_date())
                .unwrap();
            assert_eq!(history.presence(ctx)?, NativePresence::Absent);
            fs::create_dir_all(&parent).unwrap();
            let existing = parent.join(name);
            fs::write(&existing, "existing history").unwrap();
            assert_eq!(history.presence(ctx)?, NativePresence::Existing);
            assert_eq!(fs::read(&existing).unwrap(), b"existing history");
            fs::remove_file(existing).unwrap();
        }
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn history_cannot_establish_absence_after_links_budgets_and_list_mutation() {
    let fixture = Temporary::new();
    let project = fixture.0.join(".claude/projects");
    let sources = Sources::new(Some(fixture.0.clone()), None, None);
    run(move |ctx| {
        let history = sources
            .native_history_at(&manifest(Engine::Claude), "/target", fixed_date())
            .unwrap();
        let child = project.join("a");
        fs::create_dir_all(&child).unwrap();
        fs::write(child.join("different.jsonl"), "ignored").unwrap();
        fs::write(child.join("README.md"), "ignored").unwrap();
        let mut exact = Scan::new();
        exact.remaining = 3;
        assert_eq!(history.presence_with(ctx, exact)?, NativePresence::Absent);
        let mut limited = Scan::new();
        limited.remaining = 2;
        assert_eq!(
            history.presence_with(ctx, limited)?,
            NativePresence::Unavailable
        );
        let mut timed = Scan::new();
        timed.cutoff = Instant::now();
        assert_eq!(
            history.presence_with(ctx, timed)?,
            NativePresence::Unavailable
        );

        let link = project.join("linked");
        symlink(&child, &link).unwrap();
        assert_eq!(history.presence(ctx)?, NativePresence::Unavailable);
        fs::remove_file(&link).unwrap();

        let mut mutation = Scan::new();
        let added = project.join("after-listing");
        mutation.after_names = Some(Box::new(move |parent| {
            if parent == added.parent().unwrap() {
                fs::create_dir(&added).unwrap();
            }
        }));
        assert_eq!(
            history.presence_with(ctx, mutation)?,
            NativePresence::Unavailable
        );
        assert_eq!(history.presence(ctx)?, NativePresence::Absent);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn native_target_rechecks_its_root_even_when_the_same_parent_is_transplanted() {
    let fixture = Temporary::new();
    let sources = Sources::new(Some(fixture.0.clone()), None, None);
    let root = fixture.0.join(".claude");
    let displaced = fixture.0.join("old-claude");
    run(move |ctx| {
        let history = sources
            .native_history_at(&manifest(Engine::Claude), "/target", fixed_date())
            .unwrap();
        let target = history.target(ctx)?;
        fs::rename(&root, &displaced).unwrap();
        fs::create_dir(&root).unwrap();
        fs::rename(displaced.join("projects"), root.join("projects")).unwrap();
        target.parent().verify_current(ctx)?;
        assert_eq!(target.verify(ctx).unwrap_err().kind, Kind::ParentChanged);
        assert!(!target.parent().path().join(target.name()).exists());
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn history_rechecks_a_previous_child_that_gains_a_record_during_the_scan() {
    let fixture = Temporary::new();
    let project = fixture.0.join(".claude/projects");
    fs::create_dir_all(project.join("first")).unwrap();
    fs::create_dir_all(project.join("second")).unwrap();
    let sources = Sources::new(Some(fixture.0.clone()), None, None);
    run(move |ctx| {
        let history = sources
            .native_history_at(&manifest(Engine::Claude), "/target", fixed_date())
            .unwrap();
        let mut first: Option<PathBuf> = None;
        let mut scan = Scan::new();
        scan.after_names = Some(Box::new(move |path| {
            if path != project {
                if let Some(first) = &first {
                    fs::write(first.join(format!("{ID}.jsonl")), "a competing history").unwrap();
                } else {
                    first = Some(path.to_owned());
                }
            }
        }));
        assert_eq!(
            history.presence_with(ctx, scan)?,
            NativePresence::Unavailable
        );
        assert_eq!(history.presence(ctx)?, NativePresence::Existing);
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn directory_recheck_does_not_accept_a_replaced_name_with_identical_stat_and_count() {
    let fixture = Temporary::new();
    let project = fixture.0.join("project");
    fs::create_dir(&project).unwrap();
    let old = project.join("different.jsonl");
    fs::write(&old, "older history").unwrap();
    run(move |ctx| {
        let mut scan = Scan::new();
        let directory = ParentDir::open_exact(ctx, &project)?;
        let before = directory.names(ctx, 1, DIRECTORY_NAME_BYTES, scan.cutoff)?;
        assert_eq!(before.names.len(), 1);
        let digest = scan.entry_digest(ctx, &directory, &before.names)?;
        fs::rename(old, project.join(format!("{ID}.jsonl"))).unwrap();
        // Supply exactly the current stat to model a directory whose stat
        // did not visibly change during the rename on a coarse clock.
        let previous = DirectoryWitness {
            metadata: directory.metadata(ctx)?,
            count: before.names.len(),
            digest,
        };
        scan.remember(&project, Some(previous))?;
        assert_eq!(
            scan.verify_absence(ctx).unwrap_err().kind,
            Kind::IdentityChanged
        );
        Ok(())
    })
    .await;
}

#[tokio::test]
async fn directory_recheck_rejects_type_changes_under_the_same_name_and_stat() {
    for link in [false, true] {
        let fixture = Temporary::new();
        let project = fixture.0.join("project");
        fs::create_dir(&project).unwrap();
        let entry = project.join("same-name");
        fs::write(&entry, "ordinary file").unwrap();
        run(move |ctx| {
            let mut scan = Scan::new();
            let dir = ParentDir::open_exact(ctx, &project)?;
            let before = dir.names(ctx, 1, DIRECTORY_NAME_BYTES, scan.cutoff)?;
            assert_eq!(before.names.len(), 1);
            let digest = scan.entry_digest(ctx, &dir, &before.names)?;
            fs::remove_file(&entry).unwrap();
            if link {
                symlink("/elsewhere", &entry).unwrap();
            } else {
                fs::create_dir(&entry).unwrap();
                fs::write(entry.join(format!("{ID}.jsonl")), "competing history").unwrap();
            }
            let previous = DirectoryWitness {
                metadata: dir.metadata(ctx)?,
                count: before.names.len(),
                digest,
            };
            scan.remember(&project, Some(previous))?;
            let kind = if link {
                Kind::ConditionChanged
            } else {
                Kind::IdentityChanged
            };
            assert_eq!(scan.verify_absence(ctx).unwrap_err().kind, kind);
            Ok(())
        })
        .await;
    }
}

#[test]
fn an_invalid_explicit_root_disables_install_without_changing_the_read_candidates() {
    let home = PathBuf::from("/fixture/home");
    let invalid = PathBuf::from("relative/history");
    let sources = Sources::new(Some(home.clone()), Some(invalid.clone()), Some(invalid));
    assert_eq!(sources.claude, [home.join(".claude/projects")]);
    assert_eq!(sources.codex, Some(home.join(".codex/sessions")));
    for engine in [Engine::Claude, Engine::Codex] {
        assert!(
            sources
                .native_history_at(&manifest(engine), "/target", fixed_date())
                .is_none()
        );
    }
    let fallback = Sources::new(Some(home), Some(PathBuf::new()), Some(PathBuf::new()));
    for engine in [Engine::Claude, Engine::Codex] {
        assert!(
            fallback
                .native_history_at(&manifest(engine), "/target", fixed_date())
                .is_some()
        );
    }
}

#[tokio::test]
async fn history_rechecks_missing_roots_and_caps_the_path_witnesses() {
    let fixture = Temporary::new();
    let missing = fixture.0.join("home/.claude/projects");
    let configured = fixture.0.join("claude/projects");
    fs::create_dir_all(&configured).unwrap();
    let sources = Sources::new(
        Some(fixture.0.join("home")),
        Some(fixture.0.join("claude")),
        None,
    );
    run(move |ctx| {
        let history = sources
            .native_history_at(&manifest(Engine::Claude), "/target", fixed_date())
            .unwrap();
        let mut limited = Scan::new();
        limited.witness_bytes = 0;
        assert_eq!(
            history.presence_with(ctx, limited)?,
            NativePresence::Unavailable
        );
        let mut scan = Scan::new();
        scan.after_names = Some(Box::new(move |path| {
            assert_eq!(path, configured);
            let new = missing.join("competing-project");
            fs::create_dir_all(&new).unwrap();
            fs::write(
                new.join(format!("{ID}.jsonl")),
                "arrived after the first root check",
            )
            .unwrap();
        }));
        assert_eq!(
            history.presence_with(ctx, scan)?,
            NativePresence::Unavailable
        );
        assert_eq!(history.presence(ctx)?, NativePresence::Existing);
        Ok(())
    })
    .await;
}
