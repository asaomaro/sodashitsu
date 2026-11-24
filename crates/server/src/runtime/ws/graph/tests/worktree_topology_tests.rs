use super::arrangement_tests::{arrangement, type_while_arranging};
use super::*;
use crate::runtime::git_history::tests::fixture_git;
use sodashitsu_domain::graph_layout::{Member, Point, Positions, Top, fill_positions};
use std::{fs, os::unix::fs::symlink, path::Path};

async fn open_directory(fixture: &AgentHttpFixture, cwd: &Path) -> (Uuid, Uuid) {
    let response = fixture
        .client
        .post(format!("{}/api/v1/workspaces", fixture.server.url()))
        .header("cookie", &fixture.cookie)
        .json(&json!({"cwd":cwd,"shell":"/bin/cat"}))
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
    let one = open_directory(&fixture, &linked_one).await;
    let body = open_directory(&fixture, &main).await;
    let two = open_directory(&fixture, &linked_two).await;
    let duplicate = open_directory(&fixture, &alias).await;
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
