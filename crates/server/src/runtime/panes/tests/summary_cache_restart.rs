use super::*;
use crate::runtime::{
    Server,
    agent_summary::{Mode, Plan, record::Settings},
};
use sodashitsu_agent_observation::Request as Location;
use sodashitsu_agent_usage::Sources;
use std::{fs, path::Path};

fn write_log(home: &Path, engine: Engine, id: &str, text: &str) {
    let (path, lines) = match engine {
        Engine::Claude => (
            home.join(".claude/projects/summary-restart")
                .join(format!("{id}.jsonl")),
            format!("{}\n", json!({"message":{"role":"user","content":text}})),
        ),
        Engine::Codex => (
            home.join(".codex/sessions/2026/11/22")
                .join(format!("rollout-2026-11-22-{id}.jsonl")),
            format!(
                "{}\n{}\n",
                json!({"type":"session_meta","payload":{"id":id}}),
                json!({"type":"response_item","payload":{"role":"user","content":text}})
            ),
        ),
    };
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, lines).unwrap();
}

async fn announce(f: &AgentHttpFixture, engine: Engine, id: &str) {
    let (address, mut request) = child_scope(&f.server, &f.secret(), f.pane).await;
    request.operation = start(engine, id);
    assert_eq!(
        invoke(&address, &request).await,
        Reply::ReportAccepted(request.target)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_cache_restart_reuses_only_the_same_reported_claude_and_codex_record() {
    for (engine, id, other) in [
        (
            Engine::Claude,
            "summary-claude-original",
            "summary-claude-other",
        ),
        (
            Engine::Codex,
            "75044e6e-1984-45a1-bf4d-15b447d5beb0",
            "ca5650a3-973a-4dce-b894-c6fb3ce36f87",
        ),
    ] {
        let mut f = AgentHttpFixture::new().await;
        let home = f.root.join("restart-summary-records");
        write_log(&home, engine, id, "最初の会話");
        write_log(&home, engine, other, "切替後の会話");
        let shared = f.server.shared.clone();
        shared
            .agent_usage
            .fixture_sources(Sources::new(Some(home.clone()), None, None));
        announce(&f, engine, id).await;
        let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
        let settings = Settings {
            engine: engine.into(),
            model: "restart-fixture".to_owned(),
            effort: String::new(),
        };
        let original = Location::new(f.workspace, f.pane, f.run).unwrap();
        let Plan::Generate(input) = shared
            .agent_summaries
            .prepare(shared.clone(), &lease, original, Mode::Update(settings))
            .await
            .unwrap()
        else {
            panic!("missing active transcript")
        };
        assert_eq!(input.snapshot.messages[0].text, "最初の会話");
        let saved = input
            .complete("保存した要約".to_owned())
            .await
            .unwrap()
            .record;
        drop(lease);
        drop(shared);
        assert!(f.server.shutdown().await.unwrap().complete);
        f.server = Server::start(f.config.clone()).await.unwrap();
        assert!(f.server.take_initial_token().is_none());
        let shared = f.server.shared.clone();
        let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
        shared
            .agent_usage
            .fixture_sources(Sources::new(Some(home), None, None));
        assert!(matches!(
            shared
                .agent_summaries
                .prepare(shared.clone(), &lease, original, Mode::Cached)
                .await,
            Err(Error::Conflict | Error::NotFound)
        ));

        let started = f
            .client
            .post(format!("{}/api/v1/panes/{}/start", f.server.url(), f.pane))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(started.status(), StatusCode::OK);
        let status: Value = f
            .client
            .get(format!("{}/api/v1/panes/{}/status", f.server.url(), f.pane))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        f.run = status["run_id"].as_str().unwrap().parse().unwrap();
        assert_ne!(f.run, original.run_id());
        let current = Location::new(f.workspace, f.pane, f.run).unwrap();
        announce(&f, engine, id).await;
        let Plan::Cached(restored) = shared
            .agent_summaries
            .prepare(shared.clone(), &lease, current, Mode::Cached)
            .await
            .unwrap()
        else {
            panic!("cache not restored")
        };
        assert_eq!(restored.record, saved);
        assert!(!restored.stale && restored.publish(|| true).unwrap());
        announce(&f, engine, other).await;
        assert!(matches!(
            shared
                .agent_summaries
                .prepare(shared.clone(), &lease, current, Mode::Cached)
                .await
                .unwrap(),
            Plan::Missing(_)
        ));
        assert!(restored.publish(|| ()).is_err());
        drop(lease);
        f.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn summary_runner_restart_resumes_exact_issued_ids_on_real_management_websocket() {
    use super::{pane_question_ws::Socket, summary_cache::install_runner_fixture};

    for (engine, source_id, other_engine) in [
        (
            Engine::Claude,
            "0c04292e-f7c6-4025-8921-7502253e19a2",
            Engine::Codex,
        ),
        (
            Engine::Codex,
            "529c9c72-e9c8-4b5c-9504-724db6727031",
            Engine::Claude,
        ),
    ] {
        let mut f = AgentHttpFixture::new().await;
        let commands = install_runner_fixture(&f);
        let home = f.root.join("runner-restart-records");
        write_log(&home, engine, source_id, "再起動前からの会話");
        f.server
            .shared
            .agent_usage
            .fixture_sources(Sources::new(Some(home.clone()), None, None));
        announce(&f, engine, source_id).await;

        let mut peer = Socket::open(&f, &f.cookie).await;
        let mut source = json!({
            "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,
            "kind":engine.as_str(),"session_id":source_id,
        });
        let mut request = source.clone();
        request["settings"] =
            json!({"kind":engine.as_str(),"model":"fixture-restart","effort":"medium"});
        let generated = peer.call("agent_summary", Some(request.clone())).await;
        let result = generated
            .get("result")
            .unwrap_or_else(|| panic!("generation: {generated}"));
        let issued = result["session_id"].as_str().unwrap();
        let invocations = || -> Vec<Value> {
            fs::read_to_string(commands.join("invocations"))
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect()
        };
        assert_eq!(result["text"], "要約結果");
        let captured = invocations();
        assert_eq!(captured.len(), 1);
        assert!(
            captured[0]["prompt"]
                .as_str()
                .unwrap()
                .contains("再起動前からの会話")
        );
        drop(peer);

        assert!(f.server.shutdown().await.unwrap().complete);
        f.server = Server::start(f.config.clone()).await.unwrap();
        assert!(f.server.take_initial_token().is_none());
        f.server
            .shared
            .agent_usage
            .fixture_sources(Sources::new(Some(home.clone()), None, None));
        f.server.shared.agent_summaries.fixture_programs(
            ["claude", "codex"].map(|name| commands.join(name)),
            f.root.join("original-codex"),
        );
        let started = f
            .client
            .post(format!("{}/api/v1/panes/{}/start", f.server.url(), f.pane))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(started.status(), StatusCode::OK);
        let status: Value = f
            .client
            .get(format!("{}/api/v1/panes/{}/status", f.server.url(), f.pane))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let next_run = status["run_id"].as_str().unwrap().parse().unwrap();
        assert_ne!(f.run, next_run);
        f.run = next_run;
        announce(&f, engine, source_id).await;
        source["run_id"] = json!(f.run);
        request["run_id"] = json!(f.run);
        let mut peer = Socket::open(&f, &f.cookie).await;
        let cached = peer.call("agent_summary_cached", Some(source)).await;
        assert_eq!(cached["result"]["summary"], *result);

        for (kind, value) in [
            (engine, source_id),
            (other_engine, issued),
            (engine, "98b537f2-dbf8-4acd-bde2-fbab42cb675c"),
        ] {
            let mut wrong = request.clone();
            wrong["settings"]["kind"] = json!(kind.as_str());
            wrong["settings"]["session_id"] = json!(value);
            let denied = peer.call("agent_summary", Some(wrong)).await;
            assert_eq!(denied["error"]["code"], "invalid_request", "{denied}");
            assert!(denied.get("result").is_none());
        }
        assert_eq!(invocations().len(), 1);

        request["settings"]["session_id"] = json!(issued);
        let resumed = peer.call("agent_summary", Some(request)).await;
        assert_eq!(resumed["result"]["session_id"], issued, "{resumed}");
        let captured = invocations();
        assert_eq!(captured.len(), 2);
        let args = captured[1]["args"].as_array().unwrap();
        let flag = if engine == Engine::Codex {
            "resume"
        } else {
            "--resume"
        };
        let index = args.iter().position(|arg| arg == flag).unwrap();
        assert_eq!(args[index + 1], issued);
        assert!(
            captured[1]["prompt"]
                .as_str()
                .unwrap()
                .contains("\"previousSummary\":null")
        );
        drop(peer);
        f.finish().await;
    }
}
