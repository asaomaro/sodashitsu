use super::*;
use sodashitsu_persist::operation::{OperationPool, Outcome};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, symlink},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
static NEXT: AtomicU64 = AtomicU64::new(0);
pub(crate) struct Temp(pub PathBuf);
impl Temp {
    pub fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "soda-work-inspection-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::DirBuilder::new().mode(0o700).create(&p).unwrap();
        fs::create_dir(p.join("pj")).unwrap();
        fs::create_dir(p.join("pj/.git")).unwrap();
        fs::create_dir(p.join("home")).unwrap();
        Self(p)
    }
    pub fn pj(&self) -> PathBuf {
        self.0.join("pj")
    }
    pub fn config(&self) -> TrustedSources {
        TrustedSources::new(Some(self.0.join("home")), None, None, None)
    }
    pub fn write(&self, path: &str, text: &str) {
        let p = self.0.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    pub fn skill(&self, path: &str, name: &str) {
        self.write(
            path,
            &format!("---\nname: {name}\ndescription: test\n---\nBody\n"),
        );
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
pub(crate) async fn run<T: Send + 'static>(
    f: impl FnOnce(&Context) -> Result<T> + Send + 'static,
) -> Result<T> {
    let op = OperationPool::new()
        .start(Duration::from_secs(10), move |ctx| Ok(f(ctx)))
        .unwrap();
    let cancel = op.cancellation();
    let r = match op.wait().await {
        Outcome::Finished(Ok(r)) => r,
        other => panic!("owned operation: {other:?}"),
    };
    cancel.settled().await;
    r
}
pub(crate) fn cutoff() -> Instant {
    Instant::now() + Duration::from_secs(4)
}
pub(crate) fn reply(c: &Catalogue) -> InspectReply {
    c.reply(
        Id::parse("00000000-0000-4000-8000-000000000001").unwrap(),
        Id::parse("00000000-0000-4000-8000-000000000002").unwrap(),
        Expiry::new(10000).unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn fixed_sources_keep_same_names_with_provenance_and_no_write_documents() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a/SKILL.md", "same");
    t.skill("home/.agents/skills/b/SKILL.md", "same");
    t.skill("home/.codex/skills/.system/c/SKILL.md", "system");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        assert_eq!(r.skills().len(), 3);
        assert_eq!(r.skills()[0].name(), "same");
        assert_eq!(r.skills()[1].name(), "same");
        assert_eq!(*r.skills()[0].source().role(), Role::Project);
        assert_eq!(*r.skills()[1].source().role(), Role::User);
        assert_eq!(*r.skills()[2].source().role(), Role::Engine);
        assert_eq!(r.skills()[2].path().as_str(), ".system/c/SKILL.md");
        assert!(!r.partial());
        assert!(c.logical_bytes() < limits::CATALOGUE_BYTES);
        assert!(
            !String::from_utf8(r.encode()?)
                .unwrap()
                .contains(pj.to_str().unwrap())
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn nearest_git_ancestors_rules_order_and_override_are_explicit() {
    let t = Temp::new();
    t.write("pj/a/b/AGENTS.md", "near");
    t.write("pj/AGENTS.md", "far");
    t.write("pj/a/AGENTS.md", "hidden");
    t.write("pj/a/AGENTS.override.md", "override");
    t.write("home/.codex/AGENTS.md", "global");
    t.skill("pj/.agents/skills/root/SKILL.md", "root");
    t.skill("pj/a/.agents/skills/mid/SKILL.md", "mid");
    t.skill("pj/a/b/.agents/skills/near/SKILL.md", "near");
    let pj = t.pj().join("a/b");
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        assert_eq!(
            r.skills()
                .iter()
                .map(|s| s.name().as_str())
                .collect::<Vec<_>>(),
            ["near", "mid", "root"]
        );
        assert_eq!(r.rules().len(), 4);
        assert_eq!(*r.rules()[0].source().role(), Role::Engine);
        assert_eq!(*r.rules()[1].source().ancestor(), Some(2));
        assert_eq!(r.rules()[2].path().as_str(), "AGENTS.override.md");
        assert_eq!(*r.rules()[3].source().ancestor(), Some(0));
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn claude_uses_its_fixed_roots_rules_and_optional_metadata() {
    let t = Temp::new();
    t.write(
        "pj/.claude/skills/local/SKILL.md",
        "---\nunknown: data\n---\nLocal description",
    );
    t.skill("pj/.agents/skills/not-claude/SKILL.md", "hidden");
    t.write("pj/CLAUDE.md", "project");
    t.write("pj/.claude/CLAUDE.md", "nested");
    t.write("pj/CLAUDE.local.md", "local");
    t.write("home/.claude/CLAUDE.md", "user");
    t.skill("home/.claude/skills/user/SKILL.md", "user");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Claude, &config, cutoff())?;
        let r = reply(&c);
        assert_eq!(r.skills().len(), 2);
        assert_eq!(r.skills()[0].name(), "local");
        assert!(*r.skills()[0].name_default());
        assert!(*r.skills()[0].description_default());
        assert_eq!(r.rules().len(), 4);
        assert_eq!(*r.rules()[0].source().role(), Role::User);
        assert_eq!(r.rules()[2].path().as_str(), ".claude/CLAUDE.md");
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn duplicate_physical_candidates_do_not_hide_distinct_names() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a/SKILL.md", "one");
    let pj = t.pj();
    let config = TrustedSources::new(Some(pj.clone()), None, None, None);
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        assert_eq!(r.skills().len(), 1);
        assert_eq!(*r.duplicates(), 1);
        assert_eq!(*r.skills()[0].source().role(), Role::Project);
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn configured_root_alias_is_pinned_but_child_alias_is_not_followed() {
    let t = Temp::new();
    t.skill("home/.agents/skills/a/SKILL.md", "user");
    symlink(t.0.join("home"), t.0.join("home-alias")).unwrap();
    fs::create_dir_all(t.pj().join(".agents/skills")).unwrap();
    symlink(
        t.0.join("home/.agents/skills/a"),
        t.pj().join(".agents/skills/escape"),
    )
    .unwrap();
    let pj = t.pj();
    let config = TrustedSources::new(Some(t.0.join("home-alias")), None, None, None);
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        assert_eq!(r.skills().len(), 1);
        assert_eq!(*r.skills()[0].source().role(), Role::User);
        assert!(*r.partial());
        assert!(
            r.diagnostics()
                .iter()
                .any(|d| *d.code() == DiagnosticCode::Unsupported)
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn source_alias_and_bad_metadata_are_explicit_partial_results() {
    let t = Temp::new();
    t.skill("home/.agents/skills/good/SKILL.md", "good");
    t.write(
        "home/.agents/skills/bad/SKILL.md",
        "---\nname: 123\ndescription: data\n---\n",
    );
    fs::create_dir(t.pj().join(".agents")).unwrap();
    symlink(
        t.0.join("home/.agents/skills"),
        t.pj().join(".agents/skills"),
    )
    .unwrap();
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        assert_eq!(r.skills().len(), 1);
        assert!(*r.partial());
        assert!(
            r.diagnostics()
                .iter()
                .any(|d| *d.code() == DiagnosticCode::InvalidMetadata)
        );
        assert!(
            r.diagnostics()
                .iter()
                .any(|d| *d.code() == DiagnosticCode::Unsupported)
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn metadata_content_does_not_execute_script_or_import_resources() {
    let t = Temp::new();
    let sentinel = t.0.join("sentinel");
    t.write(
        "pj/.agents/skills/a/SKILL.md",
        &format!(
            "---\nname: sample\ndescription: '!`touch {}`'\n---\n!`touch {}`\n@secrets.env",
            sentinel.display(),
            sentinel.display()
        ),
    );
    t.write("pj/.agents/skills/a/secrets.env", "SECRET_RESOURCE");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        assert_eq!(r.skills().len(), 1);
        assert!(
            !String::from_utf8(r.encode()?)
                .unwrap()
                .contains("SECRET_RESOURCE")
        );
        Ok(())
    })
    .await
    .unwrap();
    assert!(!sentinel.exists());
}
#[tokio::test]
async fn large_body_is_not_retained_and_oversized_metadata_is_skipped() {
    let t = Temp::new();
    t.write(
        "pj/.agents/skills/a/SKILL.md",
        &format!(
            "---\nname: small\ndescription: d\n---\n{}",
            "body".repeat(20000)
        ),
    );
    t.write(
        "pj/.agents/skills/b/SKILL.md",
        &format!(
            "---\nname: over\ndescription: d\n---\n{}",
            "x".repeat(limits::SKILL_BYTES)
        ),
    );
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        assert_eq!(reply(&c).skills().len(), 1);
        assert!(c.logical_bytes() < 8192);
        assert!(*reply(&c).partial());
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn catalogue_byte_item_and_depth_limits_remain_partial() {
    let t = Temp::new();
    for n in 0..300 {
        t.skill(
            &format!("pj/.agents/skills/s{n:03}/SKILL.md"),
            &format!("s{n:03}"),
        );
    }
    t.skill("pj/.agents/skills/deep/a/b/c/d/SKILL.md", "too-deep");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        assert!(*r.partial());
        assert!(r.skills().len() <= limits::SKILLS);
        assert!(r.skills().len() < 300);
        assert!(c.logical_bytes() <= limits::CATALOGUE_BYTES);
        assert!(!r.skills().iter().any(|s| s.name() == "too-deep"));
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn soft_cutoff_is_partial_but_actual_cancellation_is_not_success() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a/SKILL.md", "a");
    t.write("pj/AGENTS.md", "rule");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(
            ctx,
            p,
            Kind::Codex,
            &config,
            Instant::now() - Duration::from_millis(1),
        )?;
        assert!(reply(&c).skills().is_empty());
        assert!(reply(&c).rules().is_empty());
        assert!(*reply(&c).partial());
        Ok(())
    })
    .await
    .unwrap();
    // Actual cancelled Context is supplied by the operation, not a synthetic flag.
    let pj = t.pj();
    let config = t.config();
    let (entered, wait) = std::sync::mpsc::channel();
    let (release, blocked) = std::sync::mpsc::channel();
    let op = OperationPool::new()
        .start(Duration::from_secs(2), move |ctx| {
            entered.send(()).unwrap();
            blocked.recv().unwrap();
            Ok(sodashitsu_workspace_files::project(ctx, &pj)
                .and_then(|p| inspect(ctx, p, Kind::Codex, &config, cutoff())))
        })
        .unwrap();
    wait.recv_timeout(Duration::from_secs(1)).unwrap();
    let cancel = op.cancellation();
    cancel.cancel();
    release.send(()).unwrap();
    match op.wait().await {
        Outcome::Cancelled(_) => {}
        Outcome::Finished(Ok(Err(Error::Cancelled))) => {}
        other => panic!(
            "unexpected cancellation: {}",
            matches!(other, Outcome::TimedOut(_))
        ),
    }
    cancel.settled().await;
}
#[tokio::test]
async fn captured_root_source_skill_and_priority_changes_are_detected() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a/SKILL.md", "a");
    t.write("pj/AGENTS.md", "base");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        fs::write(pj.join("AGENTS.override.md"), "new").unwrap();
        assert_eq!(c.verify(ctx), Err(Error::Changed));
        fs::remove_file(pj.join("AGENTS.override.md")).unwrap();
        fs::write(pj.join(".agents/skills/a/SKILL.md"), "changed").unwrap();
        assert_eq!(c.verify(ctx), Err(Error::Changed));
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn source_directory_replacement_cannot_rebind_the_same_skill_inode() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a/SKILL.md", "a");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        fs::rename(pj.join(".agents/skills"), pj.join(".agents/skills-old")).unwrap();
        fs::create_dir(pj.join(".agents/skills")).unwrap();
        fs::rename(pj.join(".agents/skills-old/a"), pj.join(".agents/skills/a")).unwrap();
        let now = sodashitsu_workspace_files::read(
            ctx,
            &c.project,
            &FilePath::parse(".agents/skills/a/SKILL.md")?,
        )?;
        assert_eq!(now.ticket.metadata(), c.items[0].guard.metadata);
        assert_eq!(c.verify(ctx), Err(Error::Changed));
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn global_only_catalogue_still_rejects_physical_pj_replacement() {
    let t = Temp::new();
    t.skill("home/.agents/skills/a/SKILL.md", "a");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        assert_eq!(reply(&c).skills().len(), 1);
        fs::rename(&pj, pj.with_file_name("old-pj")).unwrap();
        fs::create_dir(&pj).unwrap();
        fs::rename(pj.with_file_name("old-pj").join(".git"), pj.join(".git")).unwrap();
        assert_eq!(c.verify(ctx), Err(Error::Changed));
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn explicit_engine_admin_and_invalid_source_are_not_request_paths() {
    let t = Temp::new();
    t.skill("engine/skills/c/SKILL.md", "engine");
    t.skill("admin/d/SKILL.md", "admin");
    let pj = t.pj();
    let config = TrustedSources::new(
        Some(PathBuf::from("relative-invalid")),
        Some(t.0.join("engine")),
        None,
        Some(t.0.join("admin")),
    );
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        assert_eq!(r.skills().len(), 2);
        assert_eq!(*r.skills()[0].source().role(), Role::Engine);
        assert_eq!(*r.skills()[1].source().role(), Role::Admin);
        assert!(*r.partial());
        assert!(
            r.diagnostics()
                .iter()
                .any(|d| *d.code() == DiagnosticCode::InvalidSource)
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn lowered_read_budget_rejects_before_loading_and_keeps_normal_read() {
    let t = Temp::new();
    t.write("pj/text", "12345");
    let pj = t.pj();
    run(move |ctx| {
        use sodashitsu_workspace_files as files;
        let p = files::project(ctx, &pj)?;
        let path = FilePath::parse("text")?;
        assert_eq!(
            files::read_bounded(ctx, &p, &path, 4).unwrap_err(),
            Error::Limit
        );
        assert_eq!(
            files::read_bounded(ctx, &p, &path, 5)?.text.as_str(),
            "12345"
        );
        assert_eq!(files::read(ctx, &p, &path)?.text.as_str(), "12345");
        assert!(files::read_bounded(ctx, &p, &path, files::limits::TEXT_BYTES + 1).is_err());
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn invalid_explicit_engine_root_never_falls_back_to_another_root() {
    let t = Temp::new();
    t.skill("home/.codex/skills/default/SKILL.md", "default");
    t.skill("home/.claude/skills/default/SKILL.md", "default");
    let pj = t.pj();
    let home = t.0.join("home");
    run(move |ctx| {
        for kind in [Kind::Codex, Kind::Claude] {
            let config = TrustedSources::new(
                Some(home.clone()),
                Some(PathBuf::from("invalid")),
                Some(PathBuf::from("invalid")),
                None,
            );
            let p = sodashitsu_workspace_files::project(ctx, &pj)?;
            let c = inspect(ctx, p, kind, &config, cutoff())?;
            assert!(reply(&c).skills().is_empty());
            assert!(*reply(&c).partial());
        }
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn a_new_git_boundary_does_not_keep_ancestor_authority() {
    let t = Temp::new();
    t.write("pj/AGENTS.md", "ancestor");
    fs::create_dir_all(t.pj().join("a/b")).unwrap();
    let pj = t.pj().join("a/b");
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        assert_eq!(reply(&c).rules().len(), 1);
        fs::create_dir(pj.join(".git")).unwrap();
        assert_eq!(c.verify(ctx), Err(Error::Changed));
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn bounded_name_enumeration_and_missing_roots_are_explicit() {
    let t = Temp::new();
    let base = t.pj().join(".agents/skills");
    fs::create_dir_all(&base).unwrap();
    for n in 0..2100 {
        fs::create_dir(base.join(format!("dir{n:04}"))).unwrap();
    }
    let pj = t.pj();
    let config = TrustedSources::new(
        Some(t.0.join("missing")),
        Some(t.0.join("missing-engine")),
        None,
        Some(t.0.join("missing-admin")),
    );
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        assert!(r.skills().is_empty());
        assert!(*r.partial());
        assert!(
            r.diagnostics()
                .iter()
                .all(|d| *d.code() == DiagnosticCode::Limit)
        );
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn special_invalid_utf8_and_hardlinked_skill_files_are_not_loaded() {
    use std::os::unix::ffi::OsStringExt;
    let t = Temp::new();
    t.skill("pj/.agents/skills/good/SKILL.md", "good");
    fs::create_dir_all(t.pj().join(".agents/skills/invalid")).unwrap();
    fs::write(t.pj().join(".agents/skills/invalid/SKILL.md"), [0xff]).unwrap();
    t.skill("pj/.agents/skills/link/SKILL.md", "link");
    fs::hard_link(
        t.pj().join(".agents/skills/link/SKILL.md"),
        t.0.join("second-link"),
    )
    .unwrap();
    fs::create_dir(
        t.pj()
            .join(".agents/skills")
            .join(std::ffi::OsString::from_vec(vec![0xff])),
    )
    .unwrap();
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        assert_eq!(r.skills().len(), 1);
        assert_eq!(r.skills()[0].name(), "good");
        assert!(*r.partial());
        assert!(
            r.diagnostics()
                .iter()
                .any(|d| *d.code() == DiagnosticCode::Unsupported)
        );
        assert!(
            r.diagnostics()
                .iter()
                .any(|d| *d.code() == DiagnosticCode::InvalidMetadata)
        );
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn full_relative_path_order_controls_quota_admission() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a-b/SKILL.md", "first");
    for n in 0..120 {
        t.write(
            &format!("pj/.agents/skills/a/z{n:03}/SKILL.md"),
            &format!(
                "---\nname: s{n:03}\ndescription: '{}'\n---\nBody",
                "d".repeat(1000)
            ),
        );
    }
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &pj)?;
        let c = inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        assert_eq!(r.skills()[0].path().as_str(), "a-b/SKILL.md");
        assert!(
            r.skills()
                .windows(2)
                .all(|w| w[0].path().as_str() < w[1].path().as_str())
        );
        assert!(*r.partial());
        assert!(r.skills().len() < 121);
        assert!(r.skills().iter().any(|s| s.name() == "first"));
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn long_ancestor_roots_reserve_rule_guards_and_return_finite_partial() {
    let mut partial = false;
    for width in 238..=246 {
        let t = Temp::new();
        let mut boundary = t.pj();
        for n in 0..14 {
            boundary.push(format!("{n:02}{}", "a".repeat(width - 2)));
        }
        fs::create_dir_all(boundary.join(".git")).unwrap();
        let mut pj = boundary;
        for n in 0..16 {
            pj.push(format!("step{n:02}{}", "b".repeat(14)));
        }
        fs::create_dir_all(&pj).unwrap();
        let config = t.config();
        let result = run(move |ctx| {
            let p = sodashitsu_workspace_files::project(ctx, &pj)?;
            inspect(ctx, p, Kind::Codex, &config, cutoff())
        })
        .await;
        assert!(
            result.is_ok(),
            "long private PJ width {width} must yield bounded partial, not a quota error"
        );
        let c = result.unwrap();
        assert!(c.logical_bytes() <= limits::CATALOGUE_BYTES);
        // At least the physically retained root-path strings must be charged;
        // returning unused rule reservations must never subtract root storage.
        let root_path_bytes = c.project.root().as_os_str().as_encoded_bytes().len()
            + c.roots
                .iter()
                .map(|p| p.project.root().as_os_str().as_encoded_bytes().len())
                .sum::<usize>()
            + c.boundary
                .iter()
                .map(|m| m.project.root().as_os_str().as_encoded_bytes().len())
                .sum::<usize>();
        assert!(c.logical_bytes() >= root_path_bytes);
        partial |= *reply(&c).partial();
    }
    assert!(partial);
}

#[tokio::test]
async fn fixed_project_excludes_parent_and_configured_sources_without_changing_normal_discovery() {
    let t = Temp::new();
    t.skill("pj/scope/.agents/skills/shared/SKILL.md", "same");
    t.skill("pj/.agents/skills/parent/SKILL.md", "same");
    t.skill("home/.agents/skills/home/SKILL.md", "same");
    t.skill("admin/system/SKILL.md", "same");
    t.skill("pj/scope/.claude/skills/own/SKILL.md", "claude-only");
    t.skill("pj/.claude/skills/parent/SKILL.md", "claude-only");
    t.skill("pj/adjacent/.agents/skills/adjacent/SKILL.md", "same");
    t.write("pj/AGENTS.md", "parent rule");
    t.write("pj/scope/AGENTS.md", "fixed rule");
    t.write(
        "pj/scope/.agents/skills/shared/references/example.md",
        "fixed resource",
    );
    let fixed = t.pj().join("scope");
    t.write("pj/scope/CLAUDE.md", "fixed claude rule");
    symlink(
        t.0.join("home/.agents/skills/home/SKILL.md"),
        fixed.join(".agents/skills/shared/references/escape.md"),
    )
    .unwrap();
    symlink(
        t.0.join("home/.agents/skills/home"),
        fixed.join(".agents/skills/shared/references/alias"),
    )
    .unwrap();
    let config = TrustedSources::new(Some(t.0.join("home")), None, None, Some(t.0.join("admin")));
    run(move |ctx| {
        let p = sodashitsu_workspace_files::project(ctx, &fixed)?;
        let ordinary = inspect(ctx, p.clone(), Kind::Codex, &config, cutoff())?;
        let normal = reply(&ordinary);
        assert_eq!(normal.skills().len(), 4);
        assert!(
            normal
                .skills()
                .iter()
                .any(|item| item.source().role() == &Role::Admin)
        );
        assert_eq!(normal.rules().len(), 2);

        let catalogue = inspect_fixed(ctx, p.clone(), Kind::Codex, cutoff())?;
        let found = reply(&catalogue);
        let [skill] = found.skills().as_slice() else {
            panic!("fixed project has exactly one skill");
        };
        assert_eq!(skill.path().as_str(), "shared/SKILL.md");
        assert_eq!(*skill.source().role(), Role::Project);
        assert_eq!(*skill.source().ancestor(), Some(0));
        let [rule] = found.rules().as_slice() else {
            panic!("fixed project has exactly one rule");
        };
        assert_eq!(rule.path().as_str(), "AGENTS.md");
        let read_entry =
            |candidate_id| crate::ReadRequest::new(*found.catalogue_id(), candidate_id, None);
        let rules = crate::read(ctx, &catalogue, &read_entry(*rule.id())?)?;
        assert_eq!(rules.text().as_str(), "fixed rule");
        let selected = read_entry(*skill.id())?;
        let main = crate::read(ctx, &catalogue, &selected)?;
        assert_eq!(
            main.text().as_str(),
            "---\nname: same\ndescription: test\n---\nBody\n"
        );
        let resource = crate::ReadRequest::new(
            *found.catalogue_id(),
            *skill.id(),
            Some(FilePath::parse("references/example.md")?),
        )?;
        let resource = crate::read(ctx, &catalogue, &resource)?;
        assert_eq!(resource.text().as_str(), "fixed resource");
        for path in ["references/escape.md", "references/alias/SKILL.md"] {
            let linked = crate::ReadRequest::new(
                *found.catalogue_id(),
                *skill.id(),
                Some(FilePath::parse(path)?),
            )?;
            assert!(crate::read(ctx, &catalogue, &linked).is_err());
        }

        let source = fixed.join(".agents/skills/shared");
        let original = fixed.join("original-skill");
        let replacement = fixed.join("replacement-skill");
        fs::rename(&source, &original).unwrap();
        fs::create_dir(&source).unwrap();
        fs::write(
            source.join("SKILL.md"),
            "---\nname: same\ndescription: test\n---\nReplacement\n",
        )
        .unwrap();
        assert!(matches!(
            crate::read(ctx, &catalogue, &selected),
            Err(Error::Changed)
        ));
        fs::rename(&source, &replacement).unwrap();
        fs::rename(&original, &source).unwrap();
        let refreshed = inspect_fixed(ctx, p.clone(), Kind::Codex, cutoff())?;
        let recap = reply(&refreshed);
        let current =
            crate::ReadRequest::new(*recap.catalogue_id(), *recap.skills()[0].id(), None)?;
        assert_eq!(crate::read(ctx, &refreshed, &current)?.text(), main.text());

        let claude = inspect_fixed(ctx, p, Kind::Claude, cutoff())?;
        let found = reply(&claude);
        let [skill] = found.skills().as_slice() else {
            panic!("one Claude skill")
        };
        assert_eq!(skill.path().as_str(), "own/SKILL.md");
        let [rule] = found.rules().as_slice() else {
            panic!("one Claude rule")
        };
        assert_eq!(rule.path().as_str(), "CLAUDE.md");
        let query = |item| crate::ReadRequest::new(*found.catalogue_id(), item, None);
        assert_eq!(
            crate::read(ctx, &claude, &query(*rule.id())?)?
                .text()
                .as_str(),
            "fixed claude rule"
        );
        assert_eq!(
            crate::read(ctx, &claude, &query(*skill.id())?)?
                .text()
                .as_str(),
            "---\nname: claude-only\ndescription: test\n---\nBody\n",
        );
        Ok(())
    })
    .await
    .unwrap();
}
