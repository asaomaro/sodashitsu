use super::navigation;
use crate::Error;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hyper::{HeaderMap, Method, Request, StatusCode, header};
use sodashitsu_protocol::web_preview::{http, offers::Endpoint};
use std::{
    collections::VecDeque,
    io,
    net::{Ipv4Addr, Ipv6Addr},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use subtle::ConstantTimeEq;
use tokio::time::Instant;
use url::{Host, Url};
use uuid::Uuid;

pub(super) const BOOTSTRAP: &str = "/.soda-preview/bootstrap";
pub(super) const AUTHORIZE: &str = "/.soda-preview/authorize";
pub(super) const COOKIE: &str = "__Host-soda-preview";
pub(super) const AUTHORIZATION_BYTES: usize = 2048;
pub(super) const LEASE: Duration = Duration::from_secs(30 * 60);

pub(super) enum Route {
    Bootstrap { already_authorized: bool },
    Redirect,
    Authorize,
    Http(http::Path),
    AppSocket(http::Path),
    Reject(StatusCode),
}

pub(super) struct Access {
    host: String,
    origin: String,
    parent: String,
    deadline: Instant,
    endpoint: Endpoint,
    credential: String,
    ticket: String,
    state: Mutex<State>,
    #[cfg(test)]
    pub(super) write_barrier: WriteBarrier,
}

#[derive(Default)]
struct State {
    closed: bool,
    issued: bool,
    observed: VecDeque<Uuid>,
}

impl Access {
    pub(super) fn new(port: u16, parent: &str, lease: Duration) -> Result<Self, Error> {
        if !valid_parent(parent) || !(Duration::from_secs(1)..=LEASE).contains(&lease) {
            return Err(Error::InvalidInput("invalid preview origin or lease"));
        }
        let id = sodashitsu_domain::new_id().map_err(|_| random_failure())?;
        let host = format!("p{}.localhost:{port}", id.simple());
        let origin = format!("http://{host}");
        let ticket = random_value::<32>()?;
        let credential = random_value::<32>()?;
        let expiration = SystemTime::now()
            .checked_add(lease)
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .and_then(|time| u64::try_from(time.as_millis()).ok())
            .ok_or_else(|| Error::InvalidInput("invalid preview expiration"))?;
        let endpoint = Endpoint::new(
            origin.clone(),
            format!("{origin}{BOOTSTRAP}#{ticket}"),
            expiration,
        )
        .ok_or_else(|| Error::InvalidInput("invalid preview endpoint"))?;
        Ok(Self {
            host,
            origin,
            parent: parent.to_owned(),
            deadline: Instant::now() + lease,
            endpoint,
            credential,
            ticket,
            state: Mutex::default(),
            #[cfg(test)]
            write_barrier: WriteBarrier::default(),
        })
    }

    pub(super) fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    pub(super) fn deadline(&self) -> Instant {
        self.deadline
    }

    pub(super) fn parent(&self) -> &str {
        &self.parent
    }

    pub(super) fn close(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.closed = true;
            state.observed.clear();
        }
    }

    pub(super) fn observe_navigation(&self, id: Uuid, cutoff: Option<Instant>) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let now = Instant::now();
        if self.current(&state, now)
            && cutoff.is_none_or(|cutoff| now < cutoff)
            && state.observed.len() < 8
            && !state.observed.contains(&id)
        {
            state.observed.push_back(id);
        }
    }

    pub(super) fn pending_navigation(&self) -> Option<Uuid> {
        let state = self.state.lock().ok()?;
        if self.current(&state, Instant::now()) {
            state.observed.front().copied()
        } else {
            None
        }
    }

    pub(super) fn confirmed_navigation(&self, id: Uuid) {
        if let Ok(mut state) = self.state.lock()
            && state.observed.front() == Some(&id)
        {
            state.observed.pop_front();
        }
    }

    #[cfg(test)]
    pub(super) fn take_navigation(&self) -> Option<Uuid> {
        let mut state = self.state.lock().ok()?;
        if self.current(&state, Instant::now()) {
            state.observed.pop_front()
        } else {
            None
        }
    }

    pub(super) fn publish<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        let state = self.state.lock().ok()?;
        self.current(&state, Instant::now()).then(effect)
    }

    fn current(&self, state: &State, now: Instant) -> bool {
        !state.closed && now < self.deadline
    }

    pub(super) fn route<T>(&self, request: &Request<T>) -> Route {
        self.route_with_clock(request, Instant::now)
    }

    fn route_with_clock<T>(&self, request: &Request<T>, clock: impl FnOnce() -> Instant) -> Route {
        let denied = Route::Reject(StatusCode::FORBIDDEN);
        let Ok(state) = self.state.lock() else {
            return denied;
        };
        let headers = request.headers();
        if !self.current(&state, clock())
            || unique(headers, header::HOST) != Some(Some(self.host.as_str()))
            || request.uri().authority().is_some()
            || request.uri().scheme().is_some()
        {
            return denied;
        }

        let Some(resource) = request.uri().path_and_query() else {
            return denied;
        };
        let raw = resource.as_str();
        let authenticated = self.authenticated(headers);
        if raw == BOOTSTRAP && request.method() == Method::GET {
            return if authenticated && !navigation::iframe(headers) {
                Route::Redirect
            } else {
                Route::Bootstrap {
                    already_authorized: authenticated,
                }
            };
        }
        let origin = unique(headers, header::ORIGIN);
        let matching_origin = origin == Some(Some(self.origin.as_str()));
        if raw == AUTHORIZE && request.method() == Method::POST {
            return if matching_origin
                && !state.issued
                && unique(headers, header::CONTENT_TYPE) == Some(Some("text/plain"))
            {
                Route::Authorize
            } else {
                denied
            };
        }
        if !authenticated || raw.starts_with("/.soda-preview/") {
            return denied;
        }
        let Some(path) = http::Path::parse(raw.to_owned()) else {
            return denied;
        };
        if upgrade_requested(headers) {
            return if matching_origin {
                Route::AppSocket(path)
            } else {
                denied
            };
        }
        let safe = matches!(*request.method(), Method::GET | Method::HEAD);
        if !matching_origin && !(safe && origin == Some(None)) {
            return denied;
        }
        if http::Verb::parse(request.method().as_str()).is_none() {
            return Route::Reject(StatusCode::METHOD_NOT_ALLOWED);
        }
        Route::Http(path)
    }

    fn authenticated(&self, headers: &HeaderMap) -> bool {
        let mut matched = None;
        for header in headers.get_all(header::COOKIE) {
            let Ok(value) = header.to_str() else {
                return false;
            };
            for cookie in value.split(';') {
                if let Some((COOKIE, value)) = cookie.trim().split_once('=') {
                    if matched.replace(value).is_some() {
                        return false;
                    }
                }
            }
        }
        matched.is_some_and(|value| equals(value.as_bytes(), self.credential.as_bytes()))
    }

    pub(super) fn authorize(&self, body: &[u8]) -> Option<header::HeaderValue> {
        self.authorize_with_clock(body, Instant::now)
    }

    fn authorize_with_clock(
        &self,
        body: &[u8],
        clock: impl FnOnce() -> Instant,
    ) -> Option<header::HeaderValue> {
        let mut state = self.state.lock().ok()?;
        let now = clock();
        if !self.current(&state, now) || state.issued || !equals(body, self.ticket.as_bytes()) {
            return None;
        }
        let age = self.deadline.duration_since(now).as_secs().max(1);
        let value = header::HeaderValue::from_str(&format!(
            "{COOKIE}={}; Path=/; HttpOnly; Secure; SameSite=None; Max-Age={age}",
            self.credential,
        ))
        .ok()?;
        state.issued = true;
        Some(value)
    }
}

pub(crate) fn valid_parent(value: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    if url.origin().ascii_serialization() != value
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    match url.scheme() {
        "https" => true,
        "http" => match url.host() {
            Some(Host::Domain(domain)) => domain == "localhost",
            Some(Host::Ipv4(address)) => address == Ipv4Addr::LOCALHOST,
            Some(Host::Ipv6(address)) => address == Ipv6Addr::LOCALHOST,
            None => false,
        },
        _ => false,
    }
}

fn upgrade_requested(headers: &HeaderMap) -> bool {
    headers.contains_key(header::UPGRADE)
        || headers.contains_key(header::SEC_WEBSOCKET_KEY)
        || headers.contains_key(header::SEC_WEBSOCKET_VERSION)
        || headers.get_all(header::CONNECTION).iter().any(|value| {
            value.to_str().is_ok_and(|value| {
                value
                    .split(',')
                    .any(|item| item.trim().eq_ignore_ascii_case("upgrade"))
            })
        })
}

/// Outer None means multiple or invalid values, inner None means absent.
pub(crate) fn unique(headers: &HeaderMap, name: header::HeaderName) -> Option<Option<&str>> {
    let list = headers.get_all(name);
    let mut values = list.iter();
    let first = values
        .next()
        .map(header::HeaderValue::to_str)
        .transpose()
        .ok()?;
    values.next().is_none().then_some(first)
}

pub(super) fn random_value<const N: usize>() -> Result<String, Error> {
    Ok(URL_SAFE_NO_PAD.encode(random_bytes::<N>()?))
}

pub(crate) fn random_bytes<const N: usize>() -> Result<[u8; N], Error> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| random_failure())?;
    Ok(bytes)
}

fn random_failure() -> Error {
    Error::Io(io::Error::other("preview random source unavailable"))
}

fn equals(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct WriteBarrier {
    pub(super) hold: std::sync::atomic::AtomicBool,
    pub(super) reached: tokio::sync::Notify,
    wake: futures_util::task::AtomicWaker,
}

#[cfg(test)]
impl WriteBarrier {
    pub(super) fn blocked(&self, cx: &std::task::Context<'_>) -> bool {
        self.wake.register(cx.waker());
        let holding = self.hold.load(std::sync::atomic::Ordering::Acquire);
        if holding {
            self.reached.notify_one();
        }
        holding
    }

    pub(super) fn release(&self) {
        self.hold.store(false, std::sync::atomic::Ordering::Release);
        self.wake.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acceptance_clock_is_read_under_the_lock_before_admission_or_consumption() {
        let access =
            Access::new(18081, "https://soda.example.test", Duration::from_secs(5)).unwrap();
        let request = Request::builder()
            .uri(BOOTSTRAP)
            .header(header::HOST, &access.host)
            .body(())
            .unwrap();
        let after_waiting = || {
            assert!(matches!(
                access.state.try_lock(),
                Err(std::sync::TryLockError::WouldBlock)
            ));
            access.deadline
        };
        assert!(matches!(
            access.route_with_clock(&request, after_waiting),
            Route::Reject(StatusCode::FORBIDDEN)
        ));
        assert!(
            access
                .authorize_with_clock(access.ticket.as_bytes(), after_waiting)
                .is_none()
        );
        assert!(!access.state.lock().unwrap().issued);
    }
}
