use super::*;
use crate::runtime::http::AgentHttpFixture;
use sodashitsu_persist::operation::{OperationPool, Outcome};
use std::{fs, io::Write, os::unix::fs::OpenOptionsExt, time::Duration};

#[tokio::test]
async fn work_memory_counts_files_alongside_handoffs_and_private_staging_directories() {
    let f = AgentHttpFixture::with_nested_project().await;
    let root = f.root.join("project");
    let pane = f.pane;
    let Outcome::Finished(result) = OperationPool::new()
        .start(Duration::from_secs(10), move |context| {
            let project = ParentDir::open(context, &root)?;
            let area = Area::open(context, project, pane, true).unwrap();
            let dir = area.leaf().unwrap();
            let cutoff = Instant::now() + Duration::from_secs(5);
            let mut expected = Vec::new();
            for index in 0..FILE_COUNT {
                let name = format!("memo-{index:03}.md");
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(dir.path().join(&name))
                    .unwrap();
                write!(file, "message {index}").unwrap();
                expected.push(name);
            }
            let handoff = sodashitsu_protocol::agent_transfer::archive_name(
                sodashitsu_domain::new_id().unwrap(),
            );
            let stage = ".soda-tmp-0123456789abcdef0123456789abcdef";
            for name in [handoff.as_str(), stage] {
                ParentDir::create_child_private(context, dir, Path::new(name))?;
            }
            let listed = area.list(context, cutoff).unwrap();
            assert_eq!(
                listed.iter().map(Name::as_str).collect::<Vec<_>>(),
                expected
            );
            assert_eq!(
                fs::read(dir.path().join("memo-000.md")).unwrap(),
                b"message 0"
            );

            // A real work memo with a handoff-shaped name is still a file.
            let another_handoff = sodashitsu_protocol::agent_transfer::archive_name(
                sodashitsu_domain::new_id().unwrap(),
            );
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(dir.path().join(&another_handoff))
                .unwrap();
            assert_eq!(area.list(context, cutoff).err(), Some(Error::ResourceLimit));
            fs::remove_file(dir.path().join("memo-000.md")).unwrap();
            let listed = area.list(context, cutoff).unwrap();
            assert_eq!(listed.len(), FILE_COUNT);
            assert!(listed.iter().any(|name| name.as_str() == another_handoff));
            Ok(())
        })
        .unwrap()
        .wait()
        .await
    else {
        panic!("work memory test did not finish");
    };
    result.unwrap();
    f.finish().await;
}
