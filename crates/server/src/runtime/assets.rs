//! Embedded, fixed public paths. No request-controlled filesystem reads.
use axum::{
    body::Body,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; font-src 'self'; img-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'; object-src 'none'";
fn lookup(path: &str) -> Option<(&'static str, &'static [u8])> {
    Some(match path {
        "/" => (
            "text/html; charset=utf-8",
            include_bytes!("../../../../web/dist/index.html"),
        ),
        "/assets/app.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../../../../web/dist/assets/app.js"),
        ),
        "/assets/app.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../../../../web/dist/assets/app.css"),
        ),
        "/fonts/nerd-symbols.ttf" => (
            "font/ttf",
            include_bytes!("../../../../web/public/fonts/nerd-symbols.ttf"),
        ),
        "/licenses/web.txt" => (
            "text/plain; charset=utf-8",
            include_bytes!("../../../../web/public/THIRD_PARTY_LICENSES.txt"),
        ),
        _ => return None,
    })
}
pub(super) async fn serve(uri: Uri) -> Response {
    let Some((content_type, bytes)) = lookup(uri.path()) else {
        return super::http::failure(StatusCode::NOT_FOUND);
    };
    let mut response = Body::from(bytes).into_response();
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_TYPE, content_type),
        (header::CONTENT_SECURITY_POLICY, CSP),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_FRAME_OPTIONS, "DENY"),
    ] {
        headers.insert(name, value.parse().unwrap());
    }
    response
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_build_and_public_asset_whitelist() {
        for path in [
            "/",
            "/assets/app.js",
            "/assets/app.css",
            "/fonts/nerd-symbols.ttf",
            "/licenses/web.txt",
        ] {
            let (_, bytes) = lookup(path).unwrap();
            assert!(!bytes.is_empty());
        }
        let (_, html) = lookup("/").unwrap();
        let html = std::str::from_utf8(html).unwrap();
        assert!(html.contains("/assets/app.js") && html.contains("/assets/app.css"));
        assert!(!html.contains("/src/") && !html.contains("localhost"));
        for path in [
            "/index.html",
            "/src/main.ts",
            "/assets/app.js.map",
            "/assets/../index.html",
            "/%2e%2e/auth.json",
            "/auth.json",
            "/fonts/LICENSE",
        ] {
            assert!(lookup(path).is_none());
        }
    }
}
