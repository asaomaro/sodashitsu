use super::*;
use crate::runtime::{http::AgentHttpFixture, panes::ScheduledPaneFixture};
use reqwest::{RequestBuilder, StatusCode};
use serde_json::{Value, json};
use sodashitsu_agent_observation::Request;
use sodashitsu_protocol::agent_report::{CodexTurnActivity, SessionId};
use std::{fs, time::Duration};
use uuid::Uuid;

const PATH: &str = "/api/v1/schedules";

fn post(fixture: &AgentHttpFixture, path: &str) -> RequestBuilder {
    fixture
        .client
        .post(format!("{}{path}", fixture.server.url()))
        .header("cookie", &fixture.cookie)
}

fn agent_draft(pane: Uuid, text: &str) -> Value {
    json!({
        "label":"Agent schedule", "enabled":false, "trigger":{"kind":"once","at_ms":0},
        "action":{"kind":"agent","pane_id":pane,"text":text}, "timeout_seconds":10,
    })
}

async fn create(fixture: &AgentHttpFixture, draft: Value) -> Id {
    let response = post(fixture, PATH).json(&draft).send().await.unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let body: Value = serde_json::from_str(&body).unwrap();
    Id::parse(body["id"].as_str().unwrap()).unwrap()
}

fn manual(fixture: &AgentHttpFixture, job: Id) -> RequestBuilder {
    post(fixture, &format!("{PATH}/{job}/run"))
}

async fn accepted(request: RequestBuilder) -> Id {
    let response = request.send().await.unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let body: Value = serde_json::from_str(&body).unwrap();
    Id::parse(body["id"].as_str().unwrap()).unwrap()
}

async fn reported(fixture: &AgentHttpFixture, run: Id) -> Value {
    let broker = &fixture.server.shared.schedules;
    let document = super::tests::finished(broker, run).await;
    let body: Value = serde_json::from_slice(&document.to_json().unwrap()).unwrap();
    body["runs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == run.to_string())
        .unwrap()
        .clone()
}

async fn list(fixture: &AgentHttpFixture) -> Value {
    fixture
        .client
        .get(format!("{}{PATH}", fixture.server.url()))
        .header("cookie", &fixture.cookie)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap()
}

#[tokio::test]
async fn schedule_agent_rest_delivers_only_after_the_run_commit_and_records_partial() {
    let fixture = ScheduledPaneFixture::new().await;
    let http = &fixture.http;
    let original = "本文を保存してから送る";
    let session = SessionId::parse("schedule-owner-session").unwrap();
    let invalid = [
        (agent_draft(Uuid::new_v4(), "valid"), StatusCode::NOT_FOUND),
        (
            agent_draft(fixture.pane, "\u{1b}[200~\u{1b}[201~"),
            StatusCode::BAD_REQUEST,
        ),
    ];
    for (draft, status) in invalid {
        assert_eq!(
            post(http, PATH).json(&draft).send().await.unwrap().status(),
            status
        );
    }
    let job = create(http, agent_draft(fixture.pane, original)).await;

    let unreported = accepted(manual(http, job)).await;
    let row = reported(http, unreported).await;
    assert_eq!(row["state"]["kind"], "failed");
    assert!(fixture.received().is_empty());

    fixture.show_composer().await;
    fixture
        .waiting(&session, "schedule-owner-first", true)
        .await;
    let before = list(http).await;
    let (entered, release) = http.server.shared.files.pause_next_schedule_save();
    let read = tokio::spawn(accepted(manual(http, job)));
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    let unchanged = list(http).await;
    let received_before = fixture.received();
    release.send(()).unwrap();
    assert_eq!(unchanged, before);
    assert!(received_before.is_empty());
    let run = read.await.unwrap();
    assert_ne!(unreported, run);
    let row = reported(http, run).await;
    assert_eq!(row["job_id"], job.to_string());
    assert_eq!(row["state"]["kind"], "sent");
    assert!(row["state"]["exit_code"].is_null());
    let mut expected = original.as_bytes().to_vec();
    expected.push(b'\r');
    assert_eq!(fixture.received(), expected);

    fixture
        .waiting(&session, "schedule-owner-partial", false)
        .await;
    let partial = accepted(manual(http, job)).await;
    expected.extend_from_slice(original.as_bytes());
    super::tests::until(|| fixture.received().len() >= expected.len()).await;
    fixture
        .report(
            &session,
            "schedule-owner-partial",
            CodexTurnActivity::Continued,
        )
        .await;
    let row = reported(http, partial).await;
    assert_eq!(row["state"]["kind"], "unknown");
    assert_eq!(fixture.received(), expected);
    fixture.http.finish().await;
}

#[tokio::test]
async fn schedule_agent_failed_commit_changes_neither_revision_nor_terminal() {
    let fixture = ScheduledPaneFixture::new().await;
    let http = &fixture.http;
    let original = "never sent";
    let job = create(http, agent_draft(fixture.pane, original)).await;
    let session = SessionId::parse("schedule-save-fails").unwrap();
    fixture.show_composer().await;
    fixture.waiting(&session, "schedule-no-commit", true).await;
    let before = http.server.shared.schedules.snapshot();

    let state = &http.config.state_dir;
    let relocated = http.root.join("relocated");
    fs::rename(state, &relocated).unwrap();
    fs::create_dir(state).unwrap();
    let response = manual(http, job).send().await.unwrap();
    assert!(!response.status().is_success());
    let after = http.server.shared.schedules.snapshot();
    assert_eq!(after.revision(), before.revision());
    assert_eq!(after.runs().len(), 0);
    assert!(fixture.received().is_empty());

    let AgentHttpFixture { root, server, .. } = fixture.http;
    assert!(server.shutdown().await.is_err());
    fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn schedule_agent_and_commands_share_four_slots_and_auto_survives_logout() {
    let fixture = ScheduledPaneFixture::new().await;
    let http = &fixture.http;
    let commands = (0..3).map(|index| {
        json!({
            "label":"Hold command", "enabled":false, "trigger":{"kind":"once","at_ms":0},
            "action":{"kind":"command","workspace_id":http.workspace,"command":
                format!("touch ready-{index}; while [ ! -f go-{index} ]; do sleep .02; done")},
            "timeout_seconds":15,
        })
    });
    for draft in commands {
        let job = create(http, draft).await;
        accepted(manual(http, job)).await;
    }
    super::tests::until(|| (0..3).all(|index| http.root.join(format!("ready-{index}")).exists()))
        .await;

    let session = SessionId::parse("schedule-capacity").unwrap();
    fixture.show_composer().await;
    fixture
        .waiting(&session, "schedule-capacity-first", true)
        .await;
    let context = http.server.shared.panes.agent_context();
    let request = Request::new(fixture.workspace, fixture.pane, fixture.run).unwrap();
    let browser = context.caller(http.secret()).unwrap();
    let one = context
        .admit(context.bind(browser.clone(), request).unwrap())
        .unwrap();
    let two = context
        .admit(context.bind(browser, request).unwrap())
        .unwrap();
    let first_job = create(http, agent_draft(fixture.pane, "fourth slot")).await;
    let active = accepted(manual(http, first_job)).await;
    let fifth = create(
        http,
        json!({
            "label":"Over capacity", "enabled":true,
            "trigger":{"kind":"once","at_ms":now().unwrap().value()+200},
            "action":{"kind":"command","workspace_id":http.workspace,"command":"touch fifth"},
            "timeout_seconds":8,
        }),
    )
    .await;
    assert_eq!(
        manual(http, fifth).send().await.unwrap().status(),
        StatusCode::CONFLICT
    );
    tokio::time::sleep(Duration::from_millis(350)).await;
    assert!(!http.root.join("fifth").exists());
    assert!(fixture.received().is_empty());
    fs::write(http.root.join("go-0"), "").unwrap();
    super::tests::until(|| http.root.join("fifth").exists()).await;

    drop((one, two));
    assert_eq!(reported(http, active).await["state"]["kind"], "sent");
    assert_eq!(fixture.received(), b"fourth slot\r");

    fixture
        .waiting(&session, "schedule-capacity-auto", false)
        .await;
    let mut automatic = agent_draft(fixture.pane, "after logout");
    automatic["enabled"] = json!(true);
    automatic["trigger"]["at_ms"] = json!(now().unwrap().value() + 800);
    let auto_job = create(http, automatic).await;
    assert!(
        post(http, "/api/v1/logout")
            .send()
            .await
            .unwrap()
            .status()
            .is_success()
    );
    assert_eq!(
        manual(http, auto_job).send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let broker = &http.server.shared.schedules;
    super::tests::until(|| {
        broker.snapshot().runs().any(|row| {
            row.job_id() == auto_job
                && matches!(row.state(), sodashitsu_schedules::RunState::Finished { .. })
        })
    })
    .await;
    let rows = broker.snapshot();
    let mut auto = rows.runs().filter(|row| row.job_id() == auto_job);
    let run = auto.next().unwrap().id();
    assert!(auto.next().is_none());
    assert_ne!(run, active);
    assert_eq!(reported(http, run).await["state"]["kind"], "sent");
    assert_eq!(fixture.received(), b"fourth slot\rafter logout\r");

    fixture.http.finish().await;
}

#[tokio::test]
async fn schedule_agent_expiry_and_maximum_paste_are_visible_at_the_real_pty() {
    let fixture = ScheduledPaneFixture::new().await;
    let http = &fixture.http;
    let session = SessionId::parse("schedule-maximum-text").unwrap();
    fixture.show_composer().await;
    fixture.enable_bracketed_paste().await;
    fixture.waiting(&session, "schedule-expiry", true).await;

    let context = http.server.shared.panes.agent_context();
    let request = Request::new(fixture.workspace, fixture.pane, fixture.run).unwrap();
    let browser = context.caller(http.secret()).unwrap();
    let one = context
        .admit(context.bind(browser.clone(), request).unwrap())
        .unwrap();
    let two = context
        .admit(context.bind(browser, request).unwrap())
        .unwrap();
    let mut expiring = agent_draft(fixture.pane, "leave no bytes");
    expiring["timeout_seconds"] = json!(1);
    let job = create(http, expiring).await;
    let expired = accepted(manual(http, job)).await;
    assert_eq!(
        reported(http, expired).await["state"]["kind"],
        "interrupted"
    );
    assert!(fixture.received().is_empty());
    drop((one, two));

    let maximum = "🙂".repeat(4096);
    let oversized = agent_draft(fixture.pane, &format!("{maximum}x"));
    assert_eq!(
        post(http, PATH)
            .json(&oversized)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert!(fixture.received().is_empty());
    fixture.waiting(&session, "schedule-maximum", false).await;
    let job = create(http, agent_draft(fixture.pane, &maximum)).await;
    let delivered = accepted(manual(http, job)).await;
    assert_eq!(reported(http, delivered).await["state"]["kind"], "sent");
    let expected = format!("\u{1b}[200~{maximum}\u{1b}[201~\r");
    super::tests::until(|| fixture.received().len() >= expected.len()).await;
    assert_eq!(fixture.received(), expected.as_bytes());
    fixture.http.finish().await;
}

#[tokio::test]
async fn schedule_agent_waits_for_an_unrelated_source_publication() {
    let fixture = ScheduledPaneFixture::new().await;
    let http = &fixture.http;
    fixture.show_composer().await;
    let session = SessionId::parse("schedule-publishing").unwrap();
    fixture
        .waiting(&session, "schedule-publishing-turn", true)
        .await;
    let job = create(http, agent_draft(fixture.pane, "still the same pane")).await;

    let source = http.server.shared.panes.source();
    let publishing = source.block_publication_for_test();
    let run = accepted(manual(http, job)).await;
    // Keep the real publication fence raised through at least one retry.
    tokio::time::sleep(Duration::from_millis(450)).await;
    let current = list(http).await;
    let runs = current["runs"].as_array().unwrap();
    let row = runs
        .iter()
        .find(|row| row["id"] == run.to_string())
        .unwrap();
    assert_eq!(row["state"]["phase"], "running");
    assert!(fixture.received().is_empty());
    drop(publishing);

    assert_eq!(reported(http, run).await["state"]["kind"], "sent");
    assert_eq!(fixture.received(), b"still the same pane\r");
    fixture.http.finish().await;
}

#[tokio::test]
async fn schedule_agent_suppresses_enter_when_the_same_agent_draws_an_approval() {
    let fixture = ScheduledPaneFixture::new().await;
    let http = &fixture.http;
    fixture.show_composer().await;
    let session = SessionId::parse("schedule-physical-approval").unwrap();
    let body = "scheduled composer text";
    let job = create(http, agent_draft(fixture.pane, body)).await;

    fixture.waiting(&session, "redraw-body", true).await;
    let sent = accepted(manual(http, job)).await;
    super::tests::until(|| fixture.received() == body.as_bytes()).await;
    fixture.redraw_body().await;
    assert_eq!(reported(http, sent).await["state"]["kind"], "sent");
    let mut input = body.as_bytes().to_vec();
    input.push(b'\r');
    assert_eq!(fixture.received(), input);

    fixture.show_composer().await;
    fixture
        .waiting(&session, "same-agent-approval", false)
        .await;
    let blocked = accepted(manual(http, job)).await;
    input.extend_from_slice(body.as_bytes());
    super::tests::until(|| fixture.received() == input).await;
    fixture.show_blocker().await;
    let row = reported(http, blocked).await;
    assert_eq!(row["state"]["kind"], "unknown", "{row}");
    assert_eq!(fixture.received(), input);
    fixture.http.finish().await;
}
