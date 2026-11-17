use super::*;
use axum::http::{Method, Uri};
use sodashitsu_artifacts::Token;
const ARTIFACT_CSP: &str = "sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; connect-src 'none'; worker-src 'none'; webrtc 'block'";
pub(super) fn secure_headers(response: &mut Response) {
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, ARTIFACT_CSP),
        (header::CACHE_CONTROL, "no-store"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ] {
        response.headers_mut().insert(name, value.parse().unwrap());
    }
    response.headers_mut().insert(
        "permissions-policy",
        super::super::assets::FRAME_PERMISSIONS.parse().unwrap(),
    );
    // Opaque ancestors cannot match frame-ancestors 'self'. Bearer holders may
    // embed this sandboxed document; neither cookies nor a parent DOM are grants.
    response.headers_mut().remove(header::X_FRAME_OPTIONS);
}
pub(super) fn namespace(path: &str) -> bool {
    path == "/display-artifacts" || path.starts_with("/display-artifacts/")
}
fn token(uri: &Uri) -> Option<Token> {
    if uri.query().is_some() {
        return None;
    }
    Token::parse(uri.path().strip_prefix("/display-artifacts/")?).ok()
}
fn method_failure() -> Response {
    let mut response = failure(StatusCode::METHOD_NOT_ALLOWED);
    response
        .headers_mut()
        .insert(header::ALLOW, "GET, HEAD".parse().unwrap());
    response
}
pub(super) fn preflight(request: &Request, shared: &Shared) -> Option<Response> {
    if !namespace(request.uri().path()) {
        return None;
    }
    if shared.artifacts.is_none() || token(request.uri()).is_none() {
        return Some(failure(StatusCode::NOT_FOUND));
    }
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        return Some(method_failure());
    }
    None
}
pub(super) async fn serve(State(shared): State<Arc<Shared>>, uri: Uri, method: Method) -> Response {
    let Some(broker) = &shared.artifacts else {
        return failure(StatusCode::NOT_FOUND);
    };
    let Some(token) = token(&uri) else {
        return failure(StatusCode::NOT_FOUND);
    };
    if !matches!(method, Method::GET | Method::HEAD) {
        return method_failure();
    }
    match broker.head(token).await {
        Ok(head) => head.response(method == Method::HEAD),
        Err(error) => failure(match error {
            super::super::Error::Conflict => StatusCode::CONFLICT,
            super::super::Error::Busy => StatusCode::TOO_MANY_REQUESTS,
            super::super::Error::Internal | super::super::Error::ShutdownIncomplete => {
                StatusCode::SERVICE_UNAVAILABLE
            }
            _ => StatusCode::NOT_FOUND,
        }),
    }
}
