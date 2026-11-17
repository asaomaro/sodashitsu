use super::*;
use axum::http::{Method, Uri};
use sodashitsu_artifacts::Token;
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
