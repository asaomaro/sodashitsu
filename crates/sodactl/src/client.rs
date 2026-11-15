use super::Failure;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, Response, StatusCode, Url, header};
use serde::Deserialize;
use std::{
    ffi::OsString,
    io::{self, Write},
    time::Duration,
};

const RESPONSE_BYTES: usize = 4 * 1024 * 1024 + 8192;
fn network() -> Failure {
    Failure {
        name: "NetworkError",
        message: "server request failed or response was invalid".into(),
        code: 1,
    }
}
fn unauthorized() -> Failure {
    Failure {
        name: "AuthenticationError",
        message: "authentication rejected".into(),
        code: 3,
    }
}
fn secret(name: &str) -> Result<String, Failure> {
    let value = std::env::var(name).map_err(|_| Failure::input(format!("{name} is required")))?;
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
fn endpoint(args: &[OsString]) -> Result<(String, Url), Failure> {
    if args.len() != 3 || args[1] != "--url" {
        return Err(Failure::input(super::USAGE));
    }
    let command = args[0]
        .to_str()
        .ok_or_else(|| Failure::input(super::USAGE))?;
    if !matches!(command, "login" | "session" | "state" | "logout") {
        return Err(Failure::input(super::USAGE));
    }
    let raw = args[2]
        .to_str()
        .ok_or_else(|| Failure::input("invalid loopback URL"))?;
    if raw.len() > 2048 || raw.chars().any(char::is_control) {
        return Err(Failure::input("invalid loopback URL"));
    }
    let parsed = Url::parse(raw).map_err(|_| Failure::input("invalid loopback URL"))?;
    let loopback = match parsed.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        _ => false,
    };
    if parsed.scheme() != "http"
        || !loopback
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || parsed.path() != "/"
        || parsed.port_or_known_default() == Some(0)
    {
        return Err(Failure::input(
            "expected an explicit loopback HTTP URL without credentials, query, fragment or path",
        ));
    }
    Ok((command.into(), parsed))
}
async fn body(mut response: Response) -> Result<Vec<u8>, Failure> {
    if response.status() == StatusCode::UNAUTHORIZED {
        return Err(unauthorized());
    }
    if !response.status().is_success() {
        return Err(network());
    }
    if response
        .content_length()
        .is_some_and(|n| n > RESPONSE_BYTES as u64)
    {
        return Err(network());
    }
    let mut result = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| network())? {
        if chunk.len() > RESPONSE_BYTES - result.len() {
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
async fn request(command: &str, base: Url) -> Result<String, Failure> {
    let http = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(10))
        .http1_only()
        .build()
        .map_err(|_| network())?;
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
    let (command, url) = endpoint(args)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| network())?;
    let result = runtime.block_on(request(&command, url))?;
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{result}").map_err(Failure::io)?;
    stdout.flush().map_err(Failure::io)
}
