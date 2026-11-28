use super::*;
use serde_json::json;
use std::{os::unix::fs::PermissionsExt, time::Duration};

#[tokio::test]
async fn git_mux_half_close_and_full_close_reap_the_real_child() {
    let f = Fixture::new().await;
    let shared = f.shared();
    let project = f.f.root.join("mux-git");
    std::fs::create_dir(&project).unwrap();
    crate::runtime::git_history::tests::fixture_git(&project, &["init", "-b", "main"]);
    let source = shared.panes.source();
    let previous = source.current().unwrap();
    let mut snapshot = previous.snapshot().clone();
    snapshot.workspaces[0].project_dir = Some(project.to_str().unwrap().into());
    source
        .publish_fixture(
            &previous,
            Arc::new(sodashitsu_domain::SessionDocument::new(snapshot).unwrap()),
            &shared.clients,
        )
        .unwrap();
    let tool = f.f.root.join("mux-git-tool");
    std::fs::write(&tool, "#!/bin/sh\nprintf '%s' \"$$\" > git-pid\nwhile [ ! -f git-release ]; do /bin/sleep .02; done\n").unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let marker = project.join(".git/git-pid");
    let release = project.join(".git/git-release");
    let mut connection = f.connection().await;
    assert!(
        connection
            .capabilities
            .iter()
            .any(|value| value == "git-read-v1")
    );
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let request = json_post(
        "/api/v1/files/git-history",
        &json!({"workspace_id": f.f.workspace}).to_string(),
    );
    shared.git_history.fixture_next_query(tool.clone());
    let mut stream = connection.open(realm, ChannelKind::Http).await;
    stream.write_all(request.as_bytes()).await.unwrap();
    stream.shutdown().await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        while !marker.exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    std::fs::write(&release, []).unwrap();
    let mut bytes = Vec::new();
    tokio::time::timeout(Duration::from_secs(3), stream.read_to_end(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    assert!(
        bytes.starts_with(b"HTTP/1.1 200"),
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    drop(stream);
    std::fs::remove_file(&marker).unwrap();
    std::fs::remove_file(&release).unwrap();
    shared.git_history.fixture_next_query(tool);
    let mut stream = connection.open(realm, ChannelKind::Http).await;
    stream.write_all(request.as_bytes()).await.unwrap();
    stream.shutdown().await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        while !marker.exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let pid = std::fs::read_to_string(&marker).unwrap();
    stream.abort_unsent();
    drop(stream);
    let reaped = tokio::time::timeout(Duration::from_secs(2), async {
        while std::path::Path::new(&format!("/proc/{pid}/stat")).exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .is_ok();
    let available = if reaped {
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Ok(first) = shared.git_history.reserve_project_git() {
                    if let Ok(second) = shared.git_history.reserve_project_git() {
                        let full = shared.git_history.reserve_project_git().is_err();
                        drop(second);
                        drop(first);
                        break full;
                    }
                    drop(first);
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap_or(false)
    } else {
        false
    };
    let live = connection
        .http(
            realm,
            "GET /api/v1/state HTTP/1.1\r\nHost: machine.invalid\r\nConnection: close\r\n\r\n",
        )
        .await;
    std::fs::write(&release, []).unwrap();
    connection.finish().await;
    drop(shared);
    f.finish().await;
    assert!(live.starts_with(b"HTTP/1.1 200"));
    assert!(reaped, "full close did not reap child before deadline");
    assert!(available, "Git slots did not return after child reaping");
}
