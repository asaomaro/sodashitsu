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
            engine,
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
        let Plan::Cached(Some(restored)) = shared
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
            Plan::Cached(None)
        ));
        assert!(restored.publish(|| ()).is_err());
        drop(lease);
        f.finish().await;
    }
}
