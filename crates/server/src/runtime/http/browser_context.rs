use super::{Shared, authenticated, failure};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use sodashitsu_protocol::browser_context::{BrowserContext, Host, HostOs, Terminal};
use std::sync::Arc;

pub(super) async fn get(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    // The bridge actor is trusted for selected forwarded operations, but this
    // browser-only endpoint must use the normal cookie session exclusively.
    #[cfg(target_os = "linux")]
    if shared.actor.is_some() {
        return failure(StatusCode::UNAUTHORIZED);
    }
    if !authenticated(&headers, &shared) {
        return failure(StatusCode::UNAUTHORIZED);
    }
    Json(context()).into_response()
}

fn context() -> BrowserContext {
    let os = match std::env::consts::OS {
        "linux" => HostOs::Linux,
        "windows" => HostOs::Windows,
        "macos" => HostOs::Darwin,
        _ => HostOs::Other,
    };
    BrowserContext {
        server_version: env!("CARGO_PKG_VERSION").to_owned(),
        host: Host {
            os,
            hostname: hostname(),
        },
        terminal: Terminal {
            default_scrollback_lines: sodashitsu_terminal::LiveConfig::default().scrollback,
        },
    }
}

fn valid_hostname(value: &str) -> Option<String> {
    let value = value.strip_suffix('\n').unwrap_or(value);
    if value.is_empty() || value.len() > 255 || value.chars().any(char::is_control) {
        return None;
    }
    Some(value.to_owned())
}

#[cfg(target_os = "linux")]
fn hostname() -> Option<String> {
    use std::io::Read;
    let file = std::fs::File::open("/proc/sys/kernel/hostname").ok()?;
    let mut value = String::new();
    file.take(257).read_to_string(&mut value).ok()?;
    valid_hostname(&value)
}

#[cfg(target_os = "windows")]
fn hostname() -> Option<String> {
    std::env::var("COMPUTERNAME")
        .ok()
        .and_then(|value| valid_hostname(&value))
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn hostname() -> Option<String> {
    None
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::runtime::http::AgentHttpFixture;

    #[test]
    fn browser_context_hostname_validation() {
        assert_eq!(valid_hostname("example\n"), Some("example".into()));
        assert_eq!(valid_hostname(""), None);
        assert_eq!(valid_hostname("bad\nname"), None);
        assert_eq!(valid_hostname(&"x".repeat(256)), None);
        let value = context();
        assert_eq!(value.server_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(value.host.os, HostOs::Linux);
        assert_eq!(
            value.terminal.default_scrollback_lines,
            sodashitsu_terminal::LiveConfig::default().scrollback
        );
        assert!(!crate::runtime::bridge::path_allowed(
            &axum::http::Method::GET,
            sodashitsu_protocol::browser_context::PATH,
            sodashitsu_machines::control::ChannelKind::Http,
        ));
    }

    #[tokio::test]
    async fn browser_context_requires_current_cookie() {
        let f = AgentHttpFixture::new().await;
        let url = format!(
            "{}{}",
            f.server.url(),
            sodashitsu_protocol::browser_context::PATH
        );
        let no_cookie = f.client.get(&url).send().await.unwrap();
        assert_eq!(no_cookie.status(), StatusCode::UNAUTHORIZED);
        let bearer = f
            .client
            .get(&url)
            .bearer_auth(f.token.expose())
            .send()
            .await
            .unwrap();
        assert_eq!(bearer.status(), StatusCode::UNAUTHORIZED);
        let response = f
            .client
            .get(&url)
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["cache-control"], "no-store");
        let value: BrowserContext = response.json().await.unwrap();
        assert_eq!(value, context());
        let logout = f
            .client
            .post(format!("{}/api/v1/logout", f.server.url()))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(logout.status(), StatusCode::OK);
        let expired = f
            .client
            .get(&url)
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(expired.status(), StatusCode::UNAUTHORIZED);
        f.finish().await;
    }
}
