use super::*;
use crate::runtime::http::AgentHttpFixture;
use serde_json::{Value, json};
use sodashitsu_persist::{
    TargetEffect,
    operation::{OperationPool, Outcome},
};
use std::{
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, symlink},
    path::PathBuf,
    time::Duration,
};

const SESSION: &str = "11111111-1111-4111-8111-111111111111";

struct Input<'a> {
    project: &'a Project,
    archive: &'a Path,
    home: &'a Path,
    sources: &'a Sources,
    request: &'a Install,
    record: &'a str,
}

async fn with_archive(
    f: &AgentHttpFixture,
    engine: &str,
    exercise: impl FnOnce(&Context, Input<'_>) -> persist::Result<InstallResult> + Send + 'static,
) -> persist::Result<InstallResult> {
    let (source, workspace, pane) = (f.server.shared.panes.source(), f.workspace, f.pane);
    let project = f.root.join("project");
    let home = f.root.join("engine-home");
    fs::create_dir(&home).unwrap();
    let receipt = sodashitsu_domain::new_id().unwrap();
    let archive = project.join(sodashitsu_protocol::agent_transfer::archive_directory(
        pane, receipt,
    ));
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&archive)
        .unwrap();
    let engine = engine.to_owned();
    let Outcome::Finished(result) = OperationPool::new()
        .start(Duration::from_secs(10), move |context| {
            let record = if engine == "claude" {
                format!("{{\"sessionId\":\"{SESSION}\",\"cwd\":\"/old\",\"message\":{{\"content\":\"task\"}}}}\n")
            } else {
                format!("{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{SESSION}\",\"cwd\":\"/old\"}}}}\n{{\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"remote task\"}}]}}}}\n")
            };
            let request = Install::parse(json!({
                "workspace_id":workspace, "expected_folder":project, "receipt_id":receipt,
                "meta":{"kind":engine,"session_id":SESSION,"source_pane_id":pane,
                       "bytes":record.len(),"sha256":sodashitsu_workspace_files::Version::of(record.as_bytes()),
                       "memories":[],"warnings":[]}
            })).unwrap();
            private_file(&archive.join(TRANSCRIPT), &record);
            private_file(&archive.join(HANDOFF), "fixture handoff note");
            let project = Project::capture_exact(context, &source, workspace, project.to_str().unwrap()).unwrap();
            let sources = Sources::new(Some(home.clone()), None, None);
            exercise(context, Input {
                project: &project, archive: &archive, home: &home,
                sources: &sources, request: &request, record: &record,
            })
        })
        .unwrap()
        .wait()
        .await
    else {
        panic!("native history fixture did not settle");
    };
    result
}

fn private_file(path: &Path, text: &str) {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
}

fn claude_target(home: &Path) -> PathBuf {
    let history = home.join(".claude/projects");
    let mut entries = fs::read_dir(history).unwrap();
    let path = entries.next().unwrap().unwrap().path();
    assert!(entries.next().is_none());
    path
}

fn history_count(root: &Path) -> usize {
    fs::read_dir(root)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                history_count(&entry.path())
            } else {
                usize::from(
                    entry
                        .file_name()
                        .to_string_lossy()
                        .ends_with(&format!("{SESSION}.jsonl")),
                )
            }
        })
        .sum()
}

fn staged_file(parent: &Path) -> PathBuf {
    fs::read_dir(parent)
        .unwrap()
        .find_map(|entry| {
            let entry = entry.unwrap();
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".soda-tmp-")
                .then(|| entry.path().join("data"))
        })
        .expect("private stream")
}

#[tokio::test]
async fn installs_only_the_modified_native_record_and_preserves_the_receipt() {
    for engine in ["claude", "codex"] {
        let f = AgentHttpFixture::with_nested_project().await;
        let result = with_archive(&f, engine, |context, input| {
            let result = install(
                context,
                input.project,
                input.request,
                input.sources,
                |claim| claim(),
                || {},
                || {},
                || {},
                || Ok(()),
            )?;
            let InstallResult::Installed { native_path } = &result else {
                panic!("valid archive did not install");
            };
            assert_eq!(
                fs::read_to_string(input.archive.join(TRANSCRIPT)).unwrap(),
                input.record
            );
            let data = fs::read_to_string(native_path).unwrap();
            let row: Value = serde_json::from_str(data.lines().next().unwrap()).unwrap();
            let expected = input.project.as_str();
            if input.request.target.manifest.engine.as_str() == "claude" {
                assert_eq!(row["cwd"], expected);
                assert!(native_path.starts_with(claude_target(input.home).to_str().unwrap()));
            } else {
                assert_eq!(row["payload"]["cwd"], expected);
                assert!(
                    native_path.starts_with(input.home.join(".codex/sessions").to_str().unwrap())
                );
            }
            Ok(result)
        })
        .await
        .unwrap();
        assert!(matches!(result, InstallResult::Installed { .. }));
        f.finish().await;
    }
}

#[tokio::test]
async fn native_history_unwritable_leaf_retains_the_verified_receipt() {
    if persist::file::current_uid().unwrap() == 0 {
        return;
    }
    let f = AgentHttpFixture::with_nested_project().await;
    let result = with_archive(&f, "claude", |context, input| {
        let native = input
            .sources
            .native_history(&input.request.target.manifest, input.project.as_str())
            .unwrap();
        let target = native.target(context)?;
        let parent = target.parent().path();
        fs::set_permissions(parent, fs::Permissions::from_mode(0o500)).unwrap();
        let result = install(
            context,
            input.project,
            input.request,
            input.sources,
            |_| panic!("unwritable history must not be accepted"),
            || panic!("unwritable history must not be placed"),
            || {},
            || panic!("unwritable history must not reach the final check"),
            || panic!("unwritable history must not reach sync"),
        );
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(history_count(input.home), 0);
        assert_eq!(
            fs::read_to_string(input.archive.join(TRANSCRIPT)).unwrap(),
            input.record
        );
        result
    })
    .await
    .unwrap();
    assert!(matches!(result, InstallResult::Unavailable));
    f.finish().await;
}

#[tokio::test]
async fn native_history_sync_runs_when_staging_cleanup_cannot_finish() {
    let f = AgentHttpFixture::with_nested_project().await;
    let result = with_archive(&f, "claude", |context, input| {
        let parent = std::cell::OnceCell::new();
        install(
            context,
            input.project,
            input.request,
            input.sources,
            |claim| claim(),
            || {},
            || {},
            || {
                let target = claude_target(input.home);
                let foreign = staged_file(&target).with_file_name("foreign");
                private_file(&foreign, "unowned");
                parent.set(foreign).unwrap();
            },
            || {
                assert_eq!(
                    fs::read_to_string(parent.get().unwrap()).unwrap(),
                    "unowned"
                );
                assert_eq!(history_count(input.home), 1);
                Ok(())
            },
        )
    })
    .await
    .unwrap();
    assert!(matches!(result, InstallResult::Installed { .. }));
    f.finish().await;
}

#[tokio::test]
async fn install_rechecks_other_pj_history_before_acceptance_and_protects_an_exact_name_at_rename()
{
    for exact in [false, true] {
        let f = AgentHttpFixture::with_nested_project().await;
        let result = with_archive(&f, "claude", move |context, input| {
            let existing = input
                .home
                .join(".claude/projects/other-target")
                .join(format!("{SESSION}.jsonl"));
            let result = install(
                context,
                input.project,
                input.request,
                input.sources,
                |claim| {
                    assert!(exact, "late duplicate must block acceptance");
                    claim()
                },
                || {},
                || {
                    if !exact {
                        fs::create_dir_all(existing.parent().unwrap()).unwrap();
                        private_file(&existing, "first history");
                    }
                },
                || {
                    assert!(exact);
                    let current = claude_target(input.home).join(format!("{SESSION}.jsonl"));
                    private_file(&current, "first history");
                },
                || panic!("never sync a competing file"),
            )?;
            let present = if exact {
                claude_target(input.home).join(format!("{SESSION}.jsonl"))
            } else {
                existing
            };
            assert_eq!(fs::read(present).unwrap(), b"first history");
            assert_eq!(history_count(input.home), 1);
            assert_eq!(
                fs::read_to_string(input.archive.join(TRANSCRIPT)).unwrap(),
                input.record
            );
            Ok(result)
        })
        .await
        .unwrap();
        assert!(matches!(result, InstallResult::Existing));
        f.finish().await;
    }
}

#[tokio::test]
async fn installed_history_rejects_displaced_ancestors_and_replaced_staging_after_claim() {
    for changed in ["root", "parent", "staging", "record", "project-link"] {
        let f = AgentHttpFixture::with_nested_project().await;
        let error = with_archive(&f, "claude", move |context, input| {
            let result = install(
                context,
                input.project,
                input.request,
                input.sources,
                |claim| claim(),
                || {},
                || {},
                || {
                    let root = input.home.join(".claude");
                    let target = claude_target(input.home);
                    match changed {
                        "root" => {
                            let old = input.home.join("old-root");
                            fs::rename(&root, &old).unwrap();
                            fs::create_dir(&root).unwrap();
                            fs::rename(old.join("projects"), root.join("projects")).unwrap();
                        }
                        "parent" => {
                            fs::rename(&target, input.home.join("old-parent")).unwrap();
                            fs::create_dir(&target).unwrap();
                        }
                        "staging" => {
                            let staged = staged_file(&target);
                            fs::rename(&staged, staged.with_file_name("foreign")).unwrap();
                            private_file(&staged, "foreign staging content");
                        }
                        "record" => {
                            let original = input.archive.join(TRANSCRIPT);
                            fs::rename(&original, input.archive.join("old.jsonl")).unwrap();
                            private_file(&original, input.record);
                        }
                        "project-link" => {
                            let original = Path::new(input.project.as_str());
                            let displaced = original.with_file_name("displaced-project");
                            fs::rename(original, &displaced).unwrap();
                            symlink(displaced, original).unwrap();
                            assert_eq!(
                                fs::read_to_string(input.archive.join(TRANSCRIPT)).unwrap(),
                                input.record
                            );
                        }
                        _ => unreachable!(),
                    }
                    assert!(!target.join(format!("{SESSION}.jsonl")).exists());
                },
                || panic!("must not place an unverified history"),
            );
            assert_eq!(history_count(input.home), 0);
            result
        })
        .await
        .err()
        .expect("changed input must prevent placement");
        assert_eq!(error.effect, TargetEffect::None);
        f.finish().await;
    }
}

#[tokio::test]
async fn native_history_and_archive_links_have_distinct_results() {
    for archive_link in [false, true] {
        let f = AgentHttpFixture::with_nested_project().await;
        let result = with_archive(&f, "claude", move |context, input| {
            if archive_link {
                let path = input.archive.join(TRANSCRIPT);
                let existing = input.archive.join("another.jsonl");
                fs::rename(&path, &existing).unwrap();
                symlink(existing, path).unwrap();
            } else {
                let path = input.home.join(".claude/projects");
                fs::create_dir_all(&path).unwrap();
                symlink(input.archive, path.join("unverified")).unwrap();
            }
            install(
                context,
                input.project,
                input.request,
                input.sources,
                |_| panic!("unverified history"),
                || {},
                || {},
                || {},
                || Ok(()),
            )
        })
        .await;
        if archive_link {
            assert_eq!(result.err().unwrap().effect, TargetEffect::None);
        } else {
            assert!(matches!(result.unwrap(), InstallResult::Unavailable));
        }
        f.finish().await;
    }
}

#[tokio::test]
async fn published_file_and_receipt_survive_a_parent_sync_failure() {
    let f = AgentHttpFixture::with_nested_project().await;
    let error = with_archive(&f, "claude", |context, input| {
        let result = install(
            context,
            input.project,
            input.request,
            input.sources,
            |claim| claim(),
            || {},
            || {},
            || {},
            || {
                let native = claude_target(input.home).join(format!("{SESSION}.jsonl"));
                assert!(
                    fs::read_to_string(native)
                        .unwrap()
                        .contains(input.project.as_str())
                );
                Err(persist::Error::from_io(
                    std::io::Error::from_raw_os_error(5),
                    Stage::Commit,
                ))
            },
        );
        assert_eq!(
            fs::read_to_string(input.archive.join(TRANSCRIPT)).unwrap(),
            input.record
        );
        result
    })
    .await
    .err()
    .expect("failed sync must report an error after placement");
    assert_eq!(error.effect, TargetEffect::Replaced);
    assert_eq!(error.os_code, Some(5));
    f.finish().await;
}
