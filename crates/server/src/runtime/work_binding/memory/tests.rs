use super::*;
use sodashitsu_protocol::work_memory::{
    self as core, Action as MemoAction, ContentVersion, Name, Reply as MemoReply, Text,
};

fn name(value: &str) -> Name {
    Name::new(value.to_owned()).unwrap()
}

fn write(name: &str, text: &str, expected_version: Option<ContentVersion>) -> MemoAction {
    MemoAction::Write {
        name: self::name(name),
        expected_version,
        text: Text::new(text.to_owned()).unwrap(),
    }
}

fn written(reply: MemoReply) -> ContentVersion {
    match reply {
        MemoReply::Written {
            content_version, ..
        } => content_version,
        _ => panic!("expected a written memo"),
    }
}

struct Notes {
    f: AgentHttpFixture,
    target: Uuid,
    root: PathBuf,
    revision: Uuid,
}

impl Notes {
    async fn new() -> Self {
        let f = AgentHttpFixture::new().await;
        let (target, root) = target_project(&f).await;
        report(&f, start(Engine::Claude, A_SESSION)).await;
        let revision = revision(
            f.server
                .shared
                .work_binding
                .execute(caller(&f), set(&f, target, None))
                .await
                .unwrap(),
            target,
        );
        Self {
            f,
            target,
            root,
            revision,
        }
    }

    fn directory(&self) -> PathBuf {
        self.root
            .join(".soda/agent-memory")
            .join(self.f.pane.to_string())
    }

    async fn execute(&self, action: MemoAction) -> Result<MemoReply> {
        self.f
            .server
            .shared
            .work_binding
            .execute_memory(
                caller(&self.f),
                input(&self.f, Action::Read).scope,
                self.revision,
                action,
            )
            .await
    }

    fn start(&self, action: MemoAction) -> tokio::task::JoinHandle<Result<MemoReply>> {
        let broker = self.f.server.shared.work_binding.clone();
        let caller = caller(&self.f);
        let scope = input(&self.f, Action::Read).scope;
        let revision = self.revision;
        tokio::spawn(async move { broker.execute_memory(caller, scope, revision, action).await })
    }

    async fn read(&self, filename: &str) -> Result<MemoReply> {
        self.execute(MemoAction::Read {
            name: name(filename),
        })
        .await
    }
}

#[tokio::test]
async fn work_memory_reads_without_creation_and_competes_by_content_version() {
    let mut notes = Notes::new().await;
    let directory = notes.directory();
    assert!(
        matches!(notes.execute(MemoAction::List).await.unwrap(), MemoReply::Listed(names) if names.is_empty())
    );
    assert!(matches!(notes.read("notes.md").await, Err(Error::NotFound)));
    let fake_version = ContentVersion::new("0".repeat(64)).unwrap();
    assert!(matches!(
        notes
            .execute(write("notes.md", "no creation", Some(fake_version)))
            .await,
        Err(Error::Conflict)
    ));
    assert!(!notes.root.join(".soda").exists());
    let first = written(
        notes
            .execute(write("notes.md", "判断のメモ\r\n", None))
            .await
            .unwrap(),
    );
    assert_eq!(
        fs::read(directory.join("notes.md")).unwrap(),
        "判断のメモ\r\n".as_bytes()
    );
    assert_eq!(
        fs::metadata(directory.join("notes.md"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert!(
        matches!(notes.read("notes.md").await.unwrap(), MemoReply::Read { text, content_version, .. }
        if text.as_str() == "判断のメモ\r\n" && content_version == first)
    );
    let concurrent = tokio::join!(
        notes.execute(write("notes.md", "candidate-a", Some(first.clone()))),
        notes.execute(write("notes.md", "candidate-b", Some(first))),
    );
    assert!(matches!(
        concurrent,
        (Ok(MemoReply::Written { .. }), Err(Error::Conflict))
            | (Err(Error::Conflict), Ok(MemoReply::Written { .. }))
    ));
    let after = fs::read_to_string(directory.join("notes.md")).unwrap();
    assert!(matches!(after.as_str(), "candidate-a" | "candidate-b"));

    report(&notes.f, start(Engine::Claude, B_SESSION)).await;
    assert!(matches!(notes.read("notes.md").await, Err(Error::Conflict)));
    let broker = &notes.f.server.shared.work_binding;
    let binding = broker
        .execute(
            caller(&notes.f),
            set(&notes.f, notes.target, Some(notes.revision)),
        )
        .await
        .unwrap();
    notes.revision = revision(binding, notes.target);
    assert!(
        matches!(notes.read("notes.md").await.unwrap(), MemoReply::Read { text, .. } if text.as_str() == after)
    );
    notes.f.finish().await;
}

fn save_fixture(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

#[tokio::test]
async fn work_memory_has_count_size_mode_and_link_boundaries() {
    let notes = Notes::new().await;
    let directory = notes.directory();
    let large = "x".repeat(core::TEXT_BYTES);
    notes.execute(write("full", &large, None)).await.unwrap();
    assert!(
        matches!(notes.read("full").await.unwrap(), MemoReply::Read { text, .. } if text.as_str() == large)
    );
    save_fixture(
        &directory.join("full"),
        "x".repeat(core::TEXT_BYTES + 1).as_bytes(),
    );
    assert!(matches!(
        notes.read("full").await,
        Err(Error::ResourceLimit)
    ));
    save_fixture(&directory.join("full"), b"normal");
    let link = directory.join("linked");
    std::os::unix::fs::symlink(directory.join("full"), &link).unwrap();
    assert!(matches!(
        notes.read("linked").await,
        Err(Error::Unsupported)
    ));
    fs::remove_file(&link).unwrap();
    fs::hard_link(directory.join("full"), &link).unwrap();
    assert!(matches!(
        notes.read("linked").await,
        Err(Error::Unsupported)
    ));
    fs::remove_file(&link).unwrap();
    nix::unistd::mkfifo(&link, nix::sys::stat::Mode::S_IRUSR).unwrap();
    assert!(matches!(
        notes.read("linked").await,
        Err(Error::Unsupported)
    ));
    fs::remove_file(&link).unwrap();
    save_fixture(&directory.join("invalid"), b"\xff");
    assert!(matches!(
        notes.read("invalid").await,
        Err(Error::Unsupported)
    ));
    fs::remove_file(directory.join("invalid")).unwrap();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o750)).unwrap();
    assert!(matches!(notes.read("full").await, Err(Error::Unsupported)));
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    for index in 1..core::FILE_COUNT {
        save_fixture(&directory.join(format!("f{index:03}")), b"memo");
    }
    assert!(
        matches!(notes.execute(MemoAction::List).await.unwrap(), MemoReply::Listed(names) if names.len() == core::FILE_COUNT)
    );
    assert!(matches!(
        notes.execute(write("excess", "limit", None)).await,
        Err(Error::ResourceLimit)
    ));
    assert!(!directory.join("excess").exists());
    let version = match notes.read("full").await.unwrap() {
        MemoReply::Read {
            content_version, ..
        } => content_version,
        _ => panic!("expected the current content version"),
    };
    let updated = written(
        notes
            .execute(write("full", "updated", Some(version)))
            .await
            .unwrap(),
    );
    save_fixture(&directory.join("external"), b"also a memo");
    assert!(matches!(
        notes.execute(MemoAction::List).await,
        Err(Error::ResourceLimit)
    ));
    for candidate in ["updated", "should not replace the old memo"] {
        assert!(matches!(
            notes
                .execute(write("full", candidate, Some(updated.clone())))
                .await,
            Err(Error::ResourceLimit)
        ));
    }
    assert_eq!(fs::read(directory.join("full")).unwrap(), b"updated");
    fs::remove_file(directory.join("external")).unwrap();
    std::os::unix::fs::symlink(directory.join("full"), &link).unwrap();
    assert!(matches!(
        notes.execute(write("full", "update", Some(updated))).await,
        Err(Error::Unsupported)
    ));
    assert_eq!(fs::read(directory.join("full")).unwrap(), b"updated");
    notes.f.finish().await;
}

#[tokio::test]
async fn work_memory_rechecks_directory_and_allows_pty_while_write_waits() {
    let notes = Notes::new().await;
    let directory = notes.directory();
    let old = written(notes.execute(write("notes", "old", None)).await.unwrap());
    let (entered, release) = notes
        .f
        .server
        .shared
        .work_binding
        .pause_commit_for_test(false);
    let changing = notes.start(write("notes", "must not be published", Some(old)));
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    exercise_other_pane(&notes.f, notes.target).await;
    let previous = directory.with_file_name("previous");
    fs::rename(&directory, &previous).unwrap();
    fs::create_dir(&directory).unwrap();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    release.send(()).unwrap();
    assert!(matches!(changing.await.unwrap(), Err(Error::Conflict)));
    assert!(!directory.join("notes").exists());
    assert_eq!(fs::read(previous.join("notes")).unwrap(), b"old");
    notes.f.finish().await;
}

#[tokio::test]
async fn work_memory_rechecks_count_with_owned_preparation_present() {
    let notes = Notes::new().await;
    let (entered, release) = notes
        .f
        .server
        .shared
        .work_binding
        .pause_commit_for_test(false);
    let held = notes.start(write("excess", "not published", None));
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    let directory = notes.directory();
    for index in 0..core::FILE_COUNT {
        save_fixture(&directory.join(format!("n{index:03}")), b"external writer");
    }
    release.send(()).unwrap();
    assert!(matches!(held.await.unwrap(), Err(Error::ResourceLimit)));
    assert!(!directory.join("excess").exists());
    assert!(
        matches!(notes.execute(MemoAction::List).await.unwrap(), MemoReply::Listed(names) if names.len() == core::FILE_COUNT)
    );
    notes.f.finish().await;
}

#[tokio::test]
async fn work_memory_after_deadline_reports_unknown_and_preserves_actual_bytes() {
    let notes = Notes::new().await;
    let broker = &notes.f.server.shared.work_binding;
    let (entered, release) = broker.pause_commit_for_test(true);
    let held = notes.start(write("note", "already stored", None));
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    let pending_read = notes.start(MemoAction::Read { name: name("note") });
    let result = tokio::time::timeout(Duration::from_secs(6), held)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(result, Err(Error::OutcomeUnknown)));
    assert!(broker.in_flight_for_test() > 0);
    assert_eq!(
        fs::read(notes.directory().join("note")).unwrap(),
        b"already stored"
    );
    release.send(()).unwrap();
    let _ = pending_read.await.unwrap();
    assert!(
        matches!(notes.read("note").await.unwrap(), MemoReply::Read {text, ..} if text.as_str() == "already stored")
    );
    notes.f.finish().await;
}

#[tokio::test]
async fn work_memory_and_binding_clear_share_the_writer_and_cancel_unpublished_data() {
    let notes = Notes::new().await;
    let broker = &notes.f.server.shared.work_binding;
    let (entered, release) = broker.pause_commit_for_test(false);
    let held = notes.start(write("aborted", "never published", None));
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    let mut clearing = submit(
        broker,
        caller(&notes.f),
        input(
            &notes.f,
            Action::Clear {
                expected_revision: notes.revision,
            },
        ),
    );
    let readers = [notes.start(MemoAction::List), notes.start(MemoAction::List)];
    tokio::time::timeout(Duration::from_secs(1), async {
        while broker.in_flight_for_test() != 4 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(matches!(
        notes.execute(MemoAction::List).await,
        Err(Error::Busy)
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(100), &mut clearing)
            .await
            .is_err()
    );
    held.abort();
    assert!(held.await.err().unwrap().is_cancelled());
    release.send(()).unwrap();
    assert_eq!(clearing.await.unwrap(), Ok(Status::Unbound));
    for reader in readers {
        match reader.await.unwrap() {
            Ok(MemoReply::Listed(names)) => assert!(names.is_empty()),
            Err(Error::Conflict) => {}
            _ => panic!("unexpected queued memory outcome"),
        }
    }
    assert!(!notes.directory().join("aborted").exists());
    assert!(matches!(notes.read("aborted").await, Err(Error::Conflict)));
    notes.f.finish().await;
}

#[tokio::test]
async fn work_memory_recovers_when_preparation_has_abandoned_owned_shape() {
    let notes = Notes::new().await;
    let directory = notes.directory();
    let broker = &notes.f.server.shared.work_binding;
    let (entered, release) = broker.pause_commit_for_test(false);
    let preparing = notes.start(write("aborted", "prepared content", None));
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();

    let staging = directory.parent().unwrap().join(".pending");
    let container = [&staging, &directory]
        .into_iter()
        .find(|candidate| {
            fs::read_dir(candidate).ok().is_some_and(|entries| {
                entries.filter_map(std::result::Result::ok).any(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(".soda-tmp-")
                })
            })
        })
        .expect("find the actual preparation parent");
    let orphan = container.join(".soda-tmp-0123456789abcdef0123456789abcdef");
    fs::create_dir(&orphan).unwrap();
    fs::set_permissions(&orphan, fs::Permissions::from_mode(0o700)).unwrap();
    save_fixture(&orphan.join("data"), b"private interrupted preparation");
    preparing.abort();
    assert!(preparing.await.err().unwrap().is_cancelled());
    release.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while broker.in_flight_for_test() != 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();

    let list_works = matches!(notes.execute(MemoAction::List).await, Ok(MemoReply::Listed(names)) if names.is_empty());
    let write_works = matches!(
        notes.execute(write("recovered", "new memo", None)).await,
        Ok(MemoReply::Written { .. })
    );
    let previous_preserved =
        fs::read(orphan.join("data")).unwrap() == b"private interrupted preparation";
    let aborted_unpublished = !directory.join("aborted").exists();
    notes.f.finish().await;

    assert!(
        list_works,
        "abandoned preparation blocked the public memo list"
    );
    assert!(write_works && previous_preserved && aborted_unpublished);
}

#[tokio::test]
async fn work_memory_does_not_prepare_in_a_symlinked_stage_and_keeps_reads_available() {
    let notes = Notes::new().await;
    let directory = notes.directory();
    let original = written(notes.execute(write("memo", "old", None)).await.unwrap());
    let staging = directory.parent().unwrap().join(".pending");
    let unsafe_target = notes.f.root.join("outside");
    fs::create_dir(&unsafe_target).unwrap();
    save_fixture(
        &unsafe_target.join("marker"),
        b"outside the staging directory",
    );
    fs::rename(&staging, staging.with_file_name("previous-stage")).unwrap();
    std::os::unix::fs::symlink(&unsafe_target, &staging).unwrap();

    assert!(matches!(
        notes
            .execute(write("memo", "may not be written", Some(original)))
            .await,
        Err(Error::Unsupported)
    ));
    assert!(
        matches!(notes.read("memo").await, Ok(MemoReply::Read { text, .. }) if text.as_str() == "old")
    );
    assert_eq!(fs::read_dir(&unsafe_target).unwrap().count(), 1);
    notes.f.finish().await;
}
