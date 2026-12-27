use super::Failure;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, Response, StatusCode, Url, header};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    io::{self, Write},
    path::PathBuf,
    time::Duration,
};

const RESPONSE_BYTES: usize = 4 * 1024 * 1024 + 8192;
pub(super) fn network() -> Failure {
    Failure {
        name: "NetworkError",
        message: "server request failed or response was invalid".into(),
        code: 1,
    }
}
pub(super) fn unauthorized() -> Failure {
    Failure {
        name: "AuthenticationError",
        message: "authentication rejected".into(),
        code: 3,
    }
}

pub(super) fn option_pairs(
    args: &[OsString],
    invalid: impl Fn() -> Failure,
) -> Result<BTreeMap<&str, &OsString>, Failure> {
    let (pairs, remainder) = args.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(invalid());
    }
    let mut options = BTreeMap::new();
    for [flag, value] in pairs {
        let flag = flag
            .to_str()
            .filter(|flag| flag.starts_with("--"))
            .ok_or_else(&invalid)?;
        if options.insert(flag, value).is_some() {
            return Err(invalid());
        }
    }
    Ok(options)
}
static CLI_TOKEN: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub(super) fn set_cli_token(token: String) {
    let _ = CLI_TOKEN.set(token);
}

/// Origin-keyed `~/.sodactl/session.json` session cache (0o600 atomic write),
/// matching TS `packages/cli/src/session.ts` (`FsSessionStore`).
pub(super) struct SessionStore {
    path: PathBuf,
}

impl SessionStore {
    pub(super) fn default_store() -> Option<Self> {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)?;
        Some(Self {
            path: home.join(".sodactl").join("session.json"),
        })
    }

    pub(super) fn origin_of(url: &str) -> String {
        Url::parse(url)
            .map(|u| {
                let mut o = format!("{}://{}", u.scheme(), u.host_str().unwrap_or(""));
                if let Some(p) = u.port() {
                    o.push(':');
                    o.push_str(&p.to_string());
                }
                o
            })
            .unwrap_or_else(|_| url.trim_end_matches('/').to_owned())
    }

    fn load(&self) -> BTreeMap<String, serde_json::Value> {
        let Ok(raw) = std::fs::read_to_string(&self.path) else {
            return BTreeMap::new();
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
            return BTreeMap::new();
        };
        let Some(map) = val.get("sessions").and_then(|v| v.as_object()) else {
            return BTreeMap::new();
        };
        map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    fn save(&self, sessions: &BTreeMap<String, serde_json::Value>) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        let payload = serde_json::to_string_pretty(&serde_json::json!({ "sessions": sessions }))
            .map_err(io::Error::other)?;
        static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = self
            .path
            .with_extension(format!("json.tmp.{}.{seq}", std::process::id()));
        let write_res: io::Result<()> = (|| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
                let mut f = std::fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(&tmp)?;
                f.write_all(payload.as_bytes())?;
                f.sync_all()?;
                let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
            }
            #[cfg(not(unix))]
            {
                std::fs::write(&tmp, payload.as_bytes())?;
            }
            std::fs::rename(&tmp, &self.path)?;
            Ok(())
        })();
        if write_res.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        write_res
    }

    pub(super) fn get(&self, url: &str) -> Option<String> {
        let origin = Self::origin_of(url);
        let sessions = self.load();
        let entry = sessions.get(&origin)?;
        let cookie = entry.get("cookie").and_then(|v| v.as_str())?;
        let token = cookie
            .strip_prefix("soda_rust_session=")
            .unwrap_or(cookie);
        valid_secret(token).then(|| token.to_owned())
    }

    pub(super) fn set(&self, url: &str, session_secret: &str) {
        let origin = Self::origin_of(url);
        let mut sessions = self.load();
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        sessions.insert(
            origin,
            serde_json::json!({
                "cookie": format!("soda_rust_session={session_secret}"),
                "createdAt": format!("{now_secs}"),
            }),
        );
        let _ = self.save(&sessions);
    }

    pub(super) fn clear(&self, url: &str) {
        let origin = Self::origin_of(url);
        let mut sessions = self.load();
        if sessions.remove(&origin).is_some() {
            let _ = self.save(&sessions);
        }
    }
}

pub(super) async fn login_and_cache(
    base: &Url,
    ca: Option<PathBuf>,
    token: &str,
) -> Result<String, Failure> {
    if !valid_secret(token) {
        return Err(Failure::input("SODA_TOKEN must be a current session or token secret"));
    }
    let http = http(ca).await?;
    let target = base.join("api/v1/login").map_err(|_| network())?;
    let response = http
        .post(target)
        .json(&serde_json::json!({ "token": token }))
        .send()
        .await
        .map_err(|_| network())?;
    if response.status() == StatusCode::UNAUTHORIZED {
        return Err(unauthorized());
    }
    let mut cookies = response.headers().get_all(header::SET_COOKIE).iter();
    let cookie = cookies
        .next()
        .and_then(|v| v.to_str().ok())
        .ok_or_else(network)?;
    if cookies.next().is_some() {
        return Err(network());
    }
    let (name, value) = cookie
        .split(';')
        .next()
        .and_then(|v| v.split_once('='))
        .ok_or_else(network)?;
    if name != "soda_rust_session" || !valid_secret(value) {
        return Err(network());
    }
    let value = value.to_owned();
    let result: AuthResult =
        serde_json::from_slice(&body(response).await?).map_err(|_| network())?;
    if !result.authenticated {
        return Err(network());
    }
    if let Some(store) = SessionStore::default_store() {
        store.set(base.as_str(), &value);
    }
    Ok(value)
}

pub(super) fn secret_for_url(name: &str, url: Option<&str>) -> Result<String, Failure> {
    let value = if matches!(name, "SODA_TOKEN" | "SODA_SESSION")
        && let Some(token) = CLI_TOKEN.get()
    {
        token.clone()
    } else if let Ok(env_val) = std::env::var(name) {
        env_val
    } else if name == "SODA_TOKEN"
        && let Ok(env_val) = std::env::var("SODACTL_TOKEN")
    {
        env_val
    } else if name == "SODA_SESSION"
        && let Some(store) = SessionStore::default_store()
        && let Some(cached) = store.get(url.unwrap_or(&default_url()))
    {
        cached
    } else {
        return Err(Failure::input(format!("{name} is required")));
    };
    if !valid_secret(&value) {
        return Err(Failure::input(format!(
            "{name} must be a current session or token secret"
        )));
    }
    Ok(value)
}

pub(super) fn secret(name: &str) -> Result<String, Failure> {
    secret_for_url(name, None)
}
fn valid_secret(value: &str) -> bool {
    value.len() == 43
        && URL_SAFE_NO_PAD
            .decode(value)
            .is_ok_and(|bytes| bytes.len() == 32 && URL_SAFE_NO_PAD.encode(bytes) == value)
}
pub(super) fn default_url() -> String {
    std::env::var("SODACTL_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("SODA_SERVER_URL")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| "http://127.0.0.1:7780".to_owned())
}
fn endpoint(args: &[OsString]) -> Result<(String, Url, Option<PathBuf>), Failure> {
    let command = args
        .first()
        .and_then(|s| s.to_str())
        .ok_or_else(|| Failure::input(super::USAGE))?;
    if !matches!(command, "login" | "session" | "state" | "logout") {
        return Err(Failure::input(super::USAGE));
    }
    let mut url_raw: Option<String> = None;
    let mut ca: Option<PathBuf> = None;
    let mut idx = 1usize;
    while idx < args.len() {
        if args[idx] == "--url" {
            let val = args
                .get(idx + 1)
                .and_then(|s| s.to_str())
                .ok_or_else(|| Failure::input("invalid server URL"))?;
            if url_raw.replace(val.to_owned()).is_some() {
                return Err(Failure::input(super::USAGE));
            }
            idx += 2;
        } else if args[idx] == "--ca-file" {
            let val = args
                .get(idx + 1)
                .ok_or_else(|| Failure::input(super::USAGE))?;
            if ca.replace(PathBuf::from(val)).is_some() {
                return Err(Failure::input(super::USAGE));
            }
            idx += 2;
        } else {
            return Err(Failure::input(super::USAGE));
        }
    }
    let raw = url_raw.unwrap_or_else(default_url);
    let (parsed, ca) = server(&raw, ca.as_deref())?;
    Ok((command.into(), parsed, ca))
}
pub(super) fn server(
    raw: &str,
    ca: Option<&std::path::Path>,
) -> Result<(Url, Option<PathBuf>), Failure> {
    if raw.len() > 2048 || raw.chars().any(char::is_control) {
        return Err(Failure::input("invalid server URL"));
    }
    let parsed = Url::parse(raw).map_err(|_| Failure::input("invalid server URL"))?;
    let loopback = match parsed.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        _ => false,
    };
    if !(parsed.scheme() == "https" || parsed.scheme() == "http" && loopback)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || parsed.path() != "/"
        || parsed.port_or_known_default() == Some(0)
    {
        return Err(Failure::input(
            "expected HTTPS or loopback HTTP without credentials, query, fragment or path",
        ));
    }
    let ca = match ca {
        Some(path) if parsed.scheme() == "https" && path.is_absolute() => Some(path.to_owned()),
        Some(_) => {
            return Err(Failure::input(
                "CA file requires HTTPS and an absolute path",
            ));
        }
        None => None,
    };
    Ok((parsed, ca))
}
async fn body(response: Response) -> Result<Vec<u8>, Failure> {
    bounded_body(response, RESPONSE_BYTES).await
}
pub(super) async fn bounded_body(response: Response, maximum: usize) -> Result<Vec<u8>, Failure> {
    if response.status() == StatusCode::UNAUTHORIZED {
        return Err(unauthorized());
    }
    if !response.status().is_success() {
        return Err(network());
    }
    response_bytes(response, maximum).await
}
pub(super) fn json_response(response: &Response) -> bool {
    let mut types = response.headers().get_all(header::CONTENT_TYPE).iter();
    let content = types
        .next()
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next());
    content == Some("application/json") && types.next().is_none()
}

pub(super) async fn response_bytes(
    mut response: Response,
    maximum: usize,
) -> Result<Vec<u8>, Failure> {
    if response
        .content_length()
        .is_some_and(|n| n > maximum as u64)
    {
        return Err(network());
    }
    let mut result = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| network())? {
        if chunk.len() > maximum - result.len() {
            return Err(network());
        }
        result.extend_from_slice(&chunk);
    }
    Ok(result)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AuthResult {
    authenticated: bool,
}
async fn certificates(path: PathBuf) -> Result<Vec<reqwest::Certificate>, Failure> {
    use sodashitsu_persist::{
        file::{self, BoundedFile, ReadPolicy},
        operation::{OperationPool, Outcome},
    };
    let invalid = || Failure::input("invalid or unsafe CA file");
    let pool = OperationPool::with_limit(2).map_err(|_| invalid())?;
    let operation = pool
        .start(Duration::from_secs(5), move |ctx| {
            let file = BoundedFile::open(
                ctx,
                &path,
                ReadPolicy {
                    max_bytes: 256 * 1024,
                    expected_uid: None,
                    forbidden_mode: 0o022,
                },
            )?;
            let before = file.metadata();
            let bytes = file.read(ctx)?;
            Ok((bytes, file::metadata(ctx, &path)? == before))
        })
        .map_err(|_| invalid())?;
    let (bytes, unchanged) = match operation.wait().await {
        Outcome::Finished(result) => result.map_err(|_| invalid())?,
        Outcome::CommitInProgress(pending) => pending.wait().await.map_err(|_| invalid())?,
        Outcome::Cancelled(monitor) | Outcome::TimedOut(monitor) => {
            monitor.settled().await;
            return Err(invalid());
        }
    };
    if !unchanged {
        return Err(invalid());
    }
    let certs = reqwest::Certificate::from_pem_bundle(&bytes).map_err(|_| invalid())?;
    if certs.is_empty() {
        return Err(invalid());
    }
    Ok(certs)
}
pub(super) async fn http(ca: Option<PathBuf>) -> Result<Client, Failure> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut builder = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(10))
        .http1_only();
    if let Some(path) = ca {
        builder = builder.tls_certs_only(certificates(path).await?);
    }
    let http = builder.build().map_err(|_| network())?;
    Ok(http)
}
async fn request(command: &str, base: Url, ca: Option<PathBuf>) -> Result<String, Failure> {
    let http = http(ca.clone()).await?;
    let route = if command == "login" {
        "api/v1/login"
    } else if command == "logout" {
        "api/v1/logout"
    } else if command == "session" {
        "api/v1/session"
    } else {
        "api/v1/state"
    };
    let target = base.join(route).map_err(|_| network())?;
    if command == "login" {
        let token = secret("SODA_TOKEN")?;
        return login_and_cache(&base, ca, &token).await;
    }
    let session = match secret_for_url("SODA_SESSION", Some(base.as_str())) {
        Ok(s) => s,
        Err(_) if command != "logout" => {
            if let Ok(token) = secret("SODA_TOKEN") {
                login_and_cache(&base, ca.clone(), &token).await?
            } else {
                return Err(Failure::input("SODA_SESSION is required"));
            }
        }
        Err(e) => return Err(e),
    };
    let builder = if command == "logout" {
        http.post(target.clone())
    } else {
        http.get(target.clone())
    };
    let response = builder
        .header(header::COOKIE, format!("soda_rust_session={session}"))
        .send()
        .await
        .map_err(|_| network())?;
    let response = if response.status() == StatusCode::UNAUTHORIZED && command != "logout" {
        if let Some(store) = SessionStore::default_store() {
            store.clear(base.as_str());
        }
        if let Ok(token) = secret("SODA_TOKEN") {
            let fresh = login_and_cache(&base, ca, &token).await?;
            http.get(target)
                .header(header::COOKIE, format!("soda_rust_session={fresh}"))
                .send()
                .await
                .map_err(|_| network())?
        } else {
            response
        }
    } else {
        response
    };
    let bytes = body(response).await?;
    if command == "logout" {
        if let Some(store) = SessionStore::default_store() {
            store.clear(base.as_str());
        }
    }
    if command == "state" {
        let doc = sodashitsu_domain::SessionDocument::parse(&bytes).map_err(|_| network())?;
        String::from_utf8(doc.to_json().map_err(|_| network())?).map_err(|_| network())
    } else {
        let result: AuthResult = serde_json::from_slice(&bytes).map_err(|_| network())?;
        if result.authenticated != (command == "session") {
            return Err(network());
        }
        Ok(serde_json::json!({"authenticated":result.authenticated}).to_string())
    }
}
pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let (command, url, ca) = endpoint(args)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| network())?;
    let result = runtime.block_on(request(&command, url, ca))?;
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{result}").map_err(Failure::io)?;
    stdout.flush().map_err(Failure::io)
}
