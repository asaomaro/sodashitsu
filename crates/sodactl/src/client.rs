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

pub(super) fn secret(name: &str) -> Result<String, Failure> {
    let value = if matches!(name, "SODA_TOKEN" | "SODA_SESSION")
        && let Some(token) = CLI_TOKEN.get()
    {
        token.clone()
    } else {
        std::env::var(name)
            .or_else(|_| {
                if name == "SODA_TOKEN" {
                    std::env::var("SODACTL_TOKEN")
                } else {
                    Err(std::env::VarError::NotPresent)
                }
            })
            .map_err(|_| Failure::input(format!("{name} is required")))?
    };
    if !valid_secret(&value) {
        return Err(Failure::input(format!(
            "{name} must be a current session or token secret"
        )));
    }
    Ok(value)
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
    let http = http(ca).await?;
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
        let response = http
            .post(target)
            .json(&serde_json::json!({"token":token}))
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
        return Ok(value);
    }
    let session = secret("SODA_SESSION")?;
    let builder = if command == "logout" {
        http.post(target)
    } else {
        http.get(target)
    };
    let response = builder
        .header(header::COOKIE, format!("soda_rust_session={session}"))
        .send()
        .await
        .map_err(|_| network())?;
    let bytes = body(response).await?;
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
