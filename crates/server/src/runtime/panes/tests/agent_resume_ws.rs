use super::{pane_question_ws::Socket, *};
use crate::runtime::{panes::render, storage::OperatorRoutingPoint};
use sodashitsu_agent_usage::Sources;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::time::{sleep, timeout};

const METHOD: &str = "agent_resume";
const CLAUDE: &str = "past-claude";
const CODEX: &str = "11111111-1111-4111-8111-111111111111";
const WAIT: Duration = Duration::from_secs(4);

fn record(f: &AgentHttpFixture) -> PathBuf {
    let root = f.root.join(".claude/projects/fixture");
    fs::create_dir_all(&root).unwrap();
    let file = root.join(format!("{CLAUDE}.jsonl"));
    fs::write(
        &file,
        b"{\"message\":{\"role\":\"user\",\"content\":\"old work\"}}\n",
    )
    .unwrap();
    let dir = f.root.join(".codex/sessions/2026/11/20");
    fs::create_dir_all(&dir).unwrap();
    let meta = json!({"type":"session_meta","payload":{"id":CODEX}});
    fs::write(
        dir.join(format!("rollout-2026-11-20T00-00-00-{CODEX}.jsonl")),
        format!("{meta}\n"),
    )
    .unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    file
}

pub(super) fn cli(f: &AgentHttpFixture, engine: &str, working: bool) -> PathBuf {
    let bin = f.root.join("resume-bin");
    fs::create_dir_all(&bin).unwrap();
    let executable = bin.join(engine);
    let marker = f.root.join(format!("resumed-{engine}"));
    let contents = if working {
        // The actual engine executable records each argv and the PTY's cwd.
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$PWD\" \"$SODA_PANE_ID\" \"$SODA_PANE_RUN_ID\" \"$@\" >> {:?}\nexec /bin/cat\n",
            marker.to_str().unwrap()
        )
    } else {
        "#!/absent-resume-interpreter\n".to_owned()
    };
    fs::write(&executable, contents).unwrap();
    fs::set_permissions(executable, fs::Permissions::from_mode(0o755)).unwrap();
    f.server
        .shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());
    marker
}

fn params(f: &AgentHttpFixture, kind: &str, session: &str) -> Value {
    json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":kind,"session_id":session})
}

fn rejected(reply: Value, code: &str) {
    assert_eq!(reply["error"], json!({"code":code}));
    assert!(reply.get("result").is_none());
}

async fn get(f: &AgentHttpFixture, path: &str) -> Value {
    let response = f
        .client
        .get(format!("{}{path}", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    response.json().await.unwrap()
}

pub(super) async fn pane_ids(f: &AgentHttpFixture) -> Vec<String> {
    let domain = get(f, "/api/v1/state").await;
    domain["snapshot"]["workspaces"][0]["tabs"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|tab| tab["panes"].as_array().unwrap())
        .map(|pane| pane["id"].as_str().unwrap().to_owned())
        .collect()
}

pub(super) async fn status(f: &AgentHttpFixture, pane: &str) -> Value {
    get(f, &format!("/api/v1/panes/{pane}/status")).await
}

pub(super) async fn observed(path: &Path, lines: usize) -> Vec<String> {
    timeout(WAIT, async {
        loop {
            if let Ok(text) = fs::read_to_string(path) {
                let values: Vec<_> = text.lines().map(str::to_owned).collect();
                if values.len() >= lines {
                    return values;
                }
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}

async fn watch_origin(f: &AgentHttpFixture, screen: &mut Socket) -> render::Receiver {
    let shared = &f.server.shared;
    let connection = screen.id.parse().unwrap();
    let grant = shared
        .clients
        .connection(&shared.auth, f.secret(), connection)
        .unwrap();
    let mut origin = shared
        .panes
        .observe(f.secret(), f.pane, f.run, grant)
        .await
        .unwrap();
    origin.borrow_and_update();
    let accepted = screen
        .call(
            "pane_input",
            Some(json!({
                "pane_id":f.pane,"run_id":f.run,"data_base64":"cHJvYmUK",
            })),
        )
        .await;
    assert_eq!(accepted["result"]["accepted_bytes"], 6);
    timeout(WAIT, origin.changed()).await.unwrap().unwrap();
    // The shell tty and cat can echo in separate frames. Establish a quiet
    // baseline after the sentinel, before triggering a resume.
    timeout(WAIT, async {
        while let Ok(update) = timeout(Duration::from_millis(100), origin.changed()).await {
            update.unwrap();
        }
    })
    .await
    .unwrap();
    origin
}

async fn origin_stays_quiet(origin: &mut render::Receiver) {
    assert!(
        timeout(Duration::from_millis(100), origin.changed())
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resume_socket_uses_claude_and_codex_argv_in_distinct_real_ptys() {
    let f = AgentHttpFixture::with_nested_project().await;
    record(&f);
    let mut screen = Socket::open(&f, &f.cookie).await;
    let mut origin = watch_origin(&f, &mut screen).await;
    let project = f.root.join("project").to_str().unwrap().to_owned();
    for (kind, session, argv) in [
        ("claude", CLAUDE, vec!["--resume", CLAUDE]),
        ("codex", CODEX, vec!["resume", CODEX, "--cd", &project]),
    ] {
        let marker = cli(&f, kind, true);
        let listing = screen
            .call("agent_sessions", Some(json!({"kind":kind})))
            .await;
        assert_eq!(listing["result"]["sessions"][0]["session_id"], session);
        let reply = screen.call(METHOD, Some(params(&f, kind, session))).await;
        let result = &reply["result"];
        assert_eq!(result["workspace_id"], f.workspace.to_string(), "{reply}");
        assert_ne!(result["pane_id"], f.pane.to_string());
        assert_ne!(result["run_id"], f.run.to_string());
        let pane = result["pane_id"].as_str().unwrap();
        let run = result["run_id"].as_str().unwrap();
        assert_eq!(status(&f, pane).await["run_id"], run);
        let args = observed(&marker, 3 + argv.len()).await;
        assert_eq!(args[..3], [project.as_str(), pane, run]);
        assert_eq!(args[3..], argv);
    }
    assert_eq!(pane_ids(&f).await.len(), 3);
    origin_stays_quiet(&mut origin).await;
    assert_eq!(
        status(&f, &f.pane.to_string()).await["run_id"],
        f.run.to_string()
    );
    screen.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resume_socket_distinguishes_a_missing_record_from_a_real_exec_failure() {
    let f = AgentHttpFixture::with_nested_project().await;
    record(&f);
    let marker = cli(&f, "claude", false);
    let mut screen = Socket::open(&f, &f.cookie).await;
    rejected(
        screen
            .call(METHOD, Some(params(&f, "claude", "missing")))
            .await,
        "agent_not_found",
    );
    assert_eq!(pane_ids(&f).await, [f.pane.to_string()]);
    rejected(
        screen
            .call(METHOD, Some(params(&f, "claude", CLAUDE)))
            .await,
        "agent_start_failed",
    );
    let panes = pane_ids(&f).await;
    assert_eq!(panes.len(), 2);
    assert!(status(&f, &panes[1]).await["run_id"].is_null());
    assert!(!marker.exists());
    assert_eq!(status(&f, &panes[0]).await["run_id"], f.run.to_string());
    screen.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resume_socket_checks_saved_pane_before_accepting_record_and_project_replacements() {
    for replace_project in [false, true] {
        let f = AgentHttpFixture::with_nested_project().await;
        let transcript = record(&f);
        let marker = cli(&f, "claude", true);
        let (saved, continue_after_save) = f
            .server
            .shared
            .files
            .pause_operator_routing(OperatorRoutingPoint::BeforeRelease);
        let mut screen = Socket::open(&f, &f.cookie).await;
        let mut origin = watch_origin(&f, &mut screen).await;
        let pending = screen
            .send_call(METHOD, Some(params(&f, "claude", CLAUDE)))
            .await;
        timeout(WAIT, saved).await.unwrap().unwrap();
        let panes = pane_ids(&f).await;
        assert_eq!(panes.len(), 2);
        if replace_project {
            let other = f.root.join("other-project");
            fs::create_dir(&other).unwrap();
            let source = f.server.shared.panes.source();
            let expected = source.current().unwrap();
            let mut state = expected.snapshot().clone();
            state.workspaces[0].project_dir = Some(other.to_str().unwrap().to_owned());
            source
                .publish_fixture(
                    &expected,
                    Arc::new(sodashitsu_domain::SessionDocument::new(state).unwrap()),
                    &f.server.shared.clients,
                )
                .unwrap();
        } else {
            fs::rename(&transcript, transcript.with_extension("old")).unwrap();
            fs::write(
                transcript,
                b"{\"message\":{\"role\":\"user\",\"content\":\"replacement\"}}\n",
            )
            .unwrap();
        }
        continue_after_save.send(()).unwrap();
        rejected(screen.reply(pending).await, "agent_changed");
        assert!(status(&f, &panes[1]).await["run_id"].is_null());
        assert_eq!(status(&f, &panes[0]).await["run_id"], f.run.to_string());
        assert!(!marker.exists());
        origin_stays_quiet(&mut origin).await;
        screen.close().await;
        f.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resume_socket_rechecks_record_on_real_pty_worker() {
    let f = AgentHttpFixture::with_nested_project().await;
    let transcript = record(&f);
    let marker = cli(&f, "claude", true);
    let (ready, allow_spawn) = f
        .server
        .shared
        .operator_requests
        .pause_resume_spawn_for_test();
    let mut screen = Socket::open(&f, &f.cookie).await;
    let mut origin = watch_origin(&f, &mut screen).await;
    let pending = screen
        .send_call(METHOD, Some(params(&f, "claude", CLAUDE)))
        .await;
    timeout(WAIT, ready).await.unwrap().unwrap();
    let panes = pane_ids(&f).await;
    assert_eq!(panes.len(), 2);
    fs::rename(&transcript, transcript.with_extension("previous")).unwrap();
    fs::write(
        &transcript,
        b"{\"message\":{\"role\":\"user\",\"content\":\"late replacement\"}}\n",
    )
    .unwrap();
    allow_spawn.send(()).unwrap();
    let reply = screen.reply(pending).await;
    if reply.get("result").is_some() {
        let argv = observed(&marker, 5).await;
        panic!(
            "replaced record started an actual engine with {:?}",
            &argv[3..]
        );
    }
    rejected(reply, "agent_changed");
    assert!(status(&f, &panes[1]).await["run_id"].is_null());
    assert_eq!(status(&f, &panes[0]).await["run_id"], f.run.to_string());
    assert!(!marker.exists());
    origin_stays_quiet(&mut origin).await;
    screen.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resume_socket_cannot_commit_while_its_close_frame_is_still_flushing() {
    let f = AgentHttpFixture::with_nested_project().await;
    record(&f);
    let marker = cli(&f, "claude", true);
    let (saved, resume_job) = f
        .server
        .shared
        .files
        .pause_operator_routing(OperatorRoutingPoint::BeforeRelease);
    let close_gate = f.server.shared.questions.gate_screen_close();
    let mut screen = Socket::open(&f, &f.cookie).await;
    let connection_id = screen.id.clone();
    screen
        .send_call(METHOD, Some(params(&f, "claude", CLAUDE)))
        .await;
    timeout(WAIT, saved).await.unwrap().unwrap();
    let panes = pane_ids(&f).await;
    assert_eq!(panes.len(), 2);

    screen.close().await;
    timeout(WAIT, close_gate.entered.notified()).await.unwrap();
    assert!(f.server.shared.clients.is_live_connection(&connection_id));
    resume_job.send(()).unwrap();
    timeout(
        Duration::from_secs(2),
        f.server
            .shared
            .operator_requests
            .wait_for_launch_slots_for_test(),
    )
    .await
    .unwrap();
    assert!(status(&f, &panes[1]).await["run_id"].is_null());
    assert!(!marker.exists());
    close_gate.resume.notify_one();
    f.finish().await;
}

async fn operator(f: &AgentHttpFixture, connection: &str, body: Value) -> (StatusCode, Value) {
    let reply = f
        .client
        .post(format!("{}/api/v1/work/operator-request", f.server.url()))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", connection)
        .json(&body)
        .send()
        .await
        .unwrap();
    (reply.status(), reply.json().await.unwrap())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resume_socket_retains_shared_launch_capacity_after_committing_and_losing_a_reply() {
    let f = AgentHttpFixture::with_nested_project().await;
    record(&f);
    let marker_a = cli(&f, "claude", true);
    let marker_b = cli(&f, "codex", true);
    let mut first = Socket::open(&f, &f.cookie).await;
    let mut second = Socket::open(&f, &f.cookie).await;
    let mut third = Socket::open(&f, &f.cookie).await;
    let (status_code, pending) = operator(
        &f,
        &third.id,
        json!({
            "action":"create","operation_id":uuid::Uuid::from_u128(19),
            "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,"kind":"codex"
        }),
    )
    .await;
    assert_eq!(status_code, StatusCode::OK, "{pending}");
    let operator_id = &pending["request"]["request_id"];
    let (status_code, claim) = operator(
        &f,
        &third.id,
        json!({"action":"claim","request_id":operator_id}),
    )
    .await;
    assert_eq!(status_code, StatusCode::OK, "{claim}");
    let launch = json!({"action":"launch","request_id":operator_id,"claim":claim["claim"]});

    let (committed_a, activate_a) = f.server.shared.panes.pause_next_operator_activation(false);
    first
        .send_call(METHOD, Some(params(&f, "claude", CLAUDE)))
        .await;
    timeout(WAIT, committed_a).await.unwrap().unwrap();
    rejected(first.call("agent_sessions", None).await, "capacity");
    assert_eq!(first.call("ping", None).await["result"]["pong"], true);
    let closed = first.id.clone();
    first.close().await;
    timeout(WAIT, async {
        while f.server.shared.clients.is_live_connection(&closed) {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();

    let (committed_b, activate_b) = f.server.shared.panes.pause_next_operator_activation(false);
    let pending_b = second
        .send_call(METHOD, Some(params(&f, "codex", CODEX)))
        .await;
    timeout(WAIT, committed_b).await.unwrap().unwrap();
    let busy = third.call(METHOD, Some(params(&f, "claude", CLAUDE))).await;
    rejected(busy, "capacity");
    let (status_code, refused) = operator(&f, &third.id, launch).await;
    assert_eq!(status_code, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refused["error"]["code"], "work_busy");

    assert!(!marker_a.exists() && !marker_b.exists());
    activate_a.send(()).unwrap();
    activate_b.send(()).unwrap();
    let reply = second.reply(pending_b).await;
    assert!(reply.get("result").is_some(), "{reply}");
    let claude = observed(&marker_a, 5).await;
    assert_eq!(claude.len(), 5);
    assert_eq!(claude[3..], ["--resume", CLAUDE]);
    let codex = observed(&marker_b, 7).await;
    assert_eq!(codex.len(), 7);
    let reconnected = Socket::open(&f, &f.cookie).await;
    let current = pane_ids(&f).await;
    assert_eq!(current.len(), 3);
    assert!(current.contains(&claude[1]) && current.contains(&codex[1]));
    assert_eq!(status(&f, &claude[1]).await["run_id"], claude[2]);
    assert_eq!(status(&f, &codex[1]).await["run_id"], codex[2]);
    reconnected.close().await;
    second.close().await;
    third.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "started by the isolated OpenSSH smoke"]
async fn history_openssh_fixture_backend() {
    async fn reached(path: &Path) {
        timeout(Duration::from_secs(45), async {
            while !path.is_file() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("waiting for isolated OpenSSH controller");
    }

    let root = PathBuf::from(std::env::var_os("SODA_HISTORY_FIXTURE").expect("smoke directory"));
    let mut server = crate::runtime::Server::start(crate::runtime::Config {
        state_dir: root.join("B"),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    })
    .await
    .unwrap();
    let token = server.take_initial_token().unwrap();
    let ready = json!({"url": server.url(), "token": token.expose()});
    fs::write(root.join("ready.tmp"), ready.to_string()).unwrap();
    fs::rename(root.join("ready.tmp"), root.join("ready")).unwrap();
    reached(&root.join("arm")).await;
    let (entered, release) = server
        .shared
        .operator_requests
        .pause_resume_commit_for_test();
    fs::write(root.join("armed"), []).unwrap();
    timeout(WAIT, entered).await.unwrap().unwrap();
    fs::write(root.join("pending-resume"), []).unwrap();
    reached(&root.join("release")).await;
    release.send(()).unwrap();
    timeout(
        WAIT,
        server
            .shared
            .operator_requests
            .wait_for_launch_slots_for_test(),
    )
    .await
    .unwrap();
    fs::write(root.join("settled"), []).unwrap();
    reached(&root.join("stop")).await;
    assert!(server.shutdown().await.unwrap().complete);
}

fn new_provider_actor(f: &AgentHttpFixture, executable: &str) -> PathBuf {
    let bin = f.root.join("new-provider-bin");
    fs::create_dir_all(&bin).unwrap();
    let marker = f.root.join(format!("new-provider-{executable}"));
    let source = bin.join(format!("{executable}.c"));
    let target = bin.join(executable);
    let path = serde_json::to_string(marker.to_str().unwrap()).unwrap();
    let code = format!(
        r#"#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
int main(int argc, char **argv) {{
  char cwd[4096]; if (!getcwd(cwd,sizeof cwd)) return 2;
  FILE *f = fopen({path}, "w"); if (!f) return 3;
  fprintf(f,"%s\n%s\n%s\n",cwd,getenv("SODA_PANE_ID"),getenv("SODA_PANE_RUN_ID"));
  for(int i=1;i<argc;i++) fprintf(f,"%s\n",argv[i]);
  fclose(f); for(;;) sleep(1);
}}
"#
    );
    fs::write(&source, code).unwrap();
    assert!(
        std::process::Command::new("cc")
            .args(["-o"])
            .arg(&target)
            .arg(&source)
            .status()
            .unwrap()
            .success()
    );
    f.server
        .shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());
    marker
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn new_provider_history_and_resume_use_current_project_and_fixed_arguments() {
    let f = AgentHttpFixture::with_nested_project().await;
    let id = "12345678-1234-4234-8234-123456789abc";
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let mut screen = Socket::open(&f, &f.cookie).await;
    let project = f.root.join("project").to_str().unwrap().to_owned();
    for (kind, executable) in [("grok", "grok"), ("cursor", "cursor-agent")] {
        let parent = if kind == "grok" {
            f.root.join(".grok/sessions/group").join(id)
        } else {
            f.root
                .join(".cursor/projects/group/agent-transcripts")
                .join(id)
        };
        fs::create_dir_all(&parent).unwrap();
        let path = if kind == "grok" {
            parent.join("chat_history.jsonl")
        } else {
            parent.join(format!("{id}.jsonl"))
        };
        let record = if kind == "grok" {
            json!({"type":"user","content":[{"type":"text","text":"old provider work"}]})
        } else {
            json!({"role":"user","message":{"content":[{"type":"text","text":"old provider work"}]}})
        };
        fs::write(path, format!("{record}\n")).unwrap();
        if kind == "cursor" {
            f.server
                .shared
                .agent_usage
                .set_catalogue_age_for_test(Duration::from_secs(5));
        }
        let marker = new_provider_actor(&f, executable);
        let listing = screen
            .call(
                "agent_sessions",
                Some(json!({"kind":kind,"query":"old provider"})),
            )
            .await;
        assert_eq!(listing["result"]["sessions"][0]["session_id"], id);
        let reply = screen.call(METHOD, Some(params(&f, kind, id))).await;
        assert_ne!(reply["result"]["pane_id"], f.pane.to_string());
        assert_ne!(reply["result"]["run_id"], f.run.to_string());
        let invocation = observed(&marker, 5).await;
        assert_eq!(invocation[0], project);
        assert_eq!(&invocation[3..5], ["--resume", id]);
        let pane = reply["result"]["pane_id"].as_str().unwrap();
        let run = reply["result"]["run_id"].as_str().unwrap();
        assert_eq!(invocation[1], pane);
        assert_eq!(invocation[2], run);
        let target = json!({"workspace_id":f.workspace,"pane_id":pane,"run_id":run});
        timeout(Duration::from_secs(10), async {
            loop {
                let _ = f.post("observe").json(&target).send().await;
                let reported = f.post("reported").json(&target).send().await.unwrap();
                if reported.status() == StatusCode::OK {
                    let value: Value = reported.json().await.unwrap();
                    if value["agent"]["session_id"] == id && value["agent"]["source"] == "resume" {
                        break;
                    }
                }
                sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("new pane must publish the resumed source");
        let mut request = target;
        request["kind"] = json!(kind);
        request["session_id"] = json!(id);
        let page = screen.call("agent_conversation", Some(request)).await;
        assert_eq!(page["result"]["session_id"], id);
        assert_eq!(page["result"]["messages"][0]["text"], "old provider work");
    }
    screen.close().await;
    f.finish().await;
}
