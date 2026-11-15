#![cfg(all(feature = "runtime", target_os = "linux"))]
use futures_util::{SinkExt, StreamExt};
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use sodashitsu_server::{
    auth::Secret,
    runtime::{Config, Error, Server, ServerHandle},
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest},
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        use std::os::unix::fs::DirBuilderExt;
        let root = std::env::temp_dir().join(format!(
            "soda-native-server-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        Self(root)
    }
    fn state(&self) -> PathBuf {
        self.0.join("state")
    }
    fn config(&self) -> Config {
        Config {
            state_dir: self.state(),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn client() -> Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(8))
        .http1_only()
        .build()
        .unwrap()
}
fn write_private(path: &Path, data: &[u8]) {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap()
        .write_all(data)
        .unwrap();
}
async fn login(server: &ServerHandle, token: &Secret) -> String {
    let response = client()
        .post(format!("{}/api/v1/login", server.url()))
        .json(&json!({"token":token.expose()}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let header = response.headers()["set-cookie"].to_str().unwrap();
    assert!(header.contains("HttpOnly") && header.contains("SameSite=Strict"));
    header.split(';').next().unwrap().to_owned()
}
async fn state(server: &ServerHandle, cookie: &str) -> Value {
    let response = client()
        .get(format!("{}/api/v1/state", server.url()))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    response.json().await.unwrap()
}
async fn websocket(
    server: &ServerHandle,
    cookie: &str,
) -> WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>> {
    let mut request = format!("ws://{}/api/v1/ws", server.address())
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("cookie", cookie.parse().unwrap());
    request
        .headers_mut()
        .insert("origin", server.url().parse().unwrap());
    request
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    let (mut socket, response) = tokio_tungstenite::connect_async(request).await.unwrap();
    assert_eq!(response.headers()["sec-websocket-protocol"], "soda.v1");
    let welcome = socket.next().await.unwrap().unwrap().into_text().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&welcome).unwrap()["event"],
        "welcome"
    );
    socket
}

#[tokio::test]
async fn real_http_ws_logout_and_private_native_state() {
    use std::os::unix::fs::PermissionsExt;
    let temp = Temp::new();
    let mut server = Server::start(temp.config()).await.unwrap();
    let token = server.take_initial_token().unwrap();
    assert!(server.take_initial_token().is_none());
    let response = client()
        .get(format!("{}/api/v1/state", server.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let cookie = login(&server, &token).await;
    let snapshot = state(&server, &cookie).await;
    assert_eq!(snapshot["schema_version"], 1);
    assert_eq!(snapshot["snapshot"]["workspaces"], json!([]));
    let mut socket = websocket(&server, &cookie).await;
    socket
        .send(Message::Text(
            json!({"id":7,"method":"state_read"}).to_string().into(),
        ))
        .await
        .unwrap();
    let reply = socket.next().await.unwrap().unwrap().into_text().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&reply).unwrap(),
        json!({"id":7,"result":snapshot})
    );
    let response = client()
        .post(format!("{}/api/v1/logout", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        response.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    let closed = tokio::time::timeout(Duration::from_secs(3), socket.next())
        .await
        .unwrap();
    assert!(matches!(closed, Some(Ok(Message::Close(_))) | None));
    assert_eq!(
        client()
            .get(format!("{}/api/v1/state", server.url()))
            .header("cookie", &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let stored = std::fs::read_to_string(temp.state().join("auth.json")).unwrap();
    assert!(!stored.contains(token.expose()));
    assert!(!stored.contains(cookie.split_once('=').unwrap().1));
    for path in [
        temp.state(),
        temp.state().join("auth.json"),
        temp.state().join("session.json"),
        temp.state().join("server.lock"),
    ] {
        assert_eq!(
            std::fs::metadata(path).unwrap().permissions().mode() & 0o077,
            0
        );
    }
    assert!(server.shutdown().await.unwrap().complete);
}

#[tokio::test]
async fn native_uuid_restart_and_offline_credential_rotation() {
    use sodashitsu_domain::{SessionDocument, Snapshot, Workspace};
    use std::os::unix::fs::DirBuilderExt;
    let temp = Temp::new();
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(temp.state())
        .unwrap();
    let mut snapshot = Snapshot::empty(42);
    snapshot
        .workspaces
        .push(Workspace::single(temp.0.to_str().unwrap().into(), "/bin/sh".into()).unwrap());
    let document = SessionDocument::new(snapshot).unwrap();
    let bytes = document.to_json().unwrap();
    write_private(&temp.state().join("session.json"), &bytes);
    let mut first = Server::start(temp.config()).await.unwrap();
    let token = first.take_initial_token().unwrap();
    let cookie = login(&first, &token).await;
    let expected = state(&first, &cookie).await;
    first.shutdown().await.unwrap();
    let mut second = Server::start(temp.config()).await.unwrap();
    assert!(second.take_initial_token().is_none());
    assert_eq!(state(&second, &cookie).await, expected);
    second.shutdown().await.unwrap();
    let new_token = Server::reset_token(temp.state()).await.unwrap();
    assert_ne!(token, new_token);
    assert_eq!(
        std::fs::read(temp.state().join("session.json")).unwrap(),
        bytes
    );
    let third = Server::start(temp.config()).await.unwrap();
    assert_eq!(
        client()
            .get(format!("{}/api/v1/state", third.url()))
            .header("cookie", cookie)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        client()
            .post(format!("{}/api/v1/login", third.url()))
            .json(&json!({"token":token.expose()}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let cookie = login(&third, &new_token).await;
    assert_eq!(state(&third, &cookie).await, expected);
    third.shutdown().await.unwrap();
}

#[tokio::test]
async fn duplicate_owner_and_drop_keep_normal_process_ownership() {
    let temp = Temp::new();
    let first = Server::start(temp.config()).await.unwrap();
    let before = std::fs::read(temp.state().join("auth.json")).unwrap();
    assert_eq!(
        Server::start(temp.config()).await.unwrap_err(),
        Error::StateInUse
    );
    assert_eq!(
        Server::reset_token(temp.state()).await.unwrap_err(),
        Error::StateInUse
    );
    assert_eq!(
        std::fs::read(temp.state().join("auth.json")).unwrap(),
        before
    );
    drop(first);
    let second = tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            match Server::start(temp.config()).await {
                Ok(server) => break server,
                Err(Error::StateInUse) => tokio::time::sleep(Duration::from_millis(5)).await,
                Err(error) => panic!("{error}"),
            }
        }
    })
    .await
    .unwrap();
    second.shutdown().await.unwrap();
}

#[tokio::test]
async fn invalid_current_files_permissions_and_symlinks_are_never_repaired() {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};
    for name in ["auth.json", "session.json"] {
        let temp = Temp::new();
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(temp.state())
            .unwrap();
        let bytes = br#"{"schema_version":999,"do_not_replace":"present"}"#;
        let path = temp.state().join(name);
        write_private(&path, bytes);
        assert!(Server::start(temp.config()).await.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
    let temp = Temp::new();
    let first = Server::start(temp.config()).await.unwrap();
    first.shutdown().await.unwrap();
    let auth = temp.state().join("auth.json");
    let bytes = std::fs::read(&auth).unwrap();
    std::fs::set_permissions(&auth, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(Server::start(temp.config()).await.is_err());
    assert_eq!(std::fs::read(&auth).unwrap(), bytes);
    std::fs::set_permissions(&auth, std::fs::Permissions::from_mode(0o600)).unwrap();
    let external = temp.0.join("outside");
    std::fs::rename(&auth, &external).unwrap();
    symlink(&external, &auth).unwrap();
    assert!(Server::start(temp.config()).await.is_err());
    assert_eq!(std::fs::read(&external).unwrap(), bytes);
}

#[tokio::test]
async fn host_origin_method_body_and_schema_are_rejected() {
    let temp = Temp::new();
    let mut server = Server::start(temp.config()).await.unwrap();
    let token = server.take_initial_token().unwrap();
    let http = client();
    let url = server.url();
    assert_eq!(
        http.get(format!("{url}/health"))
            .header("host", "attacker.test")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    for origin in ["null", "https://attacker.test", "http://localhost"] {
        assert_eq!(
            http.get(format!("{url}/health"))
                .header("origin", origin)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        http.get(format!("{url}/health?token=unused"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let response = http.post(format!("{url}/health")).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert!(response.headers().contains_key("allow"));
    assert_eq!(
        http.post(format!("{url}/api/v1/login"))
            .header("content-type", "application/json")
            .body("x".repeat(8193))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert_eq!(
        http.post(format!("{url}/api/v1/login"))
            .json(&json!({"token":token.expose(),"unknown":true}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    let cookie = login(&server, &token).await;
    let response = http
        .get(format!("{url}/api/v1/state"))
        .header("cookie", format!("{cookie}; {cookie}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let mut socket = websocket(&server, &cookie).await;
    socket
        .send(Message::Text("x".repeat(1025).into()))
        .await
        .unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(3), socket.next())
        .await
        .unwrap();
    server.shutdown().await.unwrap();
    let mut config = temp.config();
    config.listen = "0.0.0.0:0".parse().unwrap();
    assert_eq!(
        Server::start(config).await.unwrap_err(),
        Error::InvalidConfig
    );
}

#[tokio::test]
async fn pending_and_active_websockets_share_the_finite_client_limit() {
    let temp = Temp::new();
    let mut server = Server::start(temp.config()).await.unwrap();
    let token = server.take_initial_token().unwrap();
    let cookie = login(&server, &token).await;
    let mut sockets = Vec::new();
    for _ in 0..32 {
        sockets.push(websocket(&server, &cookie).await);
    }
    let mut request = format!("ws://{}/api/v1/ws", server.address())
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("cookie", cookie.parse().unwrap());
    request
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    let result = tokio_tungstenite::connect_async(request).await;
    assert!(
        matches!(result,Err(tokio_tungstenite::tungstenite::Error::Http(response)) if response.status()==StatusCode::SERVICE_UNAVAILABLE)
    );
    for socket in &mut sockets {
        socket.close(None).await.unwrap();
    }
    drop(sockets);
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn embedded_web_assets_are_public_fixed_paths_with_browser_boundaries() {
    let temp = Temp::new();
    let server = Server::start(temp.config()).await.unwrap();
    for (path, content_type) in [
        ("/", "text/html; charset=utf-8"),
        ("/assets/app.js", "text/javascript; charset=utf-8"),
        ("/assets/app.css", "text/css; charset=utf-8"),
        ("/fonts/nerd-symbols.ttf", "font/ttf"),
        ("/licenses/web.txt", "text/plain; charset=utf-8"),
    ] {
        let response = client()
            .get(format!("{}{path}", server.url()))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], content_type);
        assert_eq!(response.headers()["cache-control"], "no-store");
        assert_eq!(response.headers()["x-content-type-options"], "nosniff");
        assert_eq!(response.headers()["referrer-policy"], "no-referrer");
        assert_eq!(response.headers()["x-frame-options"], "DENY");
        let csp = response.headers()["content-security-policy"]
            .to_str()
            .unwrap();
        assert!(
            csp.contains("script-src 'self'")
                && csp.contains("connect-src 'self'")
                && csp.contains("frame-ancestors 'none'")
        );
        assert!(!csp.contains("unsafe-eval") && !response.headers().contains_key("set-cookie"));
        assert!(!response.bytes().await.unwrap().is_empty());
    }
    for (path, expected) in [
        ("/src/main.ts", StatusCode::NOT_FOUND),
        ("/assets/app.js.map", StatusCode::NOT_FOUND),
        ("/auth.json", StatusCode::NOT_FOUND),
        ("/%2e%2e/auth.json", StatusCode::NOT_FOUND),
        ("/assets/%2e%2e/auth.json", StatusCode::NOT_FOUND),
        ("/assets/app.js?token=not-a-secret", StatusCode::FORBIDDEN),
    ] {
        let response = client()
            .get(format!("{}{path}", server.url()))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "{path}");
    }
    let rejected = client()
        .get(server.url())
        .header("origin", "https://untrusted.invalid")
        .send()
        .await
        .unwrap();
    assert_eq!(rejected.status(), StatusCode::FORBIDDEN);
    assert!(server.shutdown().await.unwrap().complete);
}
