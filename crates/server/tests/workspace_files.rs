#![cfg(all(feature = "runtime", target_os = "linux"))]
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use sodashitsu_domain::{SessionDocument, Snapshot, Workspace};
use sodashitsu_server::runtime::{Config, Server, ServerHandle, TlsConfig};
use sodashitsu_workspace_files::{self as core, Id, ReadReply, ScopeReply, State, WriteStatus};
use std::{fs, path::PathBuf, time::Duration};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
struct Fixture {
    server: Option<ServerHandle>,
    client: Client,
    cookie: String,
    token: sodashitsu_server::auth::Secret,
    path: PathBuf,
    project: PathBuf,
    config: Config,
    workspace: Id,
}
impl Fixture {
    async fn new() -> Self {
        Self::new_with_tls(false).await
    }
    async fn new_with_tls(tls: bool) -> Self {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let path = std::env::temp_dir().join(format!(
            "soda-files-http-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        let state = path.join("state");
        fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
        let project = path.join("project");
        fs::create_dir(&project).unwrap();
        fs::write(project.join("a.txt"), "first\n日本語\n").unwrap();
        let mut w = Workspace::single(project.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
        w.project_dir = Some(project.to_str().unwrap().into());
        let workspace = Id::parse(&w.id.to_string()).unwrap();
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(w);
        let file = state.join("session.json");
        fs::write(
            &file,
            SessionDocument::new(snapshot).unwrap().to_json().unwrap(),
        )
        .unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
        let certificate = path.join("certificate.pem");
        let private_key = path.join("certificate.key");
        if tls {
            let generate = |args: &[&str]| {
                let output = std::process::Command::new("openssl")
                    .current_dir(&path)
                    .args(args)
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "private TLS fixture generation failed"
                );
            };
            generate(&[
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
                "/CN=Isolated files CA",
                "-keyout",
                "ca.key",
                "-out",
                "ca.pem",
            ]);
            generate(&[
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
                "certificate.key",
                "-out",
                "certificate.csr",
            ]);
            fs::write(path.join("certificate.ext"),"basicConstraints=CA:FALSE\nsubjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n").unwrap();
            generate(&[
                "x509",
                "-req",
                "-in",
                "certificate.csr",
                "-CA",
                "ca.pem",
                "-CAkey",
                "ca.key",
                "-CAcreateserial",
                "-days",
                "2",
                "-extfile",
                "certificate.ext",
                "-out",
                "certificate.pem",
            ]);
        }
        let config = Config {
            state_dir: state,
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: tls.then(|| TlsConfig {
                certificate: certificate.clone(),
                private_key,
                hosts: vec!["localhost".into()],
            }),
        };
        let mut server = Server::start(config.clone()).await.unwrap();
        let token = server.take_initial_token().unwrap();
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut builder = Client::builder();
        if tls {
            use rustls::pki_types::{CertificateDer, pem::PemObject};
            let mut roots = rustls::RootCertStore::empty();
            roots
                .add(CertificateDer::from_pem_file(path.join("ca.pem")).unwrap())
                .unwrap();
            let tls = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
            builder = builder
                .tls_backend_preconfigured(tls)
                .resolve("localhost", server.address());
        }
        let client = builder
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap();
        let cookie = Self::login(&client, &server.url(), &token).await;
        Self {
            server: Some(server),
            client,
            cookie,
            token,
            path,
            project,
            config,
            workspace,
        }
    }
    fn url(&self) -> String {
        self.server.as_ref().unwrap().url()
    }
    async fn login(client: &Client, url: &str, token: &sodashitsu_server::auth::Secret) -> String {
        let r = client
            .post(format!("{url}/api/v1/login"))
            .json(&json!({"token":token.expose()}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        r.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned()
    }
    async fn raw(&self, method: &str, body: Vec<u8>) -> (StatusCode, Vec<u8>) {
        let r = self
            .client
            .post(format!("{}/api/v1/files/{method}", self.url()))
            .header("cookie", &self.cookie)
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .unwrap();
        assert_eq!(r.headers()["cache-control"], "no-store");
        let status = r.status();
        (status, r.bytes().await.unwrap().to_vec())
    }
    async fn call(&self, method: &str, body: Value) -> (StatusCode, Vec<u8>) {
        self.raw(method, serde_json::to_vec(&body).unwrap()).await
    }
    async fn scope(&self) -> ScopeReply {
        let (status, bytes) = self
            .call("scope", json!({"workspace_id":self.workspace}))
            .await;
        assert_eq!(status, StatusCode::OK);
        ScopeReply::parse(&bytes).unwrap()
    }
    async fn read(&self, scope: Id) -> ReadReply {
        let (status, bytes) = self
            .call("read", json!({"scope_id":scope,"path":"a.txt"}))
            .await;
        assert_eq!(status, StatusCode::OK);
        ReadReply::parse(&bytes).unwrap()
    }
    async fn terminal(&self, document: Id) -> WriteStatus {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let (status, bytes) = self.call("status", json!({"document_id":document})).await;
                assert_eq!(status, StatusCode::OK);
                let result = WriteStatus::parse(&bytes).unwrap();
                if result.state().terminal() {
                    return result;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap()
    }
    async fn finish(mut self) {
        assert!(
            self.server
                .take()
                .unwrap()
                .shutdown()
                .await
                .unwrap()
                .complete
        );
        let path = self.path.clone();
        drop(self);
        fs::remove_dir_all(path).unwrap();
    }
}
fn error(bytes: &[u8], code: &str) {
    assert_eq!(
        serde_json::from_slice::<Value>(bytes).unwrap(),
        json!({"error":{"code":code}})
    );
}
#[tokio::test]
async fn actual_http_six_endpoints_read_search_save_status_and_no_replay() {
    let f = Fixture::new().await;
    let scope = f.scope().await;
    let (status, bytes) = f
        .call("list", json!({"scope_id":scope.scope_id(),"path":""}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(core::ListReply::parse(&bytes).unwrap().entries().len(), 1);
    let (status,bytes)=f.call("search",json!({"scope_id":scope.scope_id(),"path":"","query":"日本語","mode":"text","case_sensitive":true})).await;
    assert_eq!(status, StatusCode::OK);
    let found = core::SearchReply::parse(&bytes).unwrap();
    assert_eq!(*found.matches()[0].line(), Some(2));
    let read = f.read(*scope.scope_id()).await;
    assert_eq!(read.text().as_str(), "first\n日本語\n");
    let (status, bytes) = f
        .call(
            "save",
            json!({"document_id":read.document_id(),"text":"saved\r\n"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(*WriteStatus::parse(&bytes).unwrap().state(), State::Queued);
    let saved = f.terminal(*read.document_id()).await;
    assert_eq!(*saved.state(), State::Saved);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "saved\r\n"
    );
    let (status, bytes) = f
        .call(
            "save",
            json!({"document_id":read.document_id(),"text":"different"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(*WriteStatus::parse(&bytes).unwrap().state(), State::Saved);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "saved\r\n"
    );
    f.finish().await;
}
#[tokio::test]
async fn strict_map_fields_duplicates_enums_paths_and_fixed_file_errors_survive_middleware() {
    let f = Fixture::new().await;
    let scope = f.scope().await;
    for body in [
        format!("[\"{}\"]", f.workspace),
        format!("{{\"workspace_id\":\"{}\",\"extra\":0}}", f.workspace),
        format!(
            "{{\"workspace_id\":\"{}\",\"workspace_id\":\"{}\"}}",
            f.workspace, f.workspace
        ),
        "{\"workspace_id\":null}".into(),
    ] {
        let (status, bytes) = f.raw("scope", body.into_bytes()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        error(&bytes, "file_invalid");
    }
    for path in ["../a.txt", "/a.txt", "a\\b", ".git/config", "a//b", ""] {
        let (status, bytes) = f
            .call("read", json!({"scope_id":scope.scope_id(),"path":path}))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        error(&bytes, "file_invalid");
    }
    let (status,bytes)=f.call("search",json!({"scope_id":scope.scope_id(),"path":"","query":"x","mode":{"text":null},"case_sensitive":true})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    error(&bytes, "file_invalid");
    let (status, bytes) = f
        .call("read", json!({"scope_id":scope.scope_id(),"path":"absent"}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    error(&bytes, "file_not_found");
    use std::os::unix::fs::symlink;
    symlink("a.txt", f.project.join("link")).unwrap();
    let (status, bytes) = f
        .call("read", json!({"scope_id":scope.scope_id(),"path":"link"}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    error(&bytes, "file_unsupported");
    let r = f
        .client
        .post(format!("{}/api/v1/files/read", f.url()))
        .header("cookie", &f.cookie)
        .header("content-type", "text/plain")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    error(&r.bytes().await.unwrap(), "file_invalid");
    f.finish().await;
}
#[tokio::test]
async fn session_owner_logout_and_volatile_receipts_after_current_native_restart() {
    let mut f = Fixture::new().await;
    let scope = f.scope().await;
    let read = f.read(*scope.scope_id()).await;
    let other = Fixture::login(&f.client, &f.url(), &f.token).await;
    let r = f
        .client
        .post(format!("{}/api/v1/files/status", f.url()))
        .header("cookie", other)
        .json(&json!({"document_id":read.document_id()}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    error(&r.bytes().await.unwrap(), "file_not_found");
    assert!(f.server.take().unwrap().shutdown().await.unwrap().complete);
    f.server = Some(Server::start(f.config.clone()).await.unwrap());
    let (status, bytes) = f
        .call(
            "save",
            json!({"document_id":read.document_id(),"text":"no restart replay"}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    error(&bytes, "file_not_found");
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "first\n日本語\n"
    );
    let r = f
        .client
        .post(format!("{}/api/v1/logout", f.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let (status, bytes) = f.call("scope", json!({"workspace_id":f.workspace})).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    error(&bytes, "authentication_required");
    f.finish().await;
}
#[tokio::test]
async fn unauthorized_large_body_is_rejected_before_body_collection() {
    let f = Fixture::new().await;
    let unauth = f
        .client
        .post(format!("{}/api/v1/files/scope", f.url()))
        .header("content-type", "application/json")
        .body(vec![b' '; core::limits::SMALL_BYTES + 1])
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);
    error(&unauth.bytes().await.unwrap(), "authentication_required");
    let address = f.server.as_ref().unwrap().address();
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let headers = format!(
        "POST /api/v1/files/save HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        core::limits::LARGE_BYTES + 1
    );
    stream.write_all(headers.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    tokio::time::timeout(Duration::from_secs(1), stream.read_to_end(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert!(response.starts_with(b"HTTP/1.1 401 "));
    assert!(
        String::from_utf8(response)
            .unwrap()
            .contains("authentication_required")
    );
    f.finish().await;
}
#[tokio::test]
async fn wire_and_decoded_limits_allow_full_escaped_text_without_axum_default_truncation() {
    let f = Fixture::new().await;
    let scope = f.scope().await;
    let read = f.read(*scope.scope_id()).await;
    let text = "\u{1}".repeat(core::limits::TEXT_BYTES);
    let body = serde_json::to_vec(&json!({"document_id":read.document_id(),"text":text})).unwrap();
    assert!(body.len() > 2 * 1024 * 1024);
    assert!(body.len() <= core::limits::LARGE_BYTES);
    let (status, bytes) = f.raw("save", body).await;
    assert_eq!(status, StatusCode::OK);
    WriteStatus::parse(&bytes).unwrap();
    assert_eq!(*f.terminal(*read.document_id()).await.state(), State::Saved);
    let read = f.read(*scope.scope_id()).await;
    assert_eq!(read.text().as_str().len(), core::limits::TEXT_BYTES);
    let (status, bytes) = f
        .call(
            "save",
            json!({"document_id":read.document_id(),"text":"x".repeat(core::limits::TEXT_BYTES+1)}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    error(&bytes, "file_invalid");
    let (status, bytes) = f
        .raw("scope", vec![b' '; core::limits::SMALL_BYTES + 1])
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    error(&bytes, "input_limit");
    let (status, bytes) = f
        .raw("save", vec![b' '; core::limits::LARGE_BYTES + 1])
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    error(&bytes, "input_limit");
    f.finish().await;
}

#[tokio::test]
async fn verified_tls_files_api_uses_actual_session_and_current_host_origin_policy() {
    let f = Fixture::new_with_tls(true).await;
    assert!(f.url().starts_with("https://localhost:"));
    let scope = f.scope().await;
    let read = f.read(*scope.scope_id()).await;
    let (status, _) = f
        .call(
            "save",
            json!({"document_id":read.document_id(),"text":"TLS saved"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(*f.terminal(*read.document_id()).await.state(), State::Saved);
    for (name, value) in [
        ("host", "untrusted.example"),
        ("origin", "https://untrusted.example"),
    ] {
        let r = f
            .client
            .post(format!("{}/api/v1/files/scope", f.url()))
            .header("cookie", &f.cookie)
            .header(name, value)
            .json(&json!({"workspace_id":f.workspace}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
        error(&r.bytes().await.unwrap(), "origin_or_host_rejected");
    }
    let r = f
        .client
        .get(format!("{}/api/v1/files/read", f.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(r.headers()["allow"], "POST");
    let (status, bytes) = f.call("unregistered", json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    error(&bytes, "file_not_found");
    f.finish().await;
}
#[tokio::test]
async fn real_http_quota_and_changed_root_have_fixed_redacted_error_codes() {
    let f = Fixture::new().await;
    let scope = f.scope().await;
    for _ in 0..core::limits::DOCUMENTS_PER_SESSION {
        f.read(*scope.scope_id()).await;
    }
    let r = f
        .client
        .post(format!("{}/api/v1/files/read", f.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"scope_id":scope.scope_id(),"path":"a.txt"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(r.headers()["retry-after"], "1");
    error(&r.bytes().await.unwrap(), "file_busy");
    fs::rename(&f.project, f.path.join("old-project")).unwrap();
    fs::create_dir(&f.project).unwrap();
    fs::write(f.project.join("a.txt"), "other root").unwrap();
    let (status, bytes) = f
        .call("list", json!({"scope_id":scope.scope_id(),"path":""}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    error(&bytes, "file_changed");
    f.finish().await;
}
