#![cfg(all(feature = "runtime", target_os = "linux"))]
use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::{CertificateDer, ServerName, pem::PemObject};
use sodashitsu_server::runtime::{Config, Error, Server, TlsConfig};
use std::{path::PathBuf, process::Command, sync::Arc, time::Duration};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        use std::os::unix::fs::DirBuilderExt;
        let path =
            std::env::temp_dir().join(format!("soda-tls-{}", sodashitsu_domain::new_id().unwrap()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        let fixture = Self(path);
        fixture.openssl(&[
            "req",
            "-x509",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-nodes",
            "-days",
            "2",
            "-subj",
            "/CN=Soda isolated test CA",
            "-keyout",
            "ca.key",
            "-out",
            "ca.pem",
        ]);
        fixture.openssl(&[
            "req",
            "-new",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-nodes",
            "-subj",
            "/CN=localhost",
            "-keyout",
            "server.key",
            "-out",
            "server.csr",
        ]);
        std::fs::write(
            fixture.0.join("extensions"),
            "subjectAltName=DNS:localhost,IP:127.0.0.1\nextendedKeyUsage=serverAuth\n",
        )
        .unwrap();
        fixture.openssl(&[
            "x509",
            "-req",
            "-in",
            "server.csr",
            "-CA",
            "ca.pem",
            "-CAkey",
            "ca.key",
            "-CAcreateserial",
            "-days",
            "2",
            "-extfile",
            "extensions",
            "-out",
            "server.pem",
        ]);
        fixture
    }
    fn openssl(&self, args: &[&str]) {
        let output = Command::new("openssl")
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "isolated certificate fixture generation failed"
        );
    }
    fn config(&self) -> Config {
        Config {
            state_dir: self.0.join("state"),
            listen: "0.0.0.0:0".parse().unwrap(),
            tls: Some(TlsConfig {
                certificate: self.0.join("server.pem"),
                private_key: self.0.join("server.key"),
                hosts: vec!["localhost".into(), "127.0.0.1".into()],
            }),
        }
    }
    fn roots(&self) -> rustls::RootCertStore {
        let mut roots = rustls::RootCertStore::empty();
        for cert in CertificateDer::pem_slice_iter(&std::fs::read(self.0.join("ca.pem")).unwrap()) {
            roots.add(cert.unwrap()).unwrap();
        }
        roots
    }
    fn tls(&self) -> rustls::ClientConfig {
        rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(self.roots())
        .with_no_client_auth()
    }
    fn client(&self) -> reqwest::Client {
        reqwest::Client::builder()
            .tls_backend_preconfigured(self.tls())
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(5))
            .http1_only()
            .build()
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn https_wss_current_auth_revocation_and_normal_restart() {
    let f = Fixture::new();
    let mut server = Server::start(f.config()).await.unwrap();
    assert_eq!(
        server.url(),
        format!("https://localhost:{}", server.address().port())
    );
    let token = server.take_initial_token().unwrap();
    let client = f.client();
    let response = client
        .post(format!("{}/api/v1/login", server.url()))
        .json(&serde_json::json!({"token":token.expose()}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let cookie = response.headers()["set-cookie"].to_str().unwrap();
    assert!(cookie.contains("; Secure") && cookie.contains("HttpOnly"));
    let cookie = cookie.split(';').next().unwrap().to_owned();
    let response = client
        .get(format!("{}/api/v1/state", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        response.json::<serde_json::Value>().await.unwrap()["schema_version"],
        1
    );
    let stream = tokio::net::TcpStream::connect(("127.0.0.1", server.address().port()))
        .await
        .unwrap();
    let tls = tokio_rustls::TlsConnector::from(Arc::new(f.tls()))
        .connect(ServerName::try_from("localhost").unwrap(), stream)
        .await
        .unwrap();
    let mut request = format!("wss://localhost:{}/api/v1/ws", server.address().port())
        .into_client_request()
        .unwrap();
    for (key, value) in [
        ("cookie", cookie.clone()),
        ("origin", server.url()),
        ("sec-websocket-protocol", "soda.v1".into()),
    ] {
        request.headers_mut().insert(key, value.parse().unwrap());
    }
    let (mut ws, _) = tokio_tungstenite::client_async(request, tls).await.unwrap();
    let welcome = ws.next().await.unwrap().unwrap().into_text().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&welcome).unwrap()["event"],
        "welcome"
    );
    ws.send(Message::Text(r#"{"id":1,"method":"state_read"}"#.into()))
        .await
        .unwrap();
    assert!(
        ws.next()
            .await
            .unwrap()
            .unwrap()
            .into_text()
            .unwrap()
            .contains("schema_version")
    );
    let response = client
        .post(format!("{}/api/v1/logout", server.url()))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert!(
        response.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .contains("; Secure")
    );
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(2), ws.next())
            .await
            .unwrap(),
        None | Some(Ok(Message::Close(_))) | Some(Err(_))
    ));
    drop(ws);
    let before = std::fs::read(f.0.join("state/session.json")).unwrap();
    assert!(server.shutdown().await.unwrap().complete);
    let mut server = Server::start(f.config()).await.unwrap();
    assert!(server.take_initial_token().is_none());
    assert_eq!(
        before,
        std::fs::read(f.0.join("state/session.json")).unwrap()
    );
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn tls_host_origin_chain_hostname_and_plaintext_are_checked() {
    let f = Fixture::new();
    let mut server = Server::start(f.config()).await.unwrap();
    let token = server.take_initial_token().unwrap();
    let url = server.url();
    let client = f.client();
    for (host, origin, code) in [
        (None, None, 200),
        (Some("wrong.local"), None, 403),
        (None, Some("http://localhost"), 403),
        (None, Some("null"), 403),
    ] {
        let mut request = client.get(format!("{url}/health"));
        if let Some(host) = host {
            request = request.header("host", host);
        }
        if let Some(origin) = origin {
            request = request.header("origin", origin);
        }
        assert_eq!(request.send().await.unwrap().status(), code);
    }
    let ipurl = url.replace("localhost", "127.0.0.1");
    assert_eq!(
        client
            .get(format!("{ipurl}/health"))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let bad = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(rustls::RootCertStore::empty())
    .with_no_client_auth();
    let bad = reqwest::Client::builder()
        .no_proxy()
        .tls_backend_preconfigured(bad)
        .build()
        .unwrap();
    assert!(bad.get(format!("{url}/health")).send().await.is_err());
    let stream = tokio::net::TcpStream::connect(("127.0.0.1", server.address().port()))
        .await
        .unwrap();
    assert!(
        tokio_rustls::TlsConnector::from(Arc::new(f.tls()))
            .connect(ServerName::try_from("wrong.local").unwrap(), stream)
            .await
            .is_err()
    );
    let mut plain = tokio::net::TcpStream::connect(("127.0.0.1", server.address().port()))
        .await
        .unwrap();
    plain
        .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .await
        .unwrap();
    let mut bytes = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(2), plain.read_to_end(&mut bytes))
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("200 OK"));
    // A rejected handshake does not fault the runtime or invalidate current credentials.
    assert_eq!(
        client
            .post(format!("{url}/api/v1/login"))
            .json(&serde_json::json!({"token":token.expose()}))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn invalid_material_and_public_names_do_not_create_or_repair_state() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let f = Fixture::new();
    let base = f.config();
    for host in [
        "",
        "*.local",
        "LOCALHOST",
        "localhost:443",
        "bad/host",
        "bad..host",
        "localhost.",
        "[::1]",
        "127.000.0.1",
    ] {
        let mut config = base.clone();
        config.tls.as_mut().unwrap().hosts = vec![host.into()];
        assert_eq!(
            Server::start(config).await.unwrap_err(),
            Error::InvalidConfig
        );
        assert!(!base.state_dir.exists());
    }
    for hosts in [
        vec![],
        vec!["localhost".to_owned(); 2],
        vec!["localhost".to_owned(); 9],
    ] {
        let mut config = base.clone();
        config.tls.as_mut().unwrap().hosts = hosts;
        assert_eq!(
            Server::start(config).await.unwrap_err(),
            Error::InvalidConfig
        );
    }
    let key = std::fs::read(f.0.join("server.key")).unwrap();
    std::fs::set_permissions(
        f.0.join("server.key"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    assert_eq!(
        Server::start(base.clone()).await.unwrap_err(),
        Error::InvalidConfig
    );
    std::fs::set_permissions(
        f.0.join("server.key"),
        std::fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    symlink(f.0.join("server.key"), f.0.join("link.key")).unwrap();
    let mut config = base.clone();
    config.tls.as_mut().unwrap().private_key = f.0.join("link.key");
    assert_eq!(
        Server::start(config).await.unwrap_err(),
        Error::InvalidConfig
    );
    for bytes in [
        b"PRIVATE_DO_NOT_ECHO_ME".to_vec(),
        vec![b'A'; 256 * 1024 + 1],
        std::fs::read(f.0.join("ca.key")).unwrap(),
        [key.clone(), key.clone()].concat(),
    ] {
        std::fs::write(f.0.join("server.key"), bytes).unwrap();
        assert_eq!(
            Server::start(base.clone()).await.unwrap_err(),
            Error::InvalidConfig
        );
        assert!(!base.state_dir.exists());
    }
    std::fs::write(f.0.join("server.key"), key).unwrap();
    let server = Server::start(base.clone()).await.unwrap();
    server.shutdown().await.unwrap();
    let before = std::fs::read(base.state_dir.join("auth.json")).unwrap();
    std::fs::write(f.0.join("server.pem"), b"invalid cert").unwrap();
    assert_eq!(
        Server::start(base.clone()).await.unwrap_err(),
        Error::InvalidConfig
    );
    assert_eq!(
        before,
        std::fs::read(base.state_dir.join("auth.json")).unwrap()
    );
}

#[tokio::test]
async fn stalled_handshakes_are_bounded_timeout_and_shutdown_releases_them() {
    let f = Fixture::new();
    let server = Server::start(f.config()).await.unwrap();
    let port = server.address().port();
    let mut peers = Vec::new();
    for _ in 0..8 {
        let peer = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        peers.push(peer);
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    let mut ninth = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let mut one = [0u8; 1];
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(1), ninth.read(&mut one))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(6), peers[0].read(&mut one))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    // Fresh stalled TLS is interrupted by stop instead of waiting for its deadline.
    let _fresh = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert!(
        tokio::time::timeout(Duration::from_secs(2), server.shutdown())
            .await
            .unwrap()
            .unwrap()
            .complete
    );
    let server = Server::start(f.config()).await.unwrap();
    assert_eq!(
        f.client()
            .get(format!("{}/health", server.url()))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    server.shutdown().await.unwrap();
}
