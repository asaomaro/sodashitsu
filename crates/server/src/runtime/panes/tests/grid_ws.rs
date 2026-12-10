use super::{pane_question_ws::Socket, *};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::time::Duration;

async fn physical_grid(f: &AgentHttpFixture, socket: &mut Socket) -> String {
    let path = f.root.join(format!("grid-{}", Uuid::new_v4()));
    let command = format!("stty size > '{}';\n", path.display());
    let reply=socket.call("pane_input",Some(json!({"pane_id":f.pane,"run_id":f.run,"data_base64":URL_SAFE_NO_PAD.encode(command)}))).await;
    assert!(reply.get("error").is_none(), "{reply}");
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(text) = std::fs::read_to_string(&path) {
                if !text.trim().is_empty() {
                    break text.trim().to_string();
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}
fn request(f: &AgentHttpFixture, id: Uuid, operation: &str, geometry: Option<Value>) -> Value {
    let mut value = json!({"pane_id":f.pane,"run_id":f.run,"lease_id":id,"operation":operation});
    if let Some(geometry) = geometry {
        value["geometry"] = geometry;
    }
    value
}
fn size(cols: u16, rows: u16) -> Value {
    json!({"cols":cols,"rows":rows,"pixel_width":0,"pixel_height":0})
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn grid_lease_serializes_real_pty_and_restores_deferred_and_disconnect() {
    let f = AgentHttpFixture::with_shell().await;
    let mut owner = Socket::open(&f, &f.cookie).await;
    let mut other = Socket::open(&f, &f.cookie).await;
    let baseline = physical_grid(&f, &mut owner).await;
    let id = Uuid::new_v4();
    let other_id = Uuid::new_v4();
    let acquired = owner
        .call(
            "pane_grid",
            Some(request(&f, id, "acquire", Some(size(90, 30)))),
        )
        .await;
    assert_eq!(acquired["result"]["status"], "acquired", "{acquired}");
    assert_eq!(physical_grid(&f, &mut owner).await, "30 90");
    let updated = owner
        .call(
            "pane_grid",
            Some(request(&f, id, "update", Some(size(92, 31)))),
        )
        .await;
    assert_eq!(updated["result"]["status"], "updated", "{updated}");
    assert_eq!(physical_grid(&f, &mut owner).await, "31 92");
    let first_release = owner
        .call("pane_grid", Some(request(&f, id, "release", None)))
        .await;
    assert_eq!(
        first_release["result"]["status"], "released",
        "{first_release}"
    );
    assert_eq!(physical_grid(&f, &mut owner).await, baseline);
    let acquired = owner
        .call(
            "pane_grid",
            Some(request(&f, id, "acquire", Some(size(90, 30)))),
        )
        .await;
    assert_eq!(acquired["result"]["status"], "acquired", "{acquired}");
    let mut bad = request(&f, id, "update", Some(size(93, 31)));
    bad["extra"] = json!(true);
    assert!(
        owner
            .call("pane_grid", Some(bad))
            .await
            .get("error")
            .is_some()
    );
    let busy = other
        .call(
            "pane_grid",
            Some(request(&f, other_id, "acquire", Some(size(70, 20)))),
        )
        .await;
    assert_eq!(busy["result"]["status"], "busy", "{busy}");
    let wrong = other
        .call("pane_grid", Some(request(&f, id, "release", None)))
        .await;
    assert_eq!(wrong["result"]["status"], "stale", "{wrong}");
    let response = f
        .client
        .post(format!("{}/api/v1/panes/{}/resize", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", &other.id)
        .header("soda-run-id", f.run.to_string())
        .json(&size(100, 32))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"resized":false,"deferred":true})
    );
    assert_eq!(physical_grid(&f, &mut owner).await, "30 90");
    let released = owner
        .call("pane_grid", Some(request(&f, id, "release", None)))
        .await;
    assert_eq!(released["result"]["status"], "released", "{released}");
    assert_eq!(physical_grid(&f, &mut owner).await, "32 100");
    let reacquired = owner
        .call(
            "pane_grid",
            Some(request(&f, id, "acquire", Some(size(80, 25)))),
        )
        .await;
    assert_eq!(reacquired["result"]["status"], "acquired", "{reacquired}");
    assert_eq!(physical_grid(&f, &mut owner).await, "25 80");
    owner.close().await;
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if physical_grid(&f, &mut other).await == "32 100" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap();
    let after = other
        .call(
            "pane_grid",
            Some(request(&f, other_id, "acquire", Some(size(72, 22)))),
        )
        .await;
    assert_eq!(after["result"]["status"], "acquired", "{after}");
    let released = other
        .call("pane_grid", Some(request(&f, other_id, "release", None)))
        .await;
    assert_eq!(released["result"]["status"], "released", "{released}");
    assert_eq!(physical_grid(&f, &mut other).await, "32 100");
    assert!(!baseline.is_empty());
    other.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn disconnected_deferred_owner_falls_back_to_actual_acquire_baseline() {
    let f = AgentHttpFixture::with_shell().await;
    let mut owner = Socket::open(&f, &f.cookie).await;
    let other_cookie = pane_question_ws::another_cookie(&f).await;
    let ordinary = Socket::open(&f, &other_cookie).await;
    let baseline = physical_grid(&f, &mut owner).await;
    let id = Uuid::new_v4();
    let first = owner
        .call(
            "pane_grid",
            Some(request(&f, id, "acquire", Some(size(93, 29)))),
        )
        .await;
    assert_eq!(first["result"]["status"], "acquired");
    let generation = first["result"]["generation"].clone();
    let repeat = owner
        .call(
            "pane_grid",
            Some(request(&f, id, "acquire", Some(size(93, 29)))),
        )
        .await;
    assert_eq!(repeat["result"]["status"], "acquired");
    assert_eq!(repeat["result"]["generation"], generation);
    let other_id = Uuid::new_v4();
    let busy = owner
        .call(
            "pane_grid",
            Some(request(&f, other_id, "acquire", Some(size(95, 31)))),
        )
        .await;
    assert_eq!(busy["result"]["status"], "busy");
    let response = f
        .client
        .post(format!("{}/api/v1/panes/{}/resize", f.server.url(), f.pane))
        .header("cookie", &other_cookie)
        .header("soda-connection-id", &ordinary.id)
        .header("soda-run-id", f.run.to_string())
        .json(&size(101, 33))
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"resized":false,"deferred":true})
    );
    let logout = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &other_cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    ordinary.close().await;
    let release = owner
        .call("pane_grid", Some(request(&f, id, "release", None)))
        .await;
    assert_eq!(release["result"]["status"], "released");
    assert_eq!(physical_grid(&f, &mut owner).await, baseline);
    owner.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unrenewed_grid_expires_and_restores_baseline_without_disconnect() {
    let f = AgentHttpFixture::with_shell().await;
    let mut owner = Socket::open(&f, &f.cookie).await;
    let mut other = Socket::open(&f, &f.cookie).await;
    let baseline = physical_grid(&f, &mut owner).await;
    let id = Uuid::new_v4();
    let acquired = owner
        .call(
            "pane_grid",
            Some(request(&f, id, "acquire", Some(size(96, 26)))),
        )
        .await;
    assert_eq!(acquired["result"]["status"], "acquired");
    assert_eq!(physical_grid(&f, &mut owner).await, "26 96");
    // The connection remains open, but the lease has no renewal for its full 30s lifetime.
    tokio::time::sleep(Duration::from_secs(31)).await;
    assert_eq!(physical_grid(&f, &mut other).await, baseline);
    let acquired = other
        .call(
            "pane_grid",
            Some(request(&f, Uuid::new_v4(), "acquire", Some(size(80, 24)))),
        )
        .await;
    assert_eq!(acquired["result"]["status"], "acquired");
    owner.close().await;
    other.close().await;
    f.finish().await;
}
