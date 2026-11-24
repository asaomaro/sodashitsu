use super::arrangement_tests::{arrangement, type_while_arranging};
use super::*;
use crate::runtime::git_history::tests::fixture_git;
use sodashitsu_domain::graph_layout::{Member, Point, Positions, Top, fill_positions};
use std::{fs, os::unix::fs::symlink, path::Path};

async fn open_directory(fixture: &AgentHttpFixture, cwd: &Path, shell: &str) -> (Uuid, Uuid) {
    let response = fixture
        .client
        .post(format!("{}/api/v1/workspaces", fixture.server.url()))
        .header("cookie", &fixture.cookie)
        .json(&json!({"cwd":cwd,"shell":shell}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    let result = response.json::<Value>().await.unwrap();
    (
        serde_json::from_value(result["workspace_id"].clone()).unwrap(),
        serde_json::from_value(result["pane_id"].clone()).unwrap(),
    )
}

fn member((workspace_id, pane): (Uuid, Uuid)) -> Member {
    Member {
        workspace_id,
        panes: vec![pane],
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn local_worktree_topology_uses_real_git_in_the_management_arrangement() {
    let fixture = AgentHttpFixture::new().await;
    let main = fixture.root.join("main");
    let linked_one = fixture.root.join("linked one");
    let linked_two = fixture.root.join("linked two");
    let alias = fixture.root.join("second spelling");
    fs::create_dir(&main).unwrap();
    fixture_git(&main, &["init", "-q", "-b", "main"]);
    fixture_git(&main, &["commit", "-qm", "initial", "--allow-empty"]);
    fixture_git(
        &main,
        &[
            "worktree",
            "add",
            "-qb",
            "one",
            linked_one.to_str().unwrap(),
        ],
    );
    fixture_git(
        &main,
        &[
            "worktree",
            "add",
            "-qb",
            "two",
            linked_two.to_str().unwrap(),
        ],
    );
    symlink(&linked_one, &alias).unwrap();
    let one = open_directory(&fixture, &linked_one, "/bin/cat").await;
    let body = open_directory(&fixture, &main, "/bin/cat").await;
    let two = open_directory(&fixture, &linked_two, "/bin/cat").await;
    let duplicate = open_directory(&fixture, &alias, "/bin/cat").await;
    let root = member((fixture.workspace, fixture.pane));
    let expected = fill_positions(
        &[
            Top::Workspace(root),
            Top::Worktree {
                key: "same repository".into(),
                members: vec![member(body), member(one), member(two)],
            },
            Top::Workspace(member(duplicate)),
        ],
        &Positions::new(),
    );
    let (mut observer, _) = connected(&fixture).await;
    let actual = arrangement(&mut observer, 1).await;
    let positions: Positions = actual["positions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let id: Uuid = serde_json::from_value(row["pane_id"].clone()).unwrap();
            (
                id,
                Point {
                    x: row["x"].as_f64().unwrap(),
                    y: row["y"].as_f64().unwrap(),
                },
            )
        })
        .collect();
    assert_eq!(positions, expected);
    assert_eq!(actual["frames"].as_array().unwrap().len(), 5);
    let groups = actual["worktree_frames"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    let outer = &groups[0];
    assert_eq!(outer["workspace_ids"], json!([body.0, one.0, two.0]));
    let key = outer["key"].as_str().unwrap();
    assert_eq!(key.len(), 43);
    assert!(
        key.bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    );
    let bounds = |frame: &Value| {
        let x = frame["x"].as_f64().unwrap();
        let y = frame["y"].as_f64().unwrap();
        (
            x,
            y,
            x + frame["width"].as_f64().unwrap(),
            y + frame["height"].as_f64().unwrap(),
        )
    };
    let (left, top, right, bottom) = bounds(outer);
    for workspace in [body.0, one.0, two.0] {
        let frame = actual["frames"]
            .as_array()
            .unwrap()
            .iter()
            .find(|frame| frame["workspace_id"] == json!(workspace))
            .unwrap();
        let (x, y, r, b) = bounds(frame);
        assert!(left < x && top < y && right > r && bottom > b);
    }
    assert_eq!(actual["unplaced"], json!([]));
    assert_eq!(arrangement(&mut observer, 2).await, actual);

    let target = json!({"pane_id":fixture.pane,"run_id":fixture.run});
    assert_eq!(
        request(&mut observer, 3, "pane_subscribe", Some(target.clone())).await["result"]["subscribed"],
        true,
    );
    let frame = terminal_commit(&mut observer).await;
    acknowledge(&mut observer, &frame).await;
    let output = type_while_arranging(&mut observer, 4, &target, b"WORKTREE_PTY_INPUT\n").await;
    assert_eq!(output["pane_id"], json!(fixture.pane));
    drop(observer);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn local_worktree_topology_rechecks_cwd_after_arrangement_computation_before_save() {
    check_cwd_changes_before_save(DirectoryChange::LeaveLinked).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn local_worktree_topology_rechecks_an_unmanaged_cwd_before_saving_a_new_group() {
    check_cwd_changes_before_save(DirectoryChange::EnterLinked).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn local_worktree_topology_rechecks_a_literal_deleted_suffix_before_save() {
    check_cwd_changes_before_save(DirectoryChange::LiteralSuffix).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn local_worktree_topology_refuses_to_save_without_a_current_directory() {
    check_cwd_changes_before_save(DirectoryChange::Unlinked).await;
}

#[derive(Clone, Copy)]
enum DirectoryChange {
    LeaveLinked,
    EnterLinked,
    LiteralSuffix,
    Unlinked,
}

async fn check_cwd_changes_before_save(change: DirectoryChange) {
    let fixture = AgentHttpFixture::new().await;
    let main = fixture.root.join("main");
    let linked = fixture.root.join("linked");
    let outside_name = match change {
        DirectoryChange::LiteralSuffix => "outside (deleted)",
        _ => "outside",
    };
    let outside = fixture.root.join(outside_name);
    fs::create_dir(&main).unwrap();
    fs::create_dir(&outside).unwrap();
    fixture_git(&main, &["init", "-q", "-b", "main"]);
    fixture_git(&main, &["commit", "-qm", "initial", "--allow-empty"]);
    fixture_git(
        &main,
        &["worktree", "add", "-qb", "job", linked.to_str().unwrap()],
    );
    open_directory(&fixture, &main, "/bin/cat").await;
    let (start, command) = match change {
        DirectoryChange::EnterLinked => (&outside, "cd ../linked && : > ../cwd-moved\n".into()),
        DirectoryChange::Unlinked => (
            &linked,
            "cd ../outside && /bin/rmdir ../outside && : > ../cwd-moved\n".into(),
        ),
        _ => (
            &linked,
            format!("cd '../{outside_name}' && : > ../cwd-moved\n"),
        ),
    };
    let (_, pane) = open_directory(&fixture, start, "/bin/sh").await;
    let response = fixture
        .client
        .get(format!(
            "{}/api/v1/panes/{pane}/status",
            fixture.server.url()
        ))
        .header("cookie", &fixture.cookie)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let target = json!({"pane_id":pane,"run_id":response["run_id"]});

    let (mut reader, _) = connected(&fixture).await;
    let (mut typing, _) = connected(&fixture).await;
    assert_eq!(
        request(&mut typing, 1, "pane_subscribe", Some(target.clone())).await["result"]["subscribed"],
        true,
    );
    let ready = terminal_commit(&mut typing).await;
    acknowledge(&mut typing, &ready).await;
    let files = &fixture.server.shared.files;
    let (computing, resume) = files.pause_next_graph_arrangement();
    send(
        &mut reader,
        json!({"id":1,"method":"graph_arrangement_get"}),
    )
    .await;
    timeout(WAIT, computing).await.unwrap().unwrap();
    type_while_arranging(&mut typing, 2, &target, command.as_bytes()).await;
    timeout(WAIT, async {
        while !fixture.root.join("cwd-moved").is_file() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    resume.send(()).unwrap();
    assert_eq!(reply(&mut reader, 1).await["error"]["code"], "unavailable");
    assert_eq!(get(&mut reader, 2).await["result"]["revision"], 0);
    assert!(!fixture.config.state_dir.join("graph-links.json").exists());
    // The unlinked shell is still running. A new operation can use its
    // configured directory while the in-flight foreground proof could not.
    assert_eq!(arrangement(&mut reader, 3).await["revision"], 1);
    drop((reader, typing));
    fixture.finish().await;
}
