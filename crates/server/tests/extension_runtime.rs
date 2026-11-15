#![cfg(all(feature = "runtime", target_os = "linux"))]
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use sodashitsu_server::runtime::{Config, Server, ServerHandle};
use std::{
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
    time::Duration,
};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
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
    fn config(&self) -> Config {
        Config {
            state_dir: self.0.join("state"),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        }
    }
    fn registration(&self, entries: Value) {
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
fn client() -> Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    Client::builder()
        .no_proxy()
        .retry(reqwest::retry::never())
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap()
}
async fn login(server: &mut ServerHandle) -> String {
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
async fn list(server: &ServerHandle, cookie: &str) -> Value {
    let response = client()
        .get(format!("{}/api/v1/extensions", server.url()))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}
async fn ready(server: &ServerHandle, cookie: &str) -> Value {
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
async fn operation(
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
async fn admitted_operation(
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
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extension_http_auth_origin_input_and_current_registry_diagnostics() {
    let root = Temp::new();
    let mut server = Server::start(root.config()).await.unwrap();
    let cookie = login(&mut server).await;
    assert_eq!(ready(&server, &cookie).await["extensions"], json!([]));
    let url = server.url();
    for path in [
        "extensions",
        "extensions/log",
        "extensions/reload",
        "extensions/restart",
    ] {
        let method = if path == "extensions" {
            reqwest::Method::GET
        } else {
            reqwest::Method::POST
        };
        let response = client()
            .request(method, format!("{url}/api/v1/{path}"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 401, "{path}");
    }
    for (header, value) in [("origin", "https://bad.invalid"), ("host", "bad.invalid")] {
        let response = client()
            .post(format!("{url}/api/v1/extensions/reload"))
            .header("cookie", &cookie)
            .header(header, value)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 403);
    }
    let response = client()
        .get(format!("{url}/api/v1/extensions?key=user:test"))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    let response = client()
        .get(format!("{url}/api/v1/extensions"))
        .header("cookie", &cookie)
        .body("x")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    for action in ["log", "restart"] {
        for body in [
            json!({}),
            json!({"key":""}),
            json!({"key":"é"}),
            json!({"key":"x".repeat(641)}),
            json!({"key":"user:x\n"}),
            json!({"key":"user:x","extra":true}),
        ] {
            assert_eq!(
                operation(&server, &cookie, action, Some(body))
                    .await
                    .status(),
                400
            );
        }
        let response = client()
            .post(format!("{url}/api/v1/extensions/{action}"))
            .header("cookie", &cookie)
            .header("content-type", "application/json")
            .body(r#"{"key":"user:a","key":"user:b"}"#)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400);
        assert_eq!(
            operation(&server, &cookie, action, None).await.status(),
            400
        );
        assert_eq!(
            operation(
                &server,
                &cookie,
                action,
                Some(json!({"key":"user:missing"}))
            )
            .await
            .status(),
            404
        );
    }
    assert_eq!(
        operation(&server, &cookie, "reload", Some(json!({})))
            .await
            .status(),
        400
    );
    assert_eq!(
        operation(&server, &cookie, "unknown", None).await.status(),
        404
    );
    let response = client()
        .post(format!("{url}/api/v1/extensions/restart"))
        .header("cookie", &cookie)
        .header("content-type", "application/json")
        .body(" ".repeat(8193))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let response = admitted_operation(&server, &cookie, "reload", None).await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"completed":true})
    );
    // Unknown current schema is a diagnostic; the original bytes stay untouched.
    let config = root.config().state_dir.join("extensions.json");
    let bytes = br#"{"schema_version":900,"extensions":[]}"#;
    std::fs::write(&config, bytes).unwrap();
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        admitted_operation(&server, &cookie, "reload", None)
            .await
            .status(),
        200
    );
    let view = list(&server, &cookie).await;
    assert!(!view["problems"].as_array().unwrap().is_empty());
    assert_eq!(std::fs::read(&config).unwrap(), bytes);
    root.registration(json!([]));
    assert_eq!(
        admitted_operation(&server, &cookie, "reload", None)
            .await
            .status(),
        200
    );
    assert!(
        list(&server, &cookie).await["problems"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        client()
            .post(format!("{url}/api/v1/logout"))
            .header("cookie", &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        admitted_operation(&server, &cookie, "reload", None)
            .await
            .status(),
        401
    );
    assert_eq!(
        client()
            .get(format!("{url}/api/v1/extensions"))
            .header("cookie", &cookie)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    server.shutdown().await.unwrap();
}

#[cfg(feature = "test-support")]
#[path = "extension_runtime/peers.rs"]
mod peers;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn non_utf8_state_directory_reports_configuration_problem_without_panicking() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let root = Temp::new();
    let path = root.0.join(OsString::from_vec(vec![b's', 0xff, b't']));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .unwrap();
    let file = path.join("extensions.json");
    std::fs::write(&file, b"invalid JSON").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let mut server = Server::start(Config {
        state_dir: path.clone(),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    })
    .await
    .unwrap();
    let cookie = login(&mut server).await;
    let view = ready(&server, &cookie).await;
    assert!(!view["problems"].as_array().unwrap().is_empty());
    assert!(
        view["problems"][0]["path"]
            .as_str()
            .unwrap()
            .contains('\u{fffd}')
    );
    assert_eq!(std::fs::read(&file).unwrap(), b"invalid JSON");
    server.shutdown().await.unwrap();
}
