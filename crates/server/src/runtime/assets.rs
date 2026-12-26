//! Embedded, fixed public paths. No request-controlled filesystem reads.
use axum::{
    body::Body,
    extract::State,
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; font-src 'self'; img-src 'self' blob:; media-src blob:; base-uri 'none'; form-action 'self'; frame-ancestors 'none'; object-src 'none'; frame-src 'self'";
const PREVIEW_FRAME_SOURCE: &str = " http://*.localhost:*";
// A fixed inline hash also works in WebKit's opaque-origin sandbox.
const STATIC_CSP: &str = concat!(
    "default-src 'none'; script-src 'sha256-",
    include_str!("../../../../web/dist/display/static.sha256"),
    "'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'self'; frame-src 'none'; object-src 'none'; sandbox allow-scripts allow-forms"
);
const SCRIPT_CSP: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; base-uri 'none'; form-action 'none'; frame-ancestors 'self'; frame-src 'none'; object-src 'none'; sandbox allow-scripts";
const QUESTION_MARKDOWN_CSP: &str = "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'self'; frame-src 'none'; object-src 'none'; connect-src 'none'; worker-src 'none'; sandbox allow-scripts allow-popups allow-popups-to-escape-sandbox";
const QUESTION_HTML_CSP: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; base-uri 'none'; form-action 'none'; frame-ancestors 'self'; frame-src 'none'; object-src 'none'; connect-src 'none'; worker-src 'none'; sandbox allow-scripts";
const QUESTION_HTML_PAGE: &str = concat!(
    "<!doctype html><html lang=\"ja\"><meta charset=\"utf-8\"><title>成果物</title><script>\n",
    include_str!("../../../../web/public/ask-view/bootstrap.js"),
    "\n",
    include_str!("../../../../web/public/ask-view/html.js"),
    "\n</script></html>",
);
pub(super) const FRAME_PERMISSIONS: &str = "camera=(), microphone=(), geolocation=(), clipboard-read=(), clipboard-write=(), display-capture=(), fullscreen=(), payment=(), usb=(), serial=(), hid=()";
fn lookup(path: &str) -> Option<(&'static str, &'static [u8])> {
    Some(match path {
        "/" | "/desktop-view" | "/desktop-host" => (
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
        "/assets/microphoneWorklet.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../../../../web/dist/assets/microphoneWorklet.js"),
        ),
        "/theme-boot.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../../../../web/public/theme-boot.js"),
        ),
        "/logo.svg" | "/favicon.ico" => (
            "image/svg+xml",
            include_bytes!("../../../../web/public/logo.svg"),
        ),
        "/display/static.html" => (
            "text/html; charset=utf-8",
            include_bytes!("../../../../web/dist/display/static.html"),
        ),
        "/display/script.html" => (
            "text/html; charset=utf-8",
            include_bytes!("../../../../web/dist/display/script.html"),
        ),
        "/ask-view/markdown.html" => (
            "text/html; charset=utf-8",
            include_bytes!("../../../../web/public/ask-view/markdown.html"),
        ),
        "/ask-view/html.html" => ("text/html; charset=utf-8", QUESTION_HTML_PAGE.as_bytes()),
        "/ask-view/bootstrap.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../../../../web/public/ask-view/bootstrap.js"),
        ),
        "/ask-view/markdown.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../../../../web/public/ask-view/markdown.js"),
        ),
        "/ask-view/links.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../../../../web/public/ask-view/links.js"),
        ),
        "/ask-view/vendor/marked.umd.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../../../../web/public/ask-view/vendor/marked.umd.js"),
        ),
        "/ask-view/vendor/mermaid.min.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../../../../web/public/ask-view/vendor/mermaid.min.js"),
        ),
        "/ask-view/vendor/LICENSE-marked.txt" => (
            "text/plain; charset=utf-8",
            include_bytes!("../../../../web/public/ask-view/vendor/LICENSE-marked.txt"),
        ),
        "/ask-view/vendor/LICENSE-mermaid.txt" => (
            "text/plain; charset=utf-8",
            include_bytes!("../../../../web/public/ask-view/vendor/LICENSE-mermaid.txt"),
        ),
        "/fonts/nerd-symbols.ttf" | "/fonts/nerd-symbols/SymbolsNerdFontMono-Regular.ttf" => (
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
fn script_origin(access: &super::tls::Access, headers: &HeaderMap) -> Option<String> {
    let mut values = headers.get_all(header::HOST).iter();
    let host = values.next()?.to_str().ok()?;
    if values.next().is_some() || !access.allows_authority(host) {
        return None;
    }
    Some(format!("{}://{host}", access.scheme()))
}
pub(super) async fn serve(
    State(shared): State<Arc<super::Shared>>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    let origin = if uri.path() == "/display/script.html" && shared.artifacts.is_some() {
        match script_origin(&shared.access, &headers) {
            Some(origin) => Some(origin),
            None => return super::http::failure(StatusCode::FORBIDDEN),
        }
    } else {
        None
    };
    serve_fixed(uri, origin.as_deref())
}
fn disk_override_rel(path: &str) -> Option<&'static str> {
    Some(match path {
        "/" | "/desktop-view" | "/desktop-host" => "index.html",
        "/assets/app.js" => "assets/app.js",
        "/assets/app.css" => "assets/app.css",
        "/assets/microphoneWorklet.js" => "assets/microphoneWorklet.js",
        "/display/static.html" => "display/static.html",
        "/display/script.html" => "display/script.html",
        _ => return None,
    })
}
fn web_dist_override_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("SODA_WEB_DIST_DIR")?;
    let path = PathBuf::from(dir);
    path.is_absolute().then_some(path)
}
fn lookup_bytes(path: &str) -> Option<(&'static str, Cow<'static, [u8]>, Option<String>)> {
    let (content_type, embedded) = lookup(path)?;
    if let Some(dir) = web_dist_override_dir()
        && let Some(rel) = disk_override_rel(path)
        && let Ok(bytes) = std::fs::read(dir.join(rel))
    {
        let static_csp = if path == "/display/static.html" {
            std::fs::read_to_string(dir.join("display/static.sha256"))
                .ok()
                .map(|hash| {
                    format!(
                        "default-src 'none'; script-src 'sha256-{}'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'self'; frame-src 'none'; object-src 'none'; sandbox allow-scripts allow-forms",
                        hash.trim()
                    )
                })
        } else {
            None
        };
        return Some((content_type, Cow::Owned(bytes), static_csp));
    }
    Some((content_type, Cow::Borrowed(embedded), None))
}
fn serve_fixed(uri: Uri, origin: Option<&str>) -> Response {
    let Some((content_type, bytes, disk_static_csp)) = lookup_bytes(uri.path()) else {
        return super::http::failure(StatusCode::NOT_FOUND);
    };
    let mut response = match bytes {
        Cow::Borrowed(slice) => Body::from(slice).into_response(),
        Cow::Owned(vec) => Body::from(vec).into_response(),
    };
    let headers = response.headers_mut();
    let frame_csp = match uri.path() {
        "/display/static.html" => Some(disk_static_csp.unwrap_or_else(|| STATIC_CSP.to_owned())),
        "/ask-view/markdown.html" => Some(QUESTION_MARKDOWN_CSP.to_owned()),
        "/ask-view/html.html" => Some(QUESTION_HTML_CSP.to_owned()),
        "/display/script.html" => Some(origin.map_or_else(
            || SCRIPT_CSP.to_owned(),
            |origin| {
                SCRIPT_CSP.replace(
                    "frame-src 'none'",
                    &format!("frame-src {origin}/display-artifacts/"),
                )
            },
        )),
        _ => None,
    };
    let management_csp = (uri.path() == "/").then(|| format!("{CSP}{PREVIEW_FRAME_SOURCE}"));
    for (name, value) in [
        (header::CONTENT_TYPE, content_type),
        (
            header::CONTENT_SECURITY_POLICY,
            frame_csp
                .as_deref()
                .or(management_csp.as_deref())
                .unwrap_or(CSP),
        ),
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
            "/assets/microphoneWorklet.js",
            "/theme-boot.js",
            "/logo.svg",
            "/display/static.html",
            "/display/script.html",
            "/ask-view/html.html",
            "/ask-view/markdown.html",
            "/ask-view/bootstrap.js",
            "/ask-view/links.js",
            "/ask-view/markdown.js",
            "/ask-view/vendor/marked.umd.js",
            "/ask-view/vendor/mermaid.min.js",
            "/ask-view/vendor/LICENSE-marked.txt",
            "/ask-view/vendor/LICENSE-mermaid.txt",
            "/fonts/nerd-symbols.ttf",
            "/fonts/nerd-symbols/SymbolsNerdFontMono-Regular.ttf",
            "/licenses/web.txt",
        ] {
            let (_, bytes) = lookup(path).unwrap();
            assert!(!bytes.is_empty());
        }
        let (_, html) = lookup("/").unwrap();
        let html = std::str::from_utf8(html).unwrap();
        assert!(
            html.contains("/theme-boot.js")
                && html.contains("/assets/app.js")
                && html.contains("/assets/app.css")
        );
        assert!(!html.contains("/src/") && !html.contains("localhost"));
        for path in [
            "/index.html",
            "/src/main.ts",
            "/assets/app.js.map",
            "/assets/../index.html",
            "/%2e%2e/auth.json",
            "/auth.json",
            "/fonts/LICENSE",
            "/assets/display-static.js",
            "/assets/display-script.js",
            "/display/static.sha256",
            "/display/static.html.map",
            "/display/author.html",
            "/ask-view/html.js",
            "/ask-view/vendor/mermaid.min.js.map",
            "/ask-view/../index.html",
        ] {
            assert!(lookup(path).is_none());
        }
    }
    #[tokio::test]
    async fn fixed_frame_headers_keep_main_and_two_sandboxes_distinct() {
        let management_csp = format!("{CSP}{PREVIEW_FRAME_SOURCE}");
        for (path, csp) in [
            ("/", management_csp.as_str()),
            ("/display/static.html", STATIC_CSP),
            ("/display/script.html", SCRIPT_CSP),
            ("/ask-view/markdown.html", QUESTION_MARKDOWN_CSP),
            ("/ask-view/html.html", QUESTION_HTML_CSP),
        ] {
            let response = serve_fixed(path.parse().unwrap(), None);
            let headers = response.headers();
            assert_eq!(headers[header::CONTENT_SECURITY_POLICY], csp);
            assert_eq!(headers[header::CACHE_CONTROL], "no-store");
            assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
            assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
            if path == "/" {
                assert_eq!(headers[header::X_FRAME_OPTIONS], "DENY");
                assert_eq!(
                    csp.split(';')
                        .map(str::trim)
                        .find(|s| s.starts_with("frame-src ")),
                    Some("frame-src 'self' http://*.localhost:*")
                );
                assert!(csp.contains("script-src 'self';"));
            } else {
                assert!(!csp.contains("localhost"));
                assert!(headers.get(header::X_FRAME_OPTIONS).is_none());
                assert_eq!(headers["permissions-policy"], FRAME_PERMISSIONS);
                assert!(
                    csp.contains("frame-ancestors 'self'") && csp.contains("form-action 'none'")
                );
            }
        }
        let main_script = serve_fixed("/assets/app.js".parse().unwrap(), None);
        assert_eq!(main_script.headers()[header::CONTENT_SECURITY_POLICY], CSP);
        let static_source = format!("script-src 'sha256-{}'", static_script_digest());
        for (csp, scripts, sandbox) in [
            (
                STATIC_CSP,
                static_source.as_str(),
                "sandbox allow-scripts allow-forms",
            ),
            (
                SCRIPT_CSP,
                "script-src 'unsafe-inline'",
                "sandbox allow-scripts",
            ),
            (
                QUESTION_MARKDOWN_CSP,
                "script-src 'self'",
                "sandbox allow-scripts allow-popups allow-popups-to-escape-sandbox",
            ),
            (
                QUESTION_HTML_CSP,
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
    fn static_script_digest() -> String {
        use base64::{Engine, engine::general_purpose::STANDARD};
        use sha2::{Digest, Sha256};
        let (_, html) = lookup("/display/static.html").unwrap();
        let html = std::str::from_utf8(html).unwrap();
        assert_eq!(html.matches("<script>").count(), 1);
        assert!(!html.contains("<script src") && !html.contains("FIXED_BRIDGE"));
        let after_open = html.split_once("<script>").unwrap().1;
        let (script, _) = after_open.split_once("</script>").unwrap();
        STANDARD.encode(Sha256::digest(script.as_bytes()))
    }
    #[test]
    fn script_bridge_is_fixed_inline_without_external_chunks_or_static_dependencies() {
        let (_, html) = lookup("/display/script.html").unwrap();
        let html = std::str::from_utf8(html).unwrap();
        assert_eq!(html.matches("<script>").count(), 1);
        assert!(!html.contains("<script src") && !html.contains("FIXED_BRIDGE"));
        assert!(!html.contains("DOMPurify") && !html.contains("Marked"));
        assert!(!html.contains("/src/") && !html.contains("sourceMappingURL"));
        let (_, html) = lookup("/ask-view/html.html").unwrap();
        let html = std::str::from_utf8(html).unwrap();
        assert_eq!(html.matches("<script>").count(), 1);
        assert!(!html.contains("<script src") && !html.contains("mermaid.min.js"));
        for csp in [QUESTION_HTML_CSP, QUESTION_MARKDOWN_CSP] {
            assert!(csp.contains("connect-src 'none'") && csp.contains("worker-src 'none'"));
        }
    }
    #[test]
    fn only_script_frame_gets_the_exact_validated_origin_artifact_path() {
        let origin = "https://display.example:8443";
        let response = serve_fixed("/display/script.html".parse().unwrap(), Some(origin));
        let csp = response.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        let expected = format!("frame-src {origin}/display-artifacts/");
        assert_eq!(
            csp.split(';')
                .map(str::trim)
                .find(|part| part.starts_with("frame-src ")),
            Some(expected.as_str())
        );
        assert!(
            !csp.contains("frame-src 'self'")
                && !csp.contains("unsafe-eval")
                && !csp.contains("allow-same-origin")
        );
        let management_csp = format!("{CSP}{PREVIEW_FRAME_SOURCE}");
        for (path, expected) in [
            ("/", management_csp.as_str()),
            ("/display/static.html", STATIC_CSP),
        ] {
            let response = serve_fixed(path.parse().unwrap(), Some(origin));
            assert_eq!(
                response.headers()[header::CONTENT_SECURITY_POLICY],
                expected
            );
        }
    }
    #[test]
    fn origin_interpolation_uses_only_a_single_allowed_host_and_current_scheme() {
        let mut access = super::super::tls::Access::new("127.0.0.1:12345".parse().unwrap(), None);
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, "127.0.0.1:12345".parse().unwrap());
        assert_eq!(
            script_origin(&access, &headers).as_deref(),
            Some("http://127.0.0.1:12345")
        );
        headers.insert(header::HOST, "evil.example".parse().unwrap());
        assert!(script_origin(&access, &headers).is_none());
        access.secure = true;
        access.authorities = vec!["[::1]:443".into(), "display.example".into()];
        headers.insert(header::HOST, "[::1]:443".parse().unwrap());
        assert_eq!(
            script_origin(&access, &headers).as_deref(),
            Some("https://[::1]:443")
        );
        headers.insert(header::HOST, "display.example".parse().unwrap());
        assert_eq!(
            script_origin(&access, &headers).as_deref(),
            Some("https://display.example")
        );
        headers.append(header::HOST, "display.example".parse().unwrap());
        assert!(script_origin(&access, &headers).is_none());
        headers.clear();
        assert!(script_origin(&access, &headers).is_none());
    }
}
