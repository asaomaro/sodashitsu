#![allow(dead_code)] // Shared by independently scoped extension integration suites.
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use sodashitsu_server::runtime::{Config, ServerHandle};
use std::{
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
    time::Duration,
};
pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-extension-server-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        Self(path)
    }
    pub fn config(&self) -> Config {
        Config {
            state_dir: self.0.join("state"),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        }
    }
    pub fn registration(&self, entries: Value) {
        let path = self.config().state_dir;
        if !path.exists() {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&path)
                .unwrap();
        }
        let file = path.join("extensions.json");
        std::fs::write(
            &file,
            json!({"schema_version":1,"extensions":entries}).to_string(),
        )
        .unwrap();
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
pub fn client() -> Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    Client::builder()
        .no_proxy()
        .retry(reqwest::retry::never())
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap()
}
pub async fn login(server: &mut ServerHandle) -> String {
    let token = server.take_initial_token().unwrap();
    let response = client()
        .post(format!("{}/api/v1/login", server.url()))
        .json(&json!({"token":token.expose()}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}
pub async fn list(server: &ServerHandle, cookie: &str) -> Value {
    let response = client()
        .get(format!("{}/api/v1/extensions", server.url()))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}
pub async fn ready(server: &ServerHandle, cookie: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let value = list(server, cookie).await;
            if value["ready"] == true {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}
pub async fn operation(
    server: &ServerHandle,
    cookie: &str,
    action: &str,
    body: Option<Value>,
) -> reqwest::Response {
    let mut request = client()
        .post(format!("{}/api/v1/extensions/{action}", server.url()))
        .header("cookie", cookie);
    if let Some(body) = body {
        request = request.json(&body);
    }
    request.send().await.unwrap()
}
// Retry only an explicit Busy rejection. Never replay an accepted timeout or
// unknown outcome; the product intentionally exposes this admission boundary.
pub async fn admitted_operation(
    server: &ServerHandle,
    cookie: &str,
    action: &str,
    body: Option<Value>,
) -> reqwest::Response {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let response = operation(server, cookie, action, body.clone()).await;
            if response.status() != StatusCode::TOO_MANY_REQUESTS {
                return response;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}

pub type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;
pub async fn screen(server: &ServerHandle, cookie: &str) -> (Socket, String) {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut request = format!("{}/api/v1/ws", server.url().replacen("http://", "ws://", 1))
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
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let welcome: Value =
        serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    assert_eq!(welcome["event"], "welcome");
    (socket, welcome["connection_id"].as_str().unwrap().into())
}
