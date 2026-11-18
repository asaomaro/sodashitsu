use super::*;
use crate::runtime::{
    bridge,
    machines::{proxy, scope::Pin},
};
use axum::{
    extract::DefaultBodyLimit,
    http::{Method, Uri},
};
use sodashitsu_machines::control::ChannelKind;

const PREFIX: &str = "/api/v1/machine-channels/";

pub(in crate::runtime::http) fn routes() -> Router<Arc<Shared>> {
    Router::new()
        .route("/api/v1/machine-channels/{scope}/ws", get(websocket))
        .route("/api/v1/machine-channels/{scope}/{*tail}", any(forward))
        .layer(DefaultBodyLimit::max(proxy::BODY_LIMIT))
}

pub(in crate::runtime::http) fn body_limit(request: &Request) -> Option<usize> {
    let path = request.uri().path();
    path.starts_with(PREFIX)
        .then_some(if path.ends_with("/ws") {
            0
        } else {
            proxy::BODY_LIMIT
        })
}

fn scoped_path(original: &Uri) -> Result<(Uuid, &str), Error> {
    let raw = original.path();
    if raw.len() > 512
        || original.scheme().is_some()
        || original.authority().is_some()
        || original.query().is_some()
        || !raw.is_ascii()
        || raw.contains(['%', '\\'])
        || raw.contains("//")
        || raw.split('/').any(|part| matches!(part, "." | ".."))
    {
        return Err(Error::InvalidInput);
    }
    let (id, tail) = raw
        .strip_prefix(PREFIX)
        .and_then(|value| value.split_once('/'))
        .ok_or(Error::InvalidInput)?;
    Ok((canonical_uuid(id)?, tail))
}
fn destination(original: &Uri, method: &Method) -> Result<(Uuid, Uri), Error> {
    let (scope, tail) = scoped_path(original)?;
    // The upstream contains a fixed origin-form path selected by the same
    // allowlist that B enforces. A caller never supplies an upstream host.
    let path = format!("/{tail}");
    if !bridge::path_allowed(method, &path, ChannelKind::Http) {
        return Err(Error::NotFound);
    }
    let uri = path.parse().map_err(|_| Error::InvalidInput)?;
    Ok((scope, uri))
}

fn admit<'a>(
    shared: &'a Shared,
    headers: &HeaderMap,
    original: &Uri,
    method: &Method,
) -> Result<(&'a machines::Handle, CallerGrant, Pin, Uri), Error> {
    let (caller, service) = authenticate(headers, shared)?;
    if !proxy::valid_header_budget(headers) {
        return Err(Error::InvalidInput);
    }
    let (id, upstream) = destination(original, method)?;
    service.store.check_known()?;
    service.manager.check_running()?;
    let scope = service.scopes.pin(&caller, id)?;
    let expected =
        canonical_uuid(single(headers, "soda-machine-connection-id").ok_or(Error::InvalidInput)?)?;
    if scope.connection() != expected {
        return Err(Error::Conflict);
    }
    Ok((service, caller, scope, upstream))
}

fn admit_websocket<'a>(
    shared: &'a Shared,
    headers: &HeaderMap,
    original: &Uri,
) -> Result<(&'a machines::Handle, CallerGrant, Pin), Error> {
    let (caller, service) = authenticate(headers, shared)?;
    if !proxy::valid_header_budget(headers) {
        return Err(Error::InvalidInput);
    }
    let (id, tail) = scoped_path(original)?;
    if tail != "ws" {
        return Err(Error::NotFound);
    }
    service.store.check_known()?;
    service.manager.check_running()?;
    let scope = service.scopes.pin(&caller, id)?;
    Ok((service, caller, scope))
}
async fn websocket(
    State(shared): State<Arc<Shared>>,
    original: Uri,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    complete((|| {
        let (service, caller, scope) = admit_websocket(&shared, &headers, &original)?;
        if single(&headers, "sec-websocket-protocol").is_none() {
            return Err(Error::InvalidInput);
        }
        let upgrade = upgrade
            .protocols([proxy::PROTOCOL])
            .read_buffer_size(4096)
            .write_buffer_size(0)
            .max_message_size(proxy::INPUT_BYTES)
            .max_frame_size(proxy::INPUT_BYTES)
            .max_write_buffer_size(crate::runtime::ws::STATE_BYTES + 8192);
        if upgrade.selected_protocol().map(|value| value.as_bytes())
            != Some(proxy::PROTOCOL.as_bytes())
        {
            return Err(Error::InvalidInput);
        }
        let prepared = service.relay.prepare_websocket(scope, caller)?;
        Ok(upgrade.on_upgrade(move |socket| prepared.run(socket)))
    })())
}

pub(in crate::runtime::http) fn preflight(request: &Request, shared: &Shared) -> Option<Response> {
    if !request.uri().path().starts_with(PREFIX) {
        return None;
    }
    let admitted = if request.uri().path().ends_with("/ws") && request.method() == Method::GET {
        admit_websocket(shared, request.headers(), request.uri()).map(|_| ())
    } else {
        admit(shared, request.headers(), request.uri(), request.method()).map(|_| ())
    };
    admitted.err().map(|error| Failure(error).response())
}

fn request(
    method: Method,
    uri: Uri,
    headers: &HeaderMap,
    bytes: Bytes,
) -> Result<axum::http::Request<Body>, Error> {
    if method == Method::GET && !bytes.is_empty() {
        return Err(Error::InvalidInput);
    }
    let mut builder = axum::http::Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "machine.invalid")
        .header(header::CONNECTION, "close");
    if headers.contains_key(header::CONTENT_TYPE) {
        json_input(headers)?;
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    for name in ["soda-connection-id", "soda-run-id"] {
        if headers.contains_key(name) {
            let value = single(headers, name).ok_or(Error::InvalidInput)?;
            canonical_uuid(value)?;
            builder = builder.header(name, value);
        }
    }
    builder.body(Body::from(bytes)).map_err(|_| Error::Internal)
}

#[derive(Clone, Copy)]
struct Unconfirmed;
fn unconfirmed() -> Response {
    let mut response = (
        StatusCode::BAD_GATEWAY,
        Json(json!({"error":{"code":"machine_outcome_unknown"}})),
    )
        .into_response();
    response.extensions_mut().insert(Unconfirmed);
    response
}
fn known(value: proxy::Reply) -> Response {
    let mut response = (value.status, value.body.clone()).into_response();
    if value.json {
        response
            .headers_mut()
            .insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
    } else {
        response.headers_mut().remove(header::CONTENT_TYPE);
    }
    response.extensions_mut().insert(value);
    response
}
pub(super) fn sanitize(response: &Response) -> Option<Response> {
    if response.extensions().get::<Unconfirmed>().is_some() {
        return Some(unconfirmed());
    }
    response
        .extensions()
        .get::<proxy::Reply>()
        .cloned()
        .map(known)
}

async fn forward(
    State(shared): State<Arc<Shared>>,
    original: Uri,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    complete(
        async {
            let (service, caller, scope, upstream) = admit(&shared, &headers, &original, &method)?;
            if upstream.path() == "/api/v1/session" {
                if !body.is_empty() {
                    return Err(Error::InvalidInput);
                }
                scope.check(&caller)?;
                return Ok(Json(json!({"authenticated": true})).into_response());
            }
            let request = request(method, upstream, &headers, body)?;
            let observer = service.relay.http(scope.clone(), caller.clone(), request)?;
            match observer.await {
                Ok(Ok(reply)) => {
                    if scope.check(&caller).is_err()
                        || service.store.check_known().is_err()
                        || service.manager.check_running().is_err()
                    {
                        return Ok(unconfirmed());
                    }
                    Ok(known(reply))
                }
                Ok(Err(proxy::Failure::Before(error))) => Err(error),
                Ok(Err(proxy::Failure::Unconfirmed)) | Err(_) => Ok(unconfirmed()),
            }
        }
        .await,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_matches_the_current_allowlist_without_percent_query_or_nested_proxy() {
        let id = sodashitsu_domain::new_id().unwrap();
        let parse = |path: &str, method: Method| {
            destination(&format!("{PREFIX}{id}/{path}").parse().unwrap(), &method)
        };
        assert!(parse("api/v1/state", Method::GET).is_ok());
        assert!(parse("api/v1/workspaces", Method::POST).is_ok());
        assert!(parse("api/v1/files/read", Method::POST).is_ok());
        assert!(parse("api/v1/state", Method::POST).is_err());
        assert!(parse("api/v1/files/save", Method::POST).is_err());
        assert!(parse("api/v1/machines", Method::GET).is_err());
        assert!(parse("api/v1/%73tate", Method::GET).is_err());
        assert!(parse("api/v1/state?query=secret", Method::GET).is_err());
        assert!(parse("api/v1/../state", Method::GET).is_err());
        assert!(
            parse(
                &format!("api/v1/machine-channels/{id}/api/v1/state"),
                Method::GET
            )
            .is_err()
        );
    }

    #[test]
    fn relay_builds_a_fresh_upstream_allowlist_without_session_or_browser_headers() {
        let mut incoming = HeaderMap::new();
        for (name, value) in [
            ("host", "caller.invalid"),
            ("origin", "http://caller.invalid"),
            ("authorization", "test secret"),
            ("cookie", "test session"),
            ("soda-run-id", "34df4043-8d4d-4bcb-8f35-d0d64d1161ee"),
            ("soda-connection-id", "5a617391-d22f-41be-856d-9eca41d1aac0"),
            (
                "soda-machine-connection-id",
                "d1989877-47d2-4542-b180-2d8adc439e20",
            ),
            ("x-extra", "ignored"),
            ("content-type", "application/json; charset=utf-8"),
        ] {
            incoming.insert(name, value.parse().unwrap());
        }
        let built = request(
            Method::POST,
            "/api/v1/workspaces".parse().unwrap(),
            &incoming,
            Bytes::from_static(b"{}"),
        )
        .unwrap();
        assert_eq!(built.headers()["host"], "machine.invalid");
        assert_eq!(built.headers()[header::CONNECTION], "close");
        assert_eq!(built.headers()[header::CONTENT_TYPE], "application/json");
        assert_eq!(built.headers().len(), 5);
        assert_eq!(built.headers()["soda-run-id"], incoming["soda-run-id"]);
        assert_eq!(
            built.headers()["soda-connection-id"],
            incoming["soda-connection-id"]
        );
    }
}
