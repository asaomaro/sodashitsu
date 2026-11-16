//! Embedded, fixed public paths. No request-controlled filesystem reads.
use axum::{
    body::Body,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; font-src 'self'; img-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'; object-src 'none'; frame-src 'self'";
const STATIC_CSP: &str = "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'self'; frame-src 'none'; object-src 'none'; sandbox allow-scripts allow-forms";
const SCRIPT_CSP: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; base-uri 'none'; form-action 'none'; frame-ancestors 'self'; frame-src 'none'; object-src 'none'; sandbox allow-scripts";
const FRAME_PERMISSIONS: &str = "camera=(), microphone=(), geolocation=(), clipboard-read=(), clipboard-write=(), display-capture=(), fullscreen=(), payment=(), usb=(), serial=(), hid=()";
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
        "/display/static.html" => (
            "text/html; charset=utf-8",
            include_bytes!("../../../../web/dist/display/static.html"),
        ),
        "/display/script.html" => (
            "text/html; charset=utf-8",
            include_bytes!("../../../../web/dist/display/script.html"),
        ),
        "/assets/display-static.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../../../../web/dist/assets/display-static.js"),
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
    let frame_csp = match uri.path() {
        "/display/static.html" => Some(STATIC_CSP),
        "/display/script.html" => Some(SCRIPT_CSP),
        _ => None,
    };
    for (name, value) in [
        (header::CONTENT_TYPE, content_type),
        (header::CONTENT_SECURITY_POLICY, frame_csp.unwrap_or(CSP)),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-store"),
    ] {
        headers.insert(name, value.parse().unwrap());
    }
    if frame_csp.is_some() {
        headers.insert("permissions-policy", FRAME_PERMISSIONS.parse().unwrap());
    } else {
        headers.insert(header::X_FRAME_OPTIONS, "DENY".parse().unwrap());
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
            "/display/static.html",
            "/display/script.html",
            "/assets/display-static.js",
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
            "/assets/display-script.js",
            "/display/static.html.map",
            "/display/author.html",
        ] {
            assert!(lookup(path).is_none());
        }
    }
    #[tokio::test]
    async fn fixed_frame_headers_keep_main_and_two_sandboxes_distinct() {
        for (path, csp) in [
            ("/", CSP),
            ("/display/static.html", STATIC_CSP),
            ("/display/script.html", SCRIPT_CSP),
        ] {
            let response = serve(path.parse().unwrap()).await;
            let headers = response.headers();
            assert_eq!(headers[header::CONTENT_SECURITY_POLICY], csp);
            assert_eq!(headers[header::CACHE_CONTROL], "no-store");
            assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
            assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
            if path == "/" {
                assert_eq!(headers[header::X_FRAME_OPTIONS], "DENY");
                assert!(csp.contains("frame-src 'self'"));
                assert_eq!(
                    csp.split(';')
                        .map(str::trim)
                        .find(|s| s.starts_with("script-src ")),
                    Some("script-src 'self'")
                );
            } else {
                assert!(headers.get(header::X_FRAME_OPTIONS).is_none());
                assert_eq!(headers["permissions-policy"], FRAME_PERMISSIONS);
                assert!(
                    csp.contains("frame-ancestors 'self'") && csp.contains("form-action 'none'")
                );
            }
        }
        for (csp, scripts, sandbox) in [
            (
                STATIC_CSP,
                "script-src 'self'",
                "sandbox allow-scripts allow-forms",
            ),
            (
                SCRIPT_CSP,
                "script-src 'unsafe-inline'",
                "sandbox allow-scripts",
            ),
        ] {
            assert_eq!(
                csp.split(';')
                    .map(str::trim)
                    .find(|s| s.starts_with("script-src ")),
                Some(scripts)
            );
            assert_eq!(
                csp.split(';')
                    .map(str::trim)
                    .find(|s| s.starts_with("sandbox ")),
                Some(sandbox)
            );
            assert!(!csp.contains("allow-same-origin") && !csp.contains("unsafe-eval"));
        }
    }
    #[test]
    fn script_bridge_is_fixed_inline_without_external_chunks_or_static_dependencies() {
        let (_, html) = lookup("/display/script.html").unwrap();
        let html = std::str::from_utf8(html).unwrap();
        assert_eq!(html.matches("<script>").count(), 1);
        assert!(!html.contains("<script src") && !html.contains("FIXED_BRIDGE"));
        assert!(!html.contains("DOMPurify") && !html.contains("Marked"));
        assert!(!html.contains("/src/") && !html.contains("sourceMappingURL"));
        let (_, html) = lookup("/display/static.html").unwrap();
        assert!(
            std::str::from_utf8(html)
                .unwrap()
                .contains("/assets/display-static.js")
        );
    }
}
