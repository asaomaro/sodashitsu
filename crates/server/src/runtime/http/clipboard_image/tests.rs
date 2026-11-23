use super::*;
use crate::runtime::http::AgentHttpFixture;
use futures_util::StreamExt;
use std::{
    fs::{self, FileTimes},
    os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
    time::SystemTime,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::client::IntoClientRequest};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR";
const WAIT: Duration = Duration::from_secs(4);
type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn open(f: &AgentHttpFixture) -> (Socket, String) {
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
    let welcome = tokio::time::timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    assert_eq!(value["event"], "welcome");
    let id = value["connection_id"].as_str().unwrap().to_owned();
    (socket, id)
}

fn endpoint(f: &AgentHttpFixture) -> String {
    format!("/api/v1/panes/{}/clipboard-image", f.pane)
}

fn send(f: &AgentHttpFixture, connection: &str) -> reqwest::RequestBuilder {
    f.client
        .post(format!("{}{}", f.server.url(), endpoint(f)))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", connection)
}

async fn valid(f: &AgentHttpFixture, connection: &str) -> reqwest::Response {
    send(f, connection)
        .header("soda-run-id", f.run.to_string())
        .header("content-type", "image/png")
        .body(PNG)
        .send()
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn clipboard_images_save_only_for_the_current_normal_run_and_never_serve_bytes() {
    let f = AgentHttpFixture::new().await;
    let (mut screen, connection) = open(&f).await;
    let dir = f.config.state_dir.join("clipboard-images");
    assert!(!dir.exists());

    let missing = f
        .client
        .post(format!("{}{}", f.server.url(), endpoint(&f)))
        .body(PNG)
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
    let stale = send(&f, &connection)
        .header(
            "soda-run-id",
            sodashitsu_domain::new_id().unwrap().to_string(),
        )
        .header("content-type", "image/png")
        .body(PNG)
        .send()
        .await
        .unwrap();
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    let format = send(&f, &connection)
        .header("soda-run-id", f.run.to_string())
        .header("content-type", "image/webp")
        .body(PNG)
        .send()
        .await
        .unwrap();
    assert_eq!(format.status(), StatusCode::BAD_REQUEST);
    assert!(!dir.exists());

    let saved = valid(&f, &connection).await;
    assert_eq!(saved.status(), StatusCode::CREATED);
    assert_eq!(saved.headers()["cache-control"], "no-store");
    let response: serde_json::Value = saved.json().await.unwrap();
    let file = std::path::PathBuf::from(response["path"].as_str().unwrap());
    assert_eq!(file.parent().unwrap(), dir);
    assert_eq!(file.extension().unwrap(), "png");
    assert_eq!(fs::read(&file).unwrap(), PNG);
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    let unavailable = f
        .client
        .get(format!(
            "{}/clipboard-images/{}",
            f.server.url(),
            file.file_name().unwrap().to_str().unwrap()
        ))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(unavailable.status(), StatusCode::NOT_FOUND);
    screen.close(None).await.unwrap();
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn clipboard_images_cancel_incomplete_bodies_on_screen_disconnect_and_release_capacity() {
    let f = AgentHttpFixture::new().await;
    let (mut screen, original) = open(&f).await;
    let (mut other_screen, other) = open(&f).await;
    let mut stream = TcpStream::connect(f.server.address()).await.unwrap();
    let headers = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\nSoda-Connection-Id: {}\r\nSoda-Run-Id: {}\r\nContent-Type: image/png\r\nContent-Length: 4096\r\n\r\n",
        endpoint(&f),
        f.server.address(),
        f.cookie,
        original,
        f.run,
    );
    stream.write_all(headers.as_bytes()).await.unwrap();
    stream.write_all(PNG).await.unwrap();
    tokio::time::timeout(WAIT, async {
        while f.server.shared.clipboard_images.available_for_test() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let busy = valid(&f, &other).await;
    assert_eq!(busy.status(), StatusCode::TOO_MANY_REQUESTS);
    screen.close(None).await.unwrap();
    drop(screen);
    let mut response = [0; 1024];
    let read = tokio::time::timeout(WAIT, stream.read(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert!(
        std::str::from_utf8(&response[..read])
            .unwrap()
            .starts_with("HTTP/1.1 401")
    );
    assert!(!f.config.state_dir.join("clipboard-images").exists());
    let recovered = valid(&f, &other).await;
    assert_eq!(recovered.status(), StatusCode::CREATED);
    other_screen.close(None).await.unwrap();
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn clipboard_images_cancel_the_old_run_without_disconnecting_the_screen() {
    let f = AgentHttpFixture::new().await;
    let (mut screen, connection) = open(&f).await;
    let reading = f
        .server
        .shared
        .clipboard_images
        .observe_next_body_for_test();
    let mut stream = TcpStream::connect(f.server.address()).await.unwrap();
    let headers = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\nSoda-Connection-Id: {}\r\nSoda-Run-Id: {}\r\nContent-Type: image/png\r\nContent-Length: 4096\r\n\r\n",
        endpoint(&f),
        f.server.address(),
        f.cookie,
        connection,
        f.run,
    );
    stream.write_all(headers.as_bytes()).await.unwrap();
    stream.write_all(PNG).await.unwrap();
    tokio::time::timeout(WAIT, reading).await.unwrap().unwrap();
    let pane_url = format!("{}/api/v1/panes/{}", f.server.url(), f.pane);
    let stopped: serde_json::Value = f
        .client
        .post(format!("{pane_url}/stop"))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", &connection)
        .header("soda-run-id", f.run.to_string())
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(stopped["exit"]["leader_reaped"], true);
    let mut response = [0; b"HTTP/1.1 409".len()];
    tokio::time::timeout(WAIT, stream.read_exact(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&response, b"HTTP/1.1 409");
    assert!(!f.config.state_dir.join("clipboard-images").exists());

    let started: serde_json::Value = f
        .client
        .post(format!("{pane_url}/start"))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(started["started"], true);
    let current: serde_json::Value = f
        .client
        .get(format!("{pane_url}/status"))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let run = current["run_id"].as_str().unwrap();
    assert_ne!(run, f.run.to_string());
    assert_eq!(valid(&f, &connection).await.status(), StatusCode::CONFLICT);
    let current = send(&f, &connection)
        .header("soda-run-id", run)
        .header("content-type", "image/png")
        .body(PNG)
        .send()
        .await
        .unwrap();
    assert_eq!(current.status(), StatusCode::CREATED);
    screen.close(None).await.unwrap();
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn clipboard_images_enforce_the_binary_body_limit_and_keep_the_slot_available() {
    let f = AgentHttpFixture::new().await;
    let (mut screen, connection) = open(&f).await;
    let send = || {
        send(&f, &connection)
            .header("soda-run-id", f.run.to_string())
            .header("content-type", "image/png")
    };
    let mut bytes = vec![0u8; MAX_IMAGE_BYTES];
    bytes[..PNG.len()].copy_from_slice(PNG);
    let mut stream = TcpStream::connect(f.server.address()).await.unwrap();
    let headers = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\nSoda-Connection-Id: {}\r\nSoda-Run-Id: {}\r\nContent-Type: image/png\r\nContent-Length: {}\r\n\r\n",
        endpoint(&f),
        f.server.address(),
        f.cookie,
        connection,
        f.run,
        MAX_IMAGE_BYTES + 1,
    );
    // The receiver should reject this declaration without waiting for any bytes.
    // Sending all 16 MiB on an already rejected request can race the TCP close.
    stream.write_all(headers.as_bytes()).await.unwrap();
    let mut status = [0; b"HTTP/1.1 413".len()];
    tokio::time::timeout(WAIT, stream.read_exact(&mut status))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&status, b"HTTP/1.1 413");
    drop(stream);
    assert!(!f.config.state_dir.join("clipboard-images").exists());
    let saved = send().body(bytes).send().await.unwrap();
    assert_eq!(saved.status(), StatusCode::CREATED);
    let saved: serde_json::Value = saved.json().await.unwrap();
    let path = saved["path"].as_str().unwrap();
    assert_eq!(fs::metadata(path).unwrap().len(), MAX_IMAGE_BYTES as u64);
    assert!(f.server.shared.clipboard_images.available_for_test());
    screen.close(None).await.unwrap();
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn clipboard_images_ignore_foreign_entries_and_reclaim_expired_generated_images_on_restart() {
    let f = AgentHttpFixture::new().await;
    let (mut screen, connection) = open(&f).await;
    let saved = valid(&f, &connection).await;
    assert_eq!(saved.status(), StatusCode::CREATED);
    let saved: serde_json::Value = saved.json().await.unwrap();
    let file = std::path::PathBuf::from(saved["path"].as_str().unwrap());
    let directory = file.parent().unwrap();
    let outside = f.root.join("outside-image");
    fs::write(&outside, b"out of namespace").unwrap();
    let alias = directory.join(format!(
        "soda-image-{}.png",
        sodashitsu_domain::new_id().unwrap()
    ));
    symlink(&outside, &alias).unwrap();
    let foreign = directory.join("unrelated");
    fs::write(&foreign, b"keep").unwrap();
    let prepared = directory.join(".soda-tmp-00000000000000000000000000000001");
    fs::DirBuilder::new().mode(0o700).create(&prepared).unwrap();
    fs::write(prepared.join("data"), PNG).unwrap();
    fs::set_permissions(prepared.join("data"), fs::Permissions::from_mode(0o600)).unwrap();
    let mixed = directory.join(".soda-tmp-00000000000000000000000000000002");
    fs::DirBuilder::new().mode(0o700).create(&mixed).unwrap();
    fs::write(mixed.join("extra"), b"keep nearby").unwrap();
    symlink(&outside, mixed.join("data")).unwrap();
    let alias_stage = directory.join(".soda-tmp-00000000000000000000000000000003");
    symlink(&mixed, &alias_stage).unwrap();
    fs::File::open(&file)
        .unwrap()
        .set_times(
            FileTimes::new().set_modified(SystemTime::now() - Duration::from_secs(25 * 3600)),
        )
        .unwrap();
    screen.close(None).await.unwrap();
    assert!(f.server.shutdown().await.unwrap().complete);
    let restarted = crate::runtime::Server::start(f.config.clone())
        .await
        .unwrap();
    assert!(!file.exists());
    assert_eq!(fs::read(&outside).unwrap(), b"out of namespace");
    assert!(
        fs::symlink_metadata(&alias)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(&foreign).unwrap(), b"keep");
    assert!(
        !prepared.exists(),
        "abandoned atomic staging must be reclaimed"
    );
    assert_eq!(fs::read(mixed.join("extra")).unwrap(), b"keep nearby");
    assert!(
        fs::symlink_metadata(mixed.join("data"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        fs::symlink_metadata(&alias_stage)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(restarted.shutdown().await.unwrap().complete);
    fs::remove_dir_all(f.root).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn clipboard_images_refuse_publication_if_the_held_lease_is_replaced() {
    let f = AgentHttpFixture::new().await;
    let (mut screen, connection) = open(&f).await;
    let (entered, release) = f
        .server
        .shared
        .clipboard_images
        .pause_next_commit_for_test();
    let upload = send(&f, &connection)
        .header("soda-run-id", f.run.to_string())
        .header("content-type", "image/png")
        .body(PNG)
        .send();
    let pending = tokio::spawn(upload);
    tokio::time::timeout(WAIT, entered).await.unwrap().unwrap();
    let lock = f.config.state_dir.join("server.lock");
    let held = f.config.state_dir.join("old-lock");
    fs::rename(&lock, &held).unwrap();
    fs::write(&lock, b"replacement lease").unwrap();
    fs::set_permissions(&lock, fs::Permissions::from_mode(0o600)).unwrap();
    release.send(()).unwrap();
    let response = pending.await.unwrap().unwrap();
    let entries = fs::read_dir(f.config.state_dir.join("clipboard-images"))
        .unwrap()
        .count();
    let replacement = fs::read(&lock).unwrap();
    fs::rename(held, lock).unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(entries, 0);
    assert_eq!(replacement, b"replacement lease");
    screen.close(None).await.unwrap();
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn clipboard_images_refuse_a_replaced_or_public_storage_directory() {
    let f = AgentHttpFixture::new().await;
    let (mut screen, connection) = open(&f).await;
    let directory = f.config.state_dir.join("clipboard-images");
    let outside = f.root.join("outside");
    fs::create_dir(&outside).unwrap();
    symlink(&outside, &directory).unwrap();
    assert_eq!(
        valid(&f, &connection).await.status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    fs::remove_file(&directory).unwrap();
    fs::create_dir(&directory).unwrap();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        valid(&f, &connection).await.status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 0);
    screen.close(None).await.unwrap();
    f.finish().await;
}

#[tokio::test]
async fn clipboard_image_remote_staging_is_not_available_on_a_local_management_socket() {
    use futures_util::SinkExt;
    use tokio_tungstenite::tungstenite::Message;

    let fixture = AgentHttpFixture::new().await;
    let (mut screen, _) = open(&fixture).await;
    let request = serde_json::json!({
        "id": 1, "method": "clipboard_image_begin",
        "params": {
            "workspace_id": fixture.workspace, "pane_id": fixture.pane, "run_id": fixture.run,
            "mime": "image/png", "size": PNG.len(),
        }
    });
    screen
        .send(Message::Text(request.to_string().into()))
        .await
        .unwrap();
    let reply = tokio::time::timeout(WAIT, screen.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let reply: serde_json::Value = serde_json::from_str(reply.to_text().unwrap()).unwrap();
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["error"]["code"], "authentication_required");
    assert!(fixture.server.shared.clipboard_images.available_for_test());
    drop(screen);
    fixture.finish().await;
}
