use super::*;
use crate::runtime::{http::AgentHttpFixture, panes::Source};
use sha2::{Digest, Sha256};
use sodashitsu_persist::{
    TargetEffect,
    file::ParentDir,
    operation::{OperationPool, Outcome},
};
use sodashitsu_protocol::{
    agent_report::Engine,
    agent_transfer::{Memory, MemoryName, archive_directory},
};
use std::{fs, path::PathBuf, time::Duration};

const NOTE: &[u8] = b"keep tests focused";

async fn fixture_work(
    f: &AgentHttpFixture,
    run: impl FnOnce(&Context, &Project, Uuid, &Manifest, &File, &Path) -> persist::Result<()>
    + Send
    + 'static,
) -> persist::Result<()> {
    let source: Source = f.server.shared.panes.source();
    let root = f.root.join("project");
    let workspace = f.workspace;
    let pane = f.pane;
    let spool = f.root.join("state");
    let Outcome::Finished(result) = OperationPool::new()
        .start(Duration::from_secs(10), move |context| {
            let project = Project::capture(context, &source, workspace, root.to_str()).unwrap();
            let parent = ParentDir::open(context, &spool)?;
            let mut file = parent.anonymous_file(context)?;
            let session_id = sodashitsu_domain::new_id().unwrap();
            let receipt_id = sodashitsu_domain::new_id().unwrap();
            let record = format!(
                "{{\"type\":\"user\",\"sessionId\":\"{session_id}\",\"message\":{{\"content\":\"task\"}}}}\n"
            );
            file.write_all(record.as_bytes()).unwrap();
            file.write_all(NOTE).unwrap();
            let manifest = Manifest {
                engine: Engine::Claude,
                session_id,
                source_pane_id: pane,
                bytes: record.len() as u64,
                sha256: Sha256::digest(record).into(),
                memories: vec![Memory {
                    name: MemoryName::parse("MEMORY.md".into()).unwrap(),
                    bytes: NOTE.len() as u64,
                }],
                warnings: Default::default(),
            };
            let target = root.join(archive_directory(pane, receipt_id));
            run(context, &project, receipt_id, &manifest, &file, &target)
        })
        .unwrap()
        .wait()
        .await
    else {
        panic!("archive test did not physically finish");
    };
    result
}

#[tokio::test]
async fn archive_places_all_entries_at_once_and_never_overwrites() {
    let f = AgentHttpFixture::with_nested_project().await;
    for collide in [false, true] {
        let checked = fixture_work(&f, move |context, project, id, manifest, file, target| {
            if collide {
                fs::create_dir_all(target).unwrap();
                fs::write(target.join("transcript.jsonl"), "preserve old").unwrap();
            }
            let result = save(
                context,
                project,
                id,
                manifest,
                file,
                |claim| {
                    assert_eq!(target.exists(), collide);
                    claim()
                },
                || {},
                || Ok(()),
            );
            if collide {
                assert_eq!(
                    fs::read(target.join("transcript.jsonl")).unwrap(),
                    b"preserve old"
                );
                assert!(!target.join("MEMORY.md").exists());
                assert_eq!(result.as_ref().unwrap_err().kind, Kind::ConditionChanged);
            } else {
                let bytes = fs::read(target.join("transcript.jsonl")).unwrap();
                assert_eq!(manifest.sha256.as_slice(), &Sha256::digest(bytes)[..]);
                assert_eq!(fs::read(target.join("MEMORY.md")).unwrap(), NOTE);
                let note = fs::read_to_string(target.join("SODASHITSU-HANDOFF.md")).unwrap();
                assert!(
                    note.contains(project.as_str())
                        && note.contains(&manifest.session_id.to_string())
                );
                assert_eq!(fs::read_dir(target).unwrap().count(), 3);
                assert!(
                    fs::read_dir(target.parent().unwrap())
                        .unwrap()
                        .all(|entry| {
                            !entry
                                .unwrap()
                                .file_name()
                                .to_string_lossy()
                                .starts_with(".soda-tmp-")
                        })
                );
            }
            result
        })
        .await;
        if collide {
            let error = checked.unwrap_err();
            assert_eq!(error.effect, TargetEffect::None);
            assert!(!error.cleanup_incomplete);
        } else {
            checked.unwrap();
        }
    }
    f.finish().await;
}

fn replace_project(project: &Project, target: &Path, old_root: &Path) {
    fs::rename(project.as_str(), old_root).unwrap();
    fs::create_dir(project.as_str()).unwrap();
    let relative = target.strip_prefix(project.as_str()).unwrap();
    fs::create_dir_all(Path::new(project.as_str()).join(relative.parent().unwrap())).unwrap();
}

#[tokio::test]
async fn archive_revalidates_same_path_replacement_before_and_after_acceptance() {
    for after_claim in [false, true] {
        let f = AgentHttpFixture::with_nested_project().await;
        let old_root = f.root.join("old-project");
        let result = fixture_work(&f, move |context, project, id, manifest, file, target| {
            let result = save(
                context,
                project,
                id,
                manifest,
                file,
                |claim| {
                    if !after_claim {
                        replace_project(project, target, &old_root);
                    }
                    claim()
                },
                || {
                    if after_claim {
                        replace_project(project, target, &old_root);
                    }
                },
                || panic!("replacement must prevent placement"),
            );
            let relative = target.strip_prefix(project.as_str()).unwrap();
            assert!(!old_root.join(relative).exists());
            assert!(!target.exists());
            result
        })
        .await
        .unwrap_err();
        assert_eq!(result.kind, Kind::ParentChanged);
        assert_eq!(result.effect, TargetEffect::None);
        f.finish().await;
    }
}

fn stage_path(target: &Path) -> PathBuf {
    fs::read_dir(target.parent().unwrap())
        .unwrap()
        .find_map(|entry| {
            let entry = entry.unwrap();
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".soda-tmp-")
                .then(|| entry.path())
        })
        .expect("private staged directory")
}

#[tokio::test]
async fn archive_preserves_unknown_staging_content_and_rejects_unaccepted_placement() {
    let f = AgentHttpFixture::with_nested_project().await;
    let rejected = fixture_work(&f, |context, project, id, manifest, file, target| {
        let result = save(
            context,
            project,
            id,
            manifest,
            file,
            |_| Err(persist::Error::new(Kind::Cancelled, Stage::Commit)),
            || panic!("cancelled before last check"),
            || panic!("cancelled before placement"),
        );
        assert!(!target.exists());
        assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 0);
        result
    })
    .await
    .unwrap_err();
    assert_eq!(rejected.kind, Kind::Cancelled);
    assert_eq!(rejected.effect, TargetEffect::None);
    let error = fixture_work(&f, |context, project, id, manifest, file, target| {
        let result = save(
            context,
            project,
            id,
            manifest,
            file,
            |claim| {
                fs::write(stage_path(target).join("foreign.txt"), "keep").unwrap();
                claim()
            },
            || {},
            || panic!("unknown contents must prevent placement"),
        );
        assert!(!target.exists());
        assert_eq!(
            fs::read(stage_path(target).join("foreign.txt")).unwrap(),
            b"keep"
        );
        result
    })
    .await
    .unwrap_err();
    assert_eq!(error.effect, TargetEffect::None);
    assert!(error.cleanup_incomplete);
    f.finish().await;
}

#[tokio::test]
async fn archive_rejects_a_staging_name_replaced_by_another_directory() {
    let f = AgentHttpFixture::with_nested_project().await;
    let result = fixture_work(&f, |context, project, id, manifest, file, target| {
        let result = save(
            context,
            project,
            id,
            manifest,
            file,
            |claim| claim(),
            || {
                let stage = stage_path(target);
                fs::rename(&stage, stage.with_file_name("moved-stage")).unwrap();
                fs::create_dir(&stage).unwrap();
                fs::write(stage.join("foreign.txt"), "keep replacement").unwrap();
            },
            || panic!("replaced staging directory must prevent placement"),
        );
        assert!(!target.exists());
        assert_eq!(
            fs::read(stage_path(target).join("foreign.txt")).unwrap(),
            b"keep replacement",
        );
        assert_eq!(
            fs::read(target.with_file_name("moved-stage").join("MEMORY.md")).unwrap(),
            NOTE,
        );
        result
    })
    .await
    .unwrap_err();
    assert_eq!(result.kind, Kind::IdentityChanged);
    assert_eq!(result.effect, TargetEffect::None);
    assert!(result.cleanup_incomplete);
    f.finish().await;
}

#[tokio::test]
async fn archive_keeps_the_confirmed_rename_when_sync_fails() {
    let f = AgentHttpFixture::with_nested_project().await;
    let error = fixture_work(&f, |context, project, id, manifest, file, target| {
        let result = save(
            context,
            project,
            id,
            manifest,
            file,
            |claim| claim(),
            || {},
            || {
                assert_eq!(fs::read_dir(target).unwrap().count(), 3);
                Err(persist::Error::from_io(
                    std::io::Error::from_raw_os_error(5),
                    Stage::Commit,
                ))
            },
        );
        assert_eq!(fs::read(target.join("MEMORY.md")).unwrap(), NOTE);
        assert!(target.join("SODASHITSU-HANDOFF.md").is_file());
        result
    })
    .await
    .unwrap_err();
    assert_eq!(error.effect, TargetEffect::Replaced);
    assert_eq!(error.os_code, Some(5));
    f.finish().await;
}
