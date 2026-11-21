use super::access::{BOOTSTRAP, unique};
use hyper::{HeaderMap, Request, StatusCode, header};
use sodashitsu_protocol::pane_invocation::parse_id;
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};
use url::Url;
use uuid::Uuid;

mod document;

const FETCH_DESTINATION: header::HeaderName = header::HeaderName::from_static("sec-fetch-dest");
const FETCH_MODE: header::HeaderName = header::HeaderName::from_static("sec-fetch-mode");
const PREFIX: &str = "/.soda-preview/bootstrap?navigation=";

#[derive(Default)]
pub(super) struct Navigation {
    candidate: OnceLock<Uuid>,
    wrote: AtomicBool,
    ended: AtomicBool,
}

impl Navigation {
    pub(super) fn select(&self, id: Uuid) {
        let _ = self.candidate.set(id);
    }

    pub(super) fn wrote(&self) {
        if self.candidate.get().is_some() {
            self.wrote.store(true, Ordering::Release);
        }
    }

    pub(super) fn body_ended(&self) {
        if self.candidate.get().is_some() {
            self.ended.store(true, Ordering::Release);
        }
    }

    pub(super) fn completed(&self) -> Option<Uuid> {
        if self.wrote.load(Ordering::Acquire) && self.ended.load(Ordering::Acquire) {
            return self.candidate.get().copied();
        }
        None
    }
}

pub(super) fn iframe(headers: &HeaderMap) -> bool {
    unique(headers, FETCH_DESTINATION) == Some(Some("iframe"))
        && unique(headers, FETCH_MODE) == Some(Some("navigate"))
}

pub(super) fn take_referer<T>(request: &mut Request<T>, origin: &str) -> Option<Uuid> {
    let id = if request.method() == hyper::Method::GET && iframe(request.headers()) {
        unique(request.headers(), header::REFERER)
            .flatten()
            .and_then(|referer| referer.strip_prefix(origin)?.strip_prefix(PREFIX))
            .and_then(parse_id)
    } else {
        None
    };
    let reserved = request
        .headers()
        .get_all(header::REFERER)
        .iter()
        .any(|value| {
            value.to_str().is_ok_and(|referer| {
                referer
                    .strip_prefix(origin)
                    .is_some_and(|path| path == BOOTSTRAP || path.starts_with(PREFIX))
            })
        });
    if reserved {
        request.headers_mut().remove(header::REFERER);
    }
    id
}

pub(super) fn continues(status: StatusCode, headers: &HeaderMap, origin: &str, path: &str) -> bool {
    if !matches!(
        status,
        StatusCode::MOVED_PERMANENTLY
            | StatusCode::FOUND
            | StatusCode::SEE_OTHER
            | StatusCode::TEMPORARY_REDIRECT
            | StatusCode::PERMANENT_REDIRECT
    ) {
        return false;
    }
    let Some(Some(location)) = unique(headers, header::LOCATION) else {
        return false;
    };
    let Ok(current) = Url::parse(&format!("{origin}{path}")) else {
        return false;
    };
    current.join(location).is_ok_and(|target| {
        target.origin() == current.origin()
            && target.username().is_empty()
            && target.password().is_none()
    })
}

pub(super) fn document_allowed(headers: &HeaderMap, origin: &str, parent: &str) -> bool {
    document::allows(headers, origin, parent)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: &str = "http://p0123456789abcdef0123456789abcdef.localhost:5173";
    const ID: &str = "00000000-0000-0000-0000-000000000003";

    #[test]
    fn reserved_referer_is_removed_even_when_it_cannot_indicate_a_navigation() {
        for (destination, mode, referer, observed, stripped) in [
            (
                "iframe",
                "navigate",
                format!("{ORIGIN}{PREFIX}{ID}"),
                true,
                true,
            ),
            (
                "script",
                "no-cors",
                format!("{ORIGIN}{PREFIX}{ID}"),
                false,
                true,
            ),
            (
                "iframe",
                "navigate",
                format!("{ORIGIN}{PREFIX}{ID}&extra=true"),
                false,
                true,
            ),
            (
                "iframe",
                "navigate",
                format!("{ORIGIN}{BOOTSTRAP}"),
                false,
                true,
            ),
            (
                "iframe",
                "navigate",
                format!("{ORIGIN}/actual"),
                false,
                false,
            ),
            (
                "iframe",
                "navigate",
                format!("http://127.0.0.1:5173{PREFIX}{ID}"),
                false,
                false,
            ),
        ] {
            let mut request = Request::builder()
                .uri("/app")
                .header(FETCH_DESTINATION, destination)
                .header(FETCH_MODE, mode)
                .header(header::REFERER, referer)
                .body(())
                .unwrap();
            assert_eq!(take_referer(&mut request, ORIGIN).is_some(), observed);
            assert_eq!(!request.headers().contains_key(header::REFERER), stripped);
        }
    }
}
