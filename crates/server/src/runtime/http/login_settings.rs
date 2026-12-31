use super::*;
use axum::Extension;
use std::{collections::HashMap, net::IpAddr, time::Instant};

#[derive(Default)]
pub(in crate::runtime) struct LoginAttempts(HashMap<IpAddr, Vec<Instant>>);
impl LoginAttempts {
    fn check(&mut self, ip: IpAddr, now: Instant) -> Option<u64> {
        self.0.retain(|_, entries| {
            entries.retain(|t| now.duration_since(*t) < Duration::from_secs(3600));
            !entries.is_empty()
        });
        if !self.0.contains_key(&ip) && self.0.len() >= 4096 {
            return Some(3600);
        }
        let entries = self.0.get(&ip)?;
        let recent: Vec<_> = entries
            .iter()
            .filter(|t| now.duration_since(**t) < Duration::from_secs(60))
            .collect();
        let minute = (recent.len() >= 5).then(|| {
            Duration::from_secs(60).saturating_sub(now.duration_since(*recent[recent.len() - 5]))
        });
        let hour = (entries.len() >= 20).then(|| {
            Duration::from_secs(3600)
                .saturating_sub(now.duration_since(entries[entries.len() - 20]))
        });
        minute
            .into_iter()
            .chain(hour)
            .max()
            .map(|d| ((d.as_millis() + 999) / 1000).max(1) as u64)
    }
    fn failed(&mut self, ip: IpAddr, now: Instant) {
        if !self.0.contains_key(&ip) && self.0.len() >= 4096 {
            return;
        }
        self.0.entry(ip).or_default().push(now);
    }
}
fn limited(seconds: u64) -> Response {
    let mut response = failure(StatusCode::TOO_MANY_REQUESTS);
    if let Ok(value) = seconds.to_string().parse() {
        response.headers_mut().insert(header::RETRY_AFTER, value);
    }
    response
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Login {
    token: String,
    method: Option<String>,
}
pub(super) async fn local_login(
    State(shared): State<Arc<Shared>>,
    peer: Option<Extension<super::super::transport::AcceptedIp>>,
    preview_peer: Option<Extension<preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
) -> Response {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    if shared.actor.is_some() {
        return failure(StatusCode::FORBIDDEN);
    }
    if !shared.clients.login_allowed() {
        return limited(1);
    }
    let Some(Extension(peer)) = peer else {
        return failure(StatusCode::FORBIDDEN);
    };
    let local_peer_ok = preview_peer
        .as_ref()
        .map(|Extension(p)| p.is_local_settings(&headers))
        .unwrap_or_else(|| peer.0.is_loopback());
    if !local_peer_ok
        || !peer.0.is_loopback()
        || headers.contains_key("x-forwarded-for")
        || headers.contains_key("forwarded")
        || headers.contains_key("x-real-ip")
    {
        return failure(StatusCode::FORBIDDEN);
    }
    let Some(version) = shared.auth.credential_version() else {
        return failure(StatusCode::UNAUTHORIZED);
    };
    let Ok(mut operation) = shared.auth.submit(Command::IssueSession {
        expected_version: Some(version),
    }) else {
        return failure(StatusCode::SERVICE_UNAVAILABLE);
    };
    let https_origin = single(&headers, "origin").is_some_and(|o| o.starts_with("https://"));
    match operation.wait().await {
        Ok(Reply::Session { session_id: id }) if shared.clients.status() == Status::Running => {
            let secure = shared.access.secure || https_origin;
            shared
                .auth
                .with_normal_session(&id, version, || {
                    let Ok(cookie) = shared.auth.cookies().build_set(&id, secure) else {
                        return failure(StatusCode::SERVICE_UNAVAILABLE);
                    };
                    let Ok(cookie) = cookie.parse::<axum::http::HeaderValue>() else {
                        return failure(StatusCode::SERVICE_UNAVAILABLE);
                    };
                    let mut response = Json(json!({"authenticated":true})).into_response();
                    response.headers_mut().insert(header::SET_COOKIE, cookie);
                    response
                })
                .unwrap_or_else(|| failure(StatusCode::UNAUTHORIZED))
        }
        Ok(_) => failure(StatusCode::UNAUTHORIZED),
        Err(_) => failure(StatusCode::SERVICE_UNAVAILABLE),
    }
}

pub(super) async fn login(
    State(shared): State<Arc<Shared>>,
    peer: Option<Extension<super::super::transport::AcceptedIp>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    if shared.actor.is_some() {
        return failure(StatusCode::FORBIDDEN);
    }
    if !shared.clients.login_allowed() {
        return limited(1);
    }
    let Some(Extension(peer)) = peer else {
        return failure(StatusCode::FORBIDDEN);
    };
    if single(&headers, "content-type").and_then(|v| v.split(';').next())
        != Some("application/json")
    {
        return failure(StatusCode::BAD_REQUEST);
    }
    let Ok(login) = serde_json::from_slice::<Login>(&body) else {
        return failure(StatusCode::BAD_REQUEST);
    };
    let Ok(attempts) = shared.login_attempts.clone().try_lock_owned() else {
        return limited(1);
    };
    let https_origin = single(&headers, "origin").is_some_and(|o| o.starts_with("https://"));
    match tokio::spawn(login_owned(shared, peer.0, login, attempts, https_origin)).await {
        Ok(response) => response,
        Err(_) => failure(StatusCode::SERVICE_UNAVAILABLE),
    }
}
async fn login_owned(
    shared: Arc<Shared>,
    ip: IpAddr,
    login: Login,
    mut attempts: tokio::sync::OwnedMutexGuard<LoginAttempts>,
    https_origin: bool,
) -> Response {
    if let Some(seconds) = attempts.check(ip, Instant::now()) {
        return limited(seconds);
    }
    let version = shared.auth.credential_version();
    let command = match login.method.as_deref().unwrap_or("token") {
        "token" => match Secret::parse(&login.token) {
            Ok(token) => Command::Login { token },
            Err(_) => {
                attempts.failed(ip, Instant::now());
                return failure(StatusCode::UNAUTHORIZED);
            }
        },
        method @ ("otp" | "totp") => Command::AdditionalLogin {
            method: method.to_owned(),
            code: login.token,
        },
        _ => return failure(StatusCode::BAD_REQUEST),
    };
    let Ok(mut operation) = shared.auth.submit(command) else {
        return failure(StatusCode::SERVICE_UNAVAILABLE);
    };
    match operation.wait().await {
        Ok(Reply::Login {
            session_id: Some(id),
        }) if shared.clients.status() == Status::Running => {
            let Some(version) = version else {
                return failure(StatusCode::UNAUTHORIZED);
            };
            let secure = shared.access.secure || https_origin;
            shared
                .auth
                .with_normal_session(&id, version, || {
                    let Ok(cookie) = shared.auth.cookies().build_set(&id, secure) else {
                        return failure(StatusCode::SERVICE_UNAVAILABLE);
                    };
                    let Ok(cookie) = cookie.parse::<axum::http::HeaderValue>() else {
                        return failure(StatusCode::SERVICE_UNAVAILABLE);
                    };
                    let mut response = Json(json!({"authenticated":true})).into_response();
                    response.headers_mut().insert(header::SET_COOKIE, cookie);
                    response
                })
                .unwrap_or_else(|| failure(StatusCode::UNAUTHORIZED))
        }
        Ok(Reply::Login { session_id: None }) => {
            attempts.failed(ip, Instant::now());
            failure(StatusCode::UNAUTHORIZED)
        }
        Ok(Reply::RateLimited(seconds)) => limited(seconds),
        _ => failure(StatusCode::SERVICE_UNAVAILABLE),
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Settings {
    Issue {},
    Revoke {},
    Begin { label: String },
    Cancel {},
    Confirm { code: String },
    Remove { id: String },
}
fn owner(shared: &Shared, headers: &HeaderMap) -> Option<(Secret, uuid::Uuid)> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    if shared.actor.is_some() {
        return None;
    }
    let id = shared.auth.cookies().parse(single(headers, "cookie"))?;
    let version = shared.auth.credential_version()?;
    shared.auth.with_normal_session(&id, version, || ())?;
    Some((id, version))
}
async fn run(
    shared: Arc<Shared>,
    owner: Secret,
    version: uuid::Uuid,
    action: crate::auth::LoginSettings,
) -> Response {
    let Ok(mut operation) = shared.auth.submit(Command::LoginSettings {
        owner: owner.clone(),
        version,
        action,
    }) else {
        return failure(StatusCode::SERVICE_UNAVAILABLE);
    };
    match operation.wait().await {
        Ok(Reply::Settings(result)) => shared
            .auth
            .with_normal_session(&owner, version, || Json(result).into_response())
            .unwrap_or_else(|| failure(StatusCode::UNAUTHORIZED)),
        Err(crate::auth::Error::AuthenticationChanged) => failure(StatusCode::UNAUTHORIZED),
        Err(crate::auth::Error::InvalidCredential | crate::auth::Error::LimitExceeded) => {
            failure(StatusCode::BAD_REQUEST)
        }
        _ => failure(StatusCode::SERVICE_UNAVAILABLE),
    }
}
pub(super) async fn get(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    let Some((owner, version)) = owner(&shared, &headers) else {
        return failure(StatusCode::UNAUTHORIZED);
    };
    run(shared, owner, version, crate::auth::LoginSettings::Status).await
}
pub(super) async fn post(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some((owner, version)) = owner(&shared, &headers) else {
        return failure(StatusCode::UNAUTHORIZED);
    };
    if single(&headers, "content-type").and_then(|v| v.split(';').next())
        != Some("application/json")
    {
        return failure(StatusCode::BAD_REQUEST);
    }
    let Ok(settings) = serde_json::from_slice::<Settings>(&body) else {
        return failure(StatusCode::BAD_REQUEST);
    };
    let action = match settings {
        Settings::Issue {} => crate::auth::LoginSettings::Issue,
        Settings::Revoke {} => crate::auth::LoginSettings::Revoke,
        Settings::Begin { label } => crate::auth::LoginSettings::Begin { label },
        Settings::Cancel {} => crate::auth::LoginSettings::Cancel,
        Settings::Confirm { code } => crate::auth::LoginSettings::Confirm { code },
        Settings::Remove { id } => crate::auth::LoginSettings::Remove { id },
    };
    run(shared, owner, version, action).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failure_windows_are_per_canonical_peer_and_expire() {
        let mut limiter = LoginAttempts::default();
        let now = Instant::now();
        let ip: IpAddr = "127.0.0.1".parse().unwrap();
        let other: IpAddr = "127.0.0.2".parse().unwrap();
        for _ in 0..5 {
            assert_eq!(limiter.check(ip, now), None);
            limiter.failed(ip, now);
        }
        assert_eq!(limiter.check(ip, now), Some(60));
        assert_eq!(limiter.check(other, now), None);
        assert_eq!(limiter.check(ip, now + Duration::from_secs(60)), None);
        for minute in 1..4 {
            for _ in 0..5 {
                limiter.failed(ip, now + Duration::from_secs(minute * 60));
            }
        }
        assert_eq!(
            limiter.check(ip, now + Duration::from_secs(240)),
            Some(3360)
        );
        assert_eq!(limiter.check(ip, now + Duration::from_secs(3600)), None);
    }
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn http_additional_login_is_single_use_and_settings_require_owner() {
        let f = crate::runtime::http::AgentHttpFixture::new().await;
        let url = f.server.url();
        let settings_url = format!("{url}/api/v1/login-settings");
        let no_owner = f.client.get(&settings_url).send().await.unwrap();
        assert_eq!(no_owner.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(no_owner.headers()[header::CACHE_CONTROL], "no-store");
        let invalid = f
            .client
            .post(&settings_url)
            .header("cookie", &f.cookie)
            .json(&json!({"action":"issue", "code":"unexpected"}))
            .send()
            .await
            .unwrap();
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
        let rejected = f
            .client
            .post(&settings_url)
            .header("cookie", &f.cookie)
            .header("origin", "https://invalid.example")
            .json(&json!({"action":"issue"}))
            .send()
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::FORBIDDEN);
        let issued = f
            .client
            .post(&settings_url)
            .header("cookie", &f.cookie)
            .json(&json!({"action":"issue"}))
            .send()
            .await
            .unwrap();
        assert_eq!(issued.status(), StatusCode::OK);
        let value: serde_json::Value = issued.json().await.unwrap();
        let code = value["code"].as_str().unwrap();
        let login_url = format!("{url}/api/v1/login");
        let accepted = f
            .client
            .post(&login_url)
            .json(&json!({"token":code,"method":"otp"}))
            .send()
            .await
            .unwrap();
        assert_eq!(accepted.status(), StatusCode::OK);
        let cookie = accepted.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let status = f
            .client
            .get(&settings_url)
            .header("cookie", cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(status.status(), StatusCode::OK);
        let replay = f
            .client
            .post(&login_url)
            .json(&json!({"token":code,"method":"otp"}))
            .send()
            .await
            .unwrap();
        assert_eq!(replay.status(), StatusCode::UNAUTHORIZED);
        f.finish().await;
    }
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn cancelled_slow_login_keeps_its_slot_until_save_finishes() {
        let f = crate::runtime::http::AgentHttpFixture::new().await;
        let (entered, release) = f.server.shared.files.pause_next_auth_save();
        let url = format!("{}/api/v1/login", f.server.url());
        let client = f.client.clone();
        let token = f.token.expose().to_owned();
        let request_url = url.clone();
        let request = tokio::spawn(async move {
            client
                .post(request_url)
                .json(&json!({"token":token}))
                .send()
                .await
        });
        tokio::time::timeout(Duration::from_secs(2), entered)
            .await
            .unwrap()
            .unwrap();
        request.abort();
        let _ = request.await;
        let response = f
            .client
            .post(&url)
            .json(&json!({"token":f.token.expose()}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(response.headers()[header::RETRY_AFTER], "1");
        release.send(()).unwrap();
        let guard = tokio::time::timeout(
            Duration::from_secs(2),
            f.server.shared.login_attempts.lock(),
        )
        .await
        .unwrap();
        drop(guard);
        let response = f
            .client
            .post(&url)
            .json(&json!({"token":f.token.expose()}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        f.finish().await;
    }
}
