use super::*;
use crate::runtime::{dropped_files::PauseAt, http::AgentHttpFixture};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::StreamExt;
use sodashitsu_protocol::dropped_file::{DIRECTORY, DropDirectory, MAX_BYTES, RECORD};
use std::{fs, path::PathBuf, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::client::IntoClientRequest};

const WAIT: Duration = Duration::from_secs(4);
const SAMPLE: &[u8] = b"\x00\xf8file\x00\n";
type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn management(f: &AgentHttpFixture) -> (Socket, String) {
    let mut request = format!("ws://{}/api/v1/ws", f.server.address())
        .into_client_request()
        .unwrap();
    for (name, value) in [
        ("cookie", f.cookie.as_str()),
        ("origin", f.server.url().as_str()),
        ("sec-websocket-protocol", "soda.v1"),
    ] {
        request.headers_mut().insert(name, value.parse().unwrap());
    }
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let frame = timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
    assert_eq!(welcome["event"], "welcome");
    (socket, welcome["connection_id"].as_str().unwrap().into())
}

fn endpoint(f: &AgentHttpFixture) -> String {
    format!("/api/v1/panes/{}/dropped-file", f.pane)
}

fn send(
    f: &AgentHttpFixture,
    connection: &str,
    run: &str,
    name: &str,
    length: u64,
) -> reqwest::RequestBuilder {
    f.client
        .post(format!("{}{}", f.server.url(), endpoint(f)))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", connection)
        .header("soda-run-id", run)
        .header("soda-file-name", URL_SAFE_NO_PAD.encode(name))
        .header("soda-file-length", length.to_string())
}

async fn valid(f: &AgentHttpFixture, connection: &str) -> reqwest::Response {
    send(
        f,
        connection,
        &f.run.to_string(),
        "note.txt",
        SAMPLE.len() as u64,
    )
    .body(SAMPLE)
    .send()
    .await
    .unwrap()
}

async fn error(response: reqwest::Response, status: StatusCode, code: &str) {
    assert_eq!(response.status(), status);
    let body: serde_json::Value = response.json().await.unwrap();
    assert_eq!(body, json!({"error": {"code": code}}));
}

fn saved_count(f: &AgentHttpFixture) -> usize {
    fs::read_dir(f.config.state_dir.join(DIRECTORY))
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.path().join(RECORD).is_file())
        .filter(|entry| DropDirectory::parse(&entry.file_name().to_string_lossy()).is_ok())
        .count()
}

async fn partial(f: &AgentHttpFixture, connection: &str, declared: u64) -> TcpStream {
    let mut stream = TcpStream::connect(f.server.address()).await.unwrap();
    let headers = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\nSoda-Connection-Id: {}\r\nSoda-Run-Id: {}\r\nSoda-File-Name: {}\r\nSoda-File-Length: {}\r\nContent-Length: {}\r\n\r\n",
        endpoint(f),
        f.server.address(),
        f.cookie,
        connection,
        f.run,
        URL_SAFE_NO_PAD.encode("partial.dat"),
        declared,
        declared,
    );
    stream.write_all(headers.as_bytes()).await.unwrap();
    stream.write_all(SAMPLE).await.unwrap();
    stream
}

async fn starts_with_status(stream: &mut TcpStream, expected: &[u8; 12]) {
    let mut response = [0; 12];
    timeout(WAIT, stream.read_exact(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&response, expected);
}

async fn occupied(f: &AgentHttpFixture, receiving: bool) {
    timeout(WAIT, async {
        while f.server.shared.dropped_files.receiving() != receiving {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropped_file_preserves_content_and_rejects_invalid_metadata_before_admission() {
    let f = AgentHttpFixture::new().await;
    let (_screen, connection) = management(&f).await;
    let run = f.run.to_string();
    let bytes: Vec<u8> = (0..=255).cycle().take(140_003).collect();
    let length = bytes.len() as u64;
    let response = send(&f, &connection, &run, "報告/2026?.txt", length)
        .body(bytes.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let payload: serde_json::Value = response.json().await.unwrap();
    let path = PathBuf::from(payload["path"].as_str().unwrap());
    assert!(path.starts_with(f.config.state_dir.join(DIRECTORY)));
    assert_eq!(path.file_name().unwrap(), "報告_2026_.txt");
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(
        send(&f, &connection, &run, "empty", 0)
            .body("")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::CREATED
    );
    error(
        send(&f, &connection, &run, "large", MAX_BYTES + 1)
            .body("")
            .send()
            .await
            .unwrap(),
        StatusCode::PAYLOAD_TOO_LARGE,
        "dropped_file_limit",
    )
    .await;
    error(
        send(&f, &connection, &run, "short", 3)
            .body(SAMPLE)
            .send()
            .await
            .unwrap(),
        StatusCode::BAD_REQUEST,
        "dropped_file_invalid",
    )
    .await;
    error(
        send(&f, &connection, &run, "origin", 0)
            .header("origin", "http://example.com")
            .body("")
            .send()
            .await
            .unwrap(),
        StatusCode::FORBIDDEN,
        "origin_or_host_rejected",
    )
    .await;
    let no_socket = f
        .client
        .post(format!("{}{}", f.server.url(), endpoint(&f)))
        .header("cookie", &f.cookie)
        .body(SAMPLE)
        .send()
        .await
        .unwrap();
    error(
        no_socket,
        StatusCode::UNAUTHORIZED,
        "authentication_required",
    )
    .await;
    let foreign_login = f
        .client
        .post(format!("{}/api/v1/login", f.server.url()))
        .json(&json!({"token": f.token.expose()}))
        .send()
        .await
        .unwrap();
    let foreign_cookie = foreign_login.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    assert_ne!(foreign_cookie, f.cookie);
    let response = f
        .client
        .post(format!("{}{}", f.server.url(), endpoint(&f)))
        .header("cookie", foreign_cookie)
        .header("soda-connection-id", &connection)
        .header("soda-run-id", &run)
        .header("soda-file-name", URL_SAFE_NO_PAD.encode("foreign.txt"))
        .header("soda-file-length", "0")
        .body("")
        .send()
        .await
        .unwrap();
    error(
        response,
        StatusCode::UNAUTHORIZED,
        "authentication_required",
    )
    .await;
    assert_eq!(saved_count(&f), 2);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropped_file_idle_cancels_partial_body_and_releases_the_single_slot() {
    let f = AgentHttpFixture::new().await;
    let (_screen, connection) = management(&f).await;
    let (_other_screen, other) = management(&f).await;
    f.server
        .shared
        .dropped_files
        .override_deadlines(Duration::from_secs(2), Duration::from_millis(500));
    let mut stream = partial(&f, &connection, MAX_BYTES).await;
    occupied(&f, true).await;
    error(
        valid(&f, &other).await,
        StatusCode::TOO_MANY_REQUESTS,
        "dropped_file_busy",
    )
    .await;
    starts_with_status(&mut stream, b"HTTP/1.1 408").await;
    occupied(&f, false).await;
    assert_eq!(saved_count(&f), 0);
    assert_eq!(valid(&f, &other).await.status(), StatusCode::CREATED);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropped_file_whole_receive_deadline_applies_even_with_recent_data() {
    let f = AgentHttpFixture::new().await;
    let (_screen, connection) = management(&f).await;
    f.server
        .shared
        .dropped_files
        .override_deadlines(Duration::from_millis(400), Duration::from_secs(2));
    let mut stream = partial(&f, &connection, 1000).await;
    occupied(&f, true).await;
    stream.write_all(SAMPLE).await.unwrap();
    starts_with_status(&mut stream, b"HTTP/1.1 408").await;
    assert!(!f.server.shared.dropped_files.receiving());
    assert_eq!(saved_count(&f), 0);
    assert_eq!(valid(&f, &connection).await.status(), StatusCode::CREATED);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropped_file_stopping_the_run_revokes_the_body_and_a_restart_requires_its_new_id() {
    let f = AgentHttpFixture::new().await;
    let (_screen, connection) = management(&f).await;
    let mut stream = partial(&f, &connection, 1000).await;
    occupied(&f, true).await;
    let pane = format!("{}/api/v1/panes/{}", f.server.url(), f.pane);
    f.client
        .post(format!("{pane}/stop"))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", &connection)
        .header("soda-run-id", f.run.to_string())
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    starts_with_status(&mut stream, b"HTTP/1.1 409").await;
    occupied(&f, false).await;
    assert_eq!(saved_count(&f), 0);
    f.client
        .post(format!("{pane}/start"))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let status: serde_json::Value = f
        .client
        .get(format!("{pane}/status"))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    error(
        valid(&f, &connection).await,
        StatusCode::CONFLICT,
        "run_changed",
    )
    .await;
    assert_eq!(
        send(
            &f,
            &connection,
            status["run_id"].as_str().unwrap(),
            "new.txt",
            SAMPLE.len() as u64
        )
        .body(SAMPLE)
        .send()
        .await
        .unwrap()
        .status(),
        StatusCode::CREATED
    );
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropped_file_physical_disconnect_around_publication_never_returns_a_path() {
    let f = AgentHttpFixture::new().await;
    let (_other_screen, other) = management(&f).await;
    for (point, count) in [(PauseAt::BeforeRename, 0), (PauseAt::AfterPublish, 1)] {
        let (mut screen, original) = management(&f).await;
        let (paused, release) = f.server.shared.dropped_files.pause_next(point);
        let request = send(
            &f,
            &original,
            &f.run.to_string(),
            "gate.dat",
            SAMPLE.len() as u64,
        )
        .body(SAMPLE);
        let response = tokio::spawn(async move { request.send().await.unwrap() });
        timeout(WAIT, paused).await.unwrap().unwrap();
        screen.close(None).await.unwrap();
        drop(screen);
        // The management connection may close while the persistence worker is still held.
        let mut headers = HeaderMap::new();
        headers.insert("cookie", f.cookie.parse().unwrap());
        let secret = session(&headers, &f.server.shared).unwrap();
        let id = original.parse().unwrap();
        timeout(WAIT, async {
            while f
                .server
                .shared
                .clients
                .connection(&f.server.shared.auth, secret.clone(), id)
                .is_ok()
            {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .unwrap();
        // The disconnected request cannot release the shared slot while the worker is paused.
        assert_eq!(
            valid(&f, &other).await.status(),
            StatusCode::TOO_MANY_REQUESTS
        );
        release.send(()).unwrap();
        error(
            timeout(WAIT, response).await.unwrap().unwrap(),
            StatusCode::UNAUTHORIZED,
            "authentication_required",
        )
        .await;
        occupied(&f, false).await;
        assert_eq!(saved_count(&f), count);
    }
    assert_eq!(valid(&f, &other).await.status(), StatusCode::CREATED);
    assert_eq!(saved_count(&f), 2);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropped_file_unsettled_worker_returns_unknown_but_keeps_slot() {
    let f = AgentHttpFixture::new().await;
    let (_screen, connection) = management(&f).await;
    f.server
        .shared
        .dropped_files
        .override_worker_deadlines(Duration::from_millis(100), Duration::from_millis(80));
    let (paused, release) = f
        .server
        .shared
        .dropped_files
        .pause_next(PauseAt::AfterPublish);
    let request = send(
        &f,
        &connection,
        &f.run.to_string(),
        "slow.dat",
        SAMPLE.len() as u64,
    )
    .body(SAMPLE);
    let response = tokio::spawn(async move { request.send().await.unwrap() });
    timeout(WAIT, paused).await.unwrap().unwrap();
    let mut completion = f.server.shared.dropped_files.take_completion().unwrap();
    let early = timeout(Duration::from_secs(2), response).await;
    let pending = timeout(Duration::from_millis(50), completion.settled())
        .await
        .is_err();
    let busy = valid(&f, &connection).await.status();
    release.send(()).unwrap();
    let settled = timeout(WAIT, completion.settled()).await;
    let slot_released = !f.server.shared.dropped_files.receiving();
    occupied(&f, false).await;
    let response = match early {
        Ok(Ok(response)) => {
            let status = response.status();
            let body: serde_json::Value = response.json().await.unwrap();
            Some((status, body))
        }
        _ => None,
    };
    let recovered = valid(&f, &connection).await.status();
    f.finish().await;
    let (status, body) = response.expect("result must not wait indefinitely for settlement");
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body, json!({"error": {"code": "outcome_unknown"}}));
    assert!(pending, "completion arrived before worker settlement");
    assert_eq!(settled.unwrap(), Ok(()));
    assert!(
        slot_released,
        "completion arrived before the slot was released"
    );
    assert_eq!(busy, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(recovered, StatusCode::CREATED);
}
