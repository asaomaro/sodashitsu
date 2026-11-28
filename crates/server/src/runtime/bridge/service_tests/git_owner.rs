use super::*;
use crate::runtime::git_history::{self, Owner};
use serde_json::json;
use sodashitsu_workspace_files::{GitCommitDiffRequest, GitWorktreeDiffRequest, ScopeRequest};

async fn git_http(
    shared: &Arc<crate::runtime::Shared>,
    actor: crate::runtime::bridge::realm::Actor,
    path: &str,
    body: &str,
) -> String {
    use crate::runtime::{bridge::dispatch, http, transport};
    let (server, mut client) = UnixStream::pair().unwrap();
    let view = dispatch::view(shared, actor);
    let router = http::router(view.clone());
    let serving = tokio::spawn(transport::serve(server, view, router, true));
    client
        .write_all(
            json_post(path, body)
                .replace(
                    "Host: machine.invalid",
                    &format!("Host: {}", shared.access.authorities[0]),
                )
                .as_bytes(),
        )
        .await
        .unwrap();
    let mut reply = Vec::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        client.read_to_end(&mut reply),
    )
    .await
    .unwrap()
    .unwrap();
    serving.await.unwrap();
    String::from_utf8(reply).unwrap()
}

#[tokio::test]
async fn git_bridge_owner_requires_current_matching_terminal_actor() {
    let f = Fixture::new().await;
    let peer = f.peer().await;
    let link = id();
    let ready = f
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = f.realms.actor(link, ready.realm_id).unwrap();
    let shared = f.shared();
    let caller = shared
        .workspace_files
        .caller(actor.secret().unwrap())
        .unwrap();
    let owner = Owner::Bridge {
        caller: caller.clone(),
        actor: actor.downgrade(),
    };
    let workspace = f.f.workspace;
    let root = f.f.root.join("git-owner");
    std::fs::create_dir(&root).unwrap();
    use crate::runtime::git_history::tests::fixture_git;
    fixture_git(&root, &["init", "-b", "main"]);
    std::fs::write(root.join("tracked"), "before\n").unwrap();
    fixture_git(&root, &["add", "tracked"]);
    fixture_git(&root, &["commit", "-m", "bridge commit"]);
    let commit_id = fixture_git(&root, &["rev-parse", "HEAD"]);
    std::fs::write(root.join("tracked"), "after\n").unwrap();
    let source = shared.panes.source();
    let previous = source.current().unwrap();
    let mut snapshot = previous.snapshot().clone();
    snapshot.workspaces[0].project_dir = Some(root.to_str().unwrap().into());
    source
        .publish_fixture(
            &previous,
            Arc::new(sodashitsu_domain::SessionDocument::new(snapshot).unwrap()),
            &shared.clients,
        )
        .unwrap();
    let scope = || {
        ScopeRequest::parse(&serde_json::to_vec(&json!({"workspace_id": workspace})).unwrap())
            .unwrap()
    };
    let history = shared
        .git_history
        .execute(owner.clone(), scope(), git_history::deadline())
        .await
        .unwrap();
    assert!(history.contains("bridge commit"));
    let changes = shared
        .git_history
        .changes(owner.clone(), scope(), git_history::deadline())
        .await
        .unwrap();
    assert!(changes.contains("tracked"));
    let commit = GitCommitDiffRequest::parse(
        &serde_json::to_vec(&json!({"workspace_id":workspace,"commit_id":commit_id, "path":null}))
            .unwrap(),
    )
    .unwrap();
    let patch = shared
        .git_history
        .commit_diff(owner.clone(), commit, git_history::deadline())
        .await
        .unwrap();
    assert!(patch.contains("before"));
    let diff = GitWorktreeDiffRequest::parse(
        &serde_json::to_vec(&json!({"workspace_id":workspace,"mode":"unstaged", "path":null}))
            .unwrap(),
    )
    .unwrap();
    let patch = shared
        .git_history
        .worktree_diff(owner.clone(), diff, git_history::deadline())
        .await
        .unwrap();
    assert!(patch.contains("after"));
    for (path, body) in [
        (
            "/api/v1/files/git-history",
            json!({"workspace_id":workspace}),
        ),
        (
            "/api/v1/files/git-status",
            json!({"workspace_id":workspace}),
        ),
        (
            "/api/v1/files/git-commit-diff",
            json!({"workspace_id":workspace,"commit_id":commit_id,"path":null}),
        ),
        (
            "/api/v1/files/git-worktree-diff",
            json!({"workspace_id":workspace,"mode":"unstaged","path":null}),
        ),
    ] {
        let response = git_http(&shared, actor.clone(), path, &body.to_string()).await;
        assert!(response.starts_with("HTTP/1.1 200"), "{path}: {response}");
    }
    let foreign = Fixture::new().await;
    assert!(
        foreign
            .shared()
            .git_history
            .execute(owner.clone(), scope(), git_history::deadline())
            .await
            .is_err()
    );
    foreign.finish().await;
    assert!(
        shared
            .git_history
            .execute(caller.clone(), scope(), git_history::deadline())
            .await
            .is_err()
    );
    let other = f
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let other_actor = f.realms.actor(link, other.realm_id).unwrap();
    let wrong = Owner::Bridge {
        caller: caller.clone(),
        actor: other_actor.downgrade(),
    };
    assert!(
        shared
            .git_history
            .execute(wrong, scope(), git_history::deadline())
            .await
            .is_err()
    );
    let summary = f.realms.open(&peer.proof, link, Role::Summary).unwrap();
    let summary_actor = f.realms.actor(link, summary.realm_id).unwrap();
    assert!(
        git_http(
            &shared,
            summary_actor.clone(),
            "/api/v1/files/git-history",
            &json!({"workspace_id":workspace}).to_string()
        )
        .await
        .starts_with("HTTP/1.1 401")
    );
    let summary_caller = shared
        .workspace_files
        .caller(summary_actor.secret().unwrap())
        .unwrap();
    let wrong_role = Owner::Bridge {
        caller: summary_caller,
        actor: summary_actor.downgrade(),
    };
    assert!(
        shared
            .git_history
            .execute(wrong_role, scope(), git_history::deadline())
            .await
            .is_err()
    );
    f.realms.detach(link);
    assert!(
        shared
            .git_history
            .execute(owner, scope(), git_history::deadline())
            .await
            .is_err()
    );
    drop(shared);
    drop(peer);
    f.finish().await;
}

#[tokio::test]
async fn bridge_git_child_is_reaped_on_detach_and_resume_has_fresh_ownership() {
    use std::{
        os::unix::fs::PermissionsExt,
        time::{Duration, Instant},
    };
    let f = Fixture::new().await;
    let peer = f.peer().await;
    let link = id();
    let ready = f
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = f.realms.actor(link, ready.realm_id).unwrap();
    let shared = f.shared();
    let caller = shared
        .workspace_files
        .caller(actor.secret().unwrap())
        .unwrap();
    let owner = Owner::Bridge {
        caller: caller.clone(),
        actor: actor.downgrade(),
    };
    let root = f.f.root.join("paused-git");
    std::fs::create_dir(&root).unwrap();
    crate::runtime::git_history::tests::fixture_git(&root, &["init", "-b", "main"]);
    let source = shared.panes.source();
    let old = source.current().unwrap();
    let mut snapshot = old.snapshot().clone();
    snapshot.workspaces[0].project_dir = Some(root.to_str().unwrap().into());
    source
        .publish_fixture(
            &old,
            Arc::new(sodashitsu_domain::SessionDocument::new(snapshot).unwrap()),
            &shared.clients,
        )
        .unwrap();
    let script = f.f.root.join("paused-tool");
    std::fs::write(&script, "#!/bin/sh\n(set -C; printf '%s' \"$$\" > first-pid) 2>/dev/null || printf '%s' \"$$\" > second-pid\nexec /bin/sleep 30\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let broker = git_history::Broker::with_fixture_tool(
        shared.clients.clone(),
        shared.workspace_files.clone(),
        script,
    );
    let workspace = f.f.workspace;
    let input = move || {
        ScopeRequest::parse(&serde_json::to_vec(&json!({"workspace_id":workspace})).unwrap())
            .unwrap()
    };
    let start = |owner: Owner| {
        let broker = broker.clone();
        tokio::spawn(async move {
            broker
                .execute(owner, input(), git_history::deadline())
                .await
        })
    };
    let first = start(owner.clone());
    let marker = |name: &'static str| {
        let path = root.join(".git").join(name);
        async move {
            tokio::time::timeout(Duration::from_secs(3), async {
                loop {
                    if let Ok(pid) = std::fs::read_to_string(&path) {
                        if !pid.is_empty() {
                            break pid;
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap()
        }
    };
    let first_pid = marker("first-pid").await;
    let second = start(owner.clone());
    let second_pid = marker("second-pid").await;
    assert!(matches!(
        broker
            .execute(caller.clone(), input(), git_history::deadline())
            .await,
        Err(git_history::Failure::Scope(
            crate::runtime::files::Failure::Unauthorized
        ))
    ));
    let local = shared.workspace_files.caller(f.f.secret()).unwrap();
    assert!(matches!(
        broker
            .execute(local, input(), git_history::deadline())
            .await,
        Err(git_history::Failure::Scope(
            crate::runtime::files::Failure::Busy
        ))
    ));
    let started = Instant::now();
    f.realms.detach(link);
    assert!(first.await.unwrap().is_err());
    assert!(second.await.unwrap().is_err());
    broker.drain().await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(5));
    for pid in [first_pid, second_pid] {
        assert!(!std::path::Path::new(&format!("/proc/{pid}/stat")).exists());
    }
    let next_peer = f.peer().await;
    let next_link = id();
    f.realms
        .resume(&next_peer.proof, next_link, ready.realm_id, &ready.token)
        .unwrap();
    let next_actor = f.realms.actor(next_link, ready.realm_id).unwrap();
    let next = Owner::Bridge {
        caller,
        actor: next_actor.downgrade(),
    };
    assert!(
        shared
            .git_history
            .execute(owner, input(), git_history::deadline())
            .await
            .is_err()
    );
    assert!(
        shared
            .git_history
            .execute(next, input(), git_history::deadline())
            .await
            .is_ok()
    );
    drop(shared);
    drop(peer);
    drop(next_peer);
    f.finish().await;
}

#[tokio::test]
async fn bridge_git_discards_result_after_project_epoch_changes() {
    use std::{os::unix::fs::PermissionsExt, time::Duration};
    let f = Fixture::new().await;
    let peer = f.peer().await;
    let link = id();
    let ready = f
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = f.realms.actor(link, ready.realm_id).unwrap();
    let shared = f.shared();
    let caller = shared
        .workspace_files
        .caller(actor.secret().unwrap())
        .unwrap();
    let owner = Owner::Bridge {
        caller,
        actor: actor.downgrade(),
    };
    let root = f.f.root.join("epoch-git");
    std::fs::create_dir(&root).unwrap();
    crate::runtime::git_history::tests::fixture_git(&root, &["init", "-b", "main"]);
    let source = shared.panes.source();
    let set = |project: Option<String>| {
        let old = source.current().unwrap();
        let mut snapshot = old.snapshot().clone();
        snapshot.workspaces[0].project_dir = project;
        source
            .publish_fixture(
                &old,
                Arc::new(sodashitsu_domain::SessionDocument::new(snapshot).unwrap()),
                &shared.clients,
            )
            .unwrap();
    };
    set(Some(root.to_str().unwrap().into()));
    let script = f.f.root.join("epoch-tool");
    std::fs::write(
        &script,
        "#!/bin/sh\nprintf ready > started\nwhile [ ! -f finished ]; do /bin/sleep .02; done\n",
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let broker = git_history::Broker::with_fixture_tool(
        shared.clients.clone(),
        shared.workspace_files.clone(),
        script,
    );
    let workspace = f.f.workspace;
    let worker = broker.clone();
    let waiting = tokio::spawn(async move {
        let input =
            ScopeRequest::parse(&serde_json::to_vec(&json!({"workspace_id":workspace})).unwrap())
                .unwrap();
        worker.execute(owner, input, git_history::deadline()).await
    });
    tokio::time::timeout(Duration::from_secs(3), async {
        while !root.join(".git/started").exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    set(None);
    set(Some(root.to_str().unwrap().into()));
    std::fs::write(root.join(".git/finished"), []).unwrap();
    assert!(matches!(
        waiting.await.unwrap(),
        Err(git_history::Failure::Scope(
            crate::runtime::files::Failure::Stale
        ))
    ));
    broker.drain().await.unwrap();
    drop(shared);
    drop(peer);
    f.finish().await;
}
