use super::*;
use crate::catalogue::tests::{Temp, cutoff, reply, run};
use crate::{FilePath, Id, Kind, Version};
use std::{fs, os::unix::fs::symlink};
fn request(item: Id, path: Option<&str>) -> ReadRequest {
    ReadRequest::new(
        Id::parse("00000000-0000-4000-8000-000000000001").unwrap(),
        item,
        path.map(|p| FilePath::parse(p).unwrap()),
    )
    .unwrap()
}
#[tokio::test]
async fn listed_skill_rule_and_literal_resource_return_actual_text_hashes() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a/SKILL.md", "sample");
    t.write("pj/.agents/skills/a/references/data.txt", "日本\r\n");
    t.write("pj/AGENTS.md", "rules");
    t.write("pj/references/data.txt", "outside-skill");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = files::project(ctx, &pj)?;
        let c = crate::inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        let sid = *r.skills()[0].id();
        let rid = *r.rules()[0].id();
        let body = read(ctx, &c, &request(sid, None))?;
        assert!(body.text().as_str().contains("name: sample"));
        assert_eq!(
            body.version(),
            &Version::of(body.text().as_str().as_bytes())
        );
        let rule = read(ctx, &c, &request(rid, None))?;
        assert_eq!(rule.text().as_str(), "rules");
        let data = read(ctx, &c, &request(sid, Some("references/data.txt")))?;
        assert_eq!(data.text().as_str(), "日本\r\n");
        assert_eq!(data.version(), &Version::of("日本\r\n".as_bytes()));
        assert_eq!(
            data.path().as_ref().unwrap().as_str(),
            "references/data.txt"
        );
        assert_eq!(
            read(ctx, &c, &request(rid, Some("references/data.txt"))).unwrap_err(),
            Error::Invalid
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn unknown_items_and_unlisted_absolute_or_parent_paths_cannot_read() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a/SKILL.md", "a");
    t.write("pj/secret.txt", "PRIVATE");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = files::project(ctx, &pj)?;
        let c = crate::inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        let sid = *r.skills()[0].id();
        let unknown = Id::parse("00000000-0000-4000-8000-000000000099").unwrap();
        assert_eq!(
            read(ctx, &c, &request(unknown, None)).unwrap_err(),
            Error::NotFound
        );
        for path in [
            "../../secret.txt",
            "/etc/passwd",
            "a/../secret.txt",
            "a\\b",
            ".git/config",
            "SKILL.md",
        ] {
            assert!(
                ReadRequest::new(
                    *request(sid, None).catalogue_id(),
                    sid,
                    FilePath::parse(path).ok()
                )
                .is_err()
                    || FilePath::parse(path).is_err()
            );
        }
        assert_eq!(
            read(ctx, &c, &request(sid, Some("secret.txt"))).unwrap_err(),
            Error::NotFound
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn resources_cannot_follow_links_or_read_hardlinks() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a/SKILL.md", "a");
    t.write("outside/secret", "PRIVATE");
    let base = t.pj().join(".agents/skills/a");
    symlink(t.0.join("outside/secret"), base.join("file-link")).unwrap();
    symlink(t.0.join("outside"), base.join("dir-link")).unwrap();
    fs::hard_link(t.0.join("outside/secret"), base.join("hardlink")).unwrap();
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = files::project(ctx, &pj)?;
        let c = crate::inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let sid = *reply(&c).skills()[0].id();
        for path in ["file-link", "dir-link/secret", "hardlink"] {
            assert!(read(ctx, &c, &request(sid, Some(path))).is_err(), "{path}");
        }
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn resource_utf8_nul_size_and_empty_rules_are_explicit() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a/SKILL.md", "a");
    let base = t.pj().join(".agents/skills/a");
    fs::write(base.join("invalid"), [0xff]).unwrap();
    fs::write(base.join("nul"), [0]).unwrap();
    fs::write(base.join("big"), vec![b'a'; files::limits::TEXT_BYTES + 1]).unwrap();
    fs::write(base.join("empty"), []).unwrap();
    t.write("pj/AGENTS.override.md", "");
    t.write("pj/AGENTS.md", "base");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = files::project(ctx, &pj)?;
        let c = crate::inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let r = reply(&c);
        let sid = *r.skills()[0].id();
        assert_eq!(r.rules()[0].path().as_str(), "AGENTS.md");
        for path in ["invalid", "nul", "big"] {
            assert!(read(ctx, &c, &request(sid, Some(path))).is_err());
        }
        assert_eq!(
            read(ctx, &c, &request(sid, Some("empty")))?.text().as_str(),
            ""
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn skill_version_change_after_resource_read_never_returns_a_mixed_result() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a/SKILL.md", "a");
    t.write("pj/.agents/skills/a/data.txt", "resource");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = files::project(ctx, &pj)?;
        let c = crate::inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let sid = *reply(&c).skills()[0].id();
        let skill = pj.join(".agents/skills/a/SKILL.md");
        assert_eq!(
            read_with(ctx, &c, &request(sid, Some("data.txt")), || fs::write(
                skill,
                "different skill"
            )
            .unwrap())
            .unwrap_err(),
            Error::Changed
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn global_resource_still_checks_physical_pj_after_the_actual_read() {
    let t = Temp::new();
    t.skill("home/.agents/skills/a/SKILL.md", "a");
    t.write("home/.agents/skills/a/data.txt", "resource");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = files::project(ctx, &pj)?;
        let c = crate::inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let sid = *reply(&c).skills()[0].id();
        assert!(
            read(ctx, &c, &request(sid, None))?
                .text()
                .as_str()
                .contains("name: a")
        );
        assert_eq!(
            read(ctx, &c, &request(sid, Some("data.txt")))?
                .text()
                .as_str(),
            "resource"
        );
        assert_eq!(
            read_with(ctx, &c, &request(sid, Some("data.txt")), || {
                let old = pj.with_file_name("old-pj");
                fs::rename(&pj, &old).unwrap();
                fs::create_dir(&pj).unwrap();
                fs::rename(old.join(".git"), pj.join(".git")).unwrap();
            })
            .unwrap_err(),
            Error::Changed
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn rule_priority_change_after_the_actual_read_requires_a_new_catalogue() {
    let t = Temp::new();
    t.write("pj/AGENTS.md", "base");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = files::project(ctx, &pj)?;
        let c = crate::inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let rid = *reply(&c).rules()[0].id();
        assert_eq!(
            read_with(ctx, &c, &request(rid, None), || fs::write(
                pj.join("AGENTS.override.md"),
                "override"
            )
            .unwrap())
            .unwrap_err(),
            Error::Changed
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn old_skill_id_cannot_be_rebound_to_a_replacement_directory() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a/SKILL.md", "a");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = files::project(ctx, &pj)?;
        let c = crate::inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let sid = *reply(&c).skills()[0].id();
        fs::rename(pj.join(".agents/skills/a"), pj.join(".agents/skills/old")).unwrap();
        fs::create_dir(pj.join(".agents/skills/a")).unwrap();
        fs::write(pj.join(".agents/skills/a/SKILL.md"), "replacement").unwrap();
        assert_eq!(
            read(ctx, &c, &request(sid, None)).unwrap_err(),
            Error::Changed
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn stored_skill_hash_is_checked_against_actual_bytes_before_resource_use() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a/SKILL.md", "a");
    t.write("pj/.agents/skills/a/data.txt", "resource");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = files::project(ctx, &pj)?;
        let mut c = crate::inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let sid = *reply(&c).skills()[0].id();
        // Deliberately corrupt only the trusted version field to isolate the hash guard.
        c.items
            .iter_mut()
            .find(|i| i.id == sid)
            .unwrap()
            .guard
            .version = Version::of(b"wrong stored version");
        assert_eq!(
            read(ctx, &c, &request(sid, None)).unwrap_err(),
            Error::Changed
        );
        assert_eq!(
            read(ctx, &c, &request(sid, Some("data.txt"))).unwrap_err(),
            Error::Changed
        );
        Ok(())
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn resource_changes_get_their_own_current_hash_without_changing_skill_identity() {
    let t = Temp::new();
    t.skill("pj/.agents/skills/a/SKILL.md", "a");
    t.write("pj/.agents/skills/a/data.txt", "first");
    let pj = t.pj();
    let config = t.config();
    run(move |ctx| {
        let p = files::project(ctx, &pj)?;
        let c = crate::inspect(ctx, p, Kind::Codex, &config, cutoff())?;
        let sid = *reply(&c).skills()[0].id();
        let q = request(sid, Some("data.txt"));
        let first = read(ctx, &c, &q)?;
        fs::write(pj.join(".agents/skills/a/data.txt"), "second").unwrap();
        let second = read(ctx, &c, &q)?;
        assert_eq!(second.text().as_str(), "second");
        assert_ne!(first.version(), second.version());
        assert_eq!(first.item_id(), second.item_id());
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn a_new_rule_after_an_empty_rule_snapshot_invalidates_skill_reads() {
    for (kind, empty, global) in [
        (Kind::Codex, false, false),
        (Kind::Codex, true, false),
        (Kind::Codex, false, true),
        (Kind::Claude, false, false),
        (Kind::Claude, false, true),
    ] {
        let t = Temp::new();
        let skill_path = match kind {
            Kind::Codex => "pj/.agents/skills/a/SKILL.md",
            Kind::Claude => "pj/.claude/skills/a/SKILL.md",
        };
        t.skill(skill_path, "a");
        if empty {
            t.write("pj/AGENTS.override.md", "");
            t.write("pj/AGENTS.md", "");
        }
        let destination = t.0.join(match (kind, global) {
            (Kind::Codex, false) => "pj/AGENTS.override.md",
            (Kind::Codex, true) => "home/.codex/AGENTS.md",
            (Kind::Claude, false) => "pj/CLAUDE.md",
            (Kind::Claude, true) => "home/.claude/CLAUDE.md",
        });
        let pj = t.pj();
        let config = t.config();
        run(move |ctx| {
            let p = files::project(ctx, &pj)?;
            let c = crate::inspect(ctx, p, kind, &config, cutoff())?;
            let r = reply(&c);
            assert!(r.rules().is_empty());
            let q = request(*r.skills()[0].id(), None);
            assert!(read(ctx, &c, &q).is_ok());
            fs::create_dir_all(destination.parent().unwrap()).unwrap();
            fs::write(destination, "new rule").unwrap();
            assert_eq!(read(ctx, &c, &q).unwrap_err(), Error::Changed);
            Ok(())
        })
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn an_explicit_missing_engine_root_cannot_appear_without_invalidating_the_snapshot() {
    for kind in [Kind::Codex, Kind::Claude] {
        let t = Temp::new();
        t.skill(
            match kind {
                Kind::Codex => "pj/.agents/skills/a/SKILL.md",
                Kind::Claude => "pj/.claude/skills/a/SKILL.md",
            },
            "a",
        );
        let missing = t.0.join("new-engine");
        let home = t.0.join("home");
        let pj = t.pj();
        let config = match kind {
            Kind::Codex => {
                crate::TrustedSources::new(Some(home), Some(missing.clone()), None, None)
            }
            Kind::Claude => {
                crate::TrustedSources::new(Some(home), None, Some(missing.clone()), None)
            }
        };
        run(move |ctx| {
            let p = files::project(ctx, &pj)?;
            let c = crate::inspect(ctx, p, kind, &config, cutoff())?;
            let q = request(*reply(&c).skills()[0].id(), None);
            assert!(read(ctx, &c, &q).is_ok());
            fs::create_dir(&missing).unwrap();
            fs::write(
                missing.join(match kind {
                    Kind::Codex => "AGENTS.md",
                    Kind::Claude => "CLAUDE.md",
                }),
                "new engine rule",
            )
            .unwrap();
            assert_eq!(read(ctx, &c, &q).unwrap_err(), Error::Changed);
            Ok(())
        })
        .await
        .unwrap();
    }
}
