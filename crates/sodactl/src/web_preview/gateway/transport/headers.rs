use super::*;
use crate::web_preview::gateway::access::COOKIE;
use hyper::HeaderMap;
use serde_json::Map;

fn tokens(headers: &HeaderMap, name: header::HeaderName) -> Option<Vec<String>> {
    let mut output = Vec::new();
    for value in headers.get_all(name) {
        for token in value.to_str().ok()?.split(',') {
            output.push(token.trim().to_owned());
        }
    }
    Some(output)
}

fn hop_header(name: &str, connection: &[String]) -> bool {
    matches!(
        name,
        "connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "proxy-connection"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
    ) || connection
        .iter()
        .any(|token| name.eq_ignore_ascii_case(token))
}

fn reserved_cookie(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case(COOKIE)
}

pub(super) fn for_upstream(headers: &HeaderMap) -> Option<http::Headers> {
    let connection = tokens(headers, header::CONNECTION)?;
    let mut clean = Map::new();
    for name in headers.keys() {
        let name = name.as_str();
        if hop_header(name, &connection)
            || matches!(name, "host" | "forwarded")
            || name.starts_with("x-forwarded-")
            || name.starts_with("sec-websocket-")
        {
            continue;
        }
        let values = headers
            .get_all(name)
            .iter()
            .map(|value| value.to_str().ok())
            .collect::<Option<Vec<_>>>()?;
        if name == "cookie" {
            let cookies: Vec<_> = values
                .iter()
                .flat_map(|value| value.split(';'))
                .map(str::trim)
                .filter(|value| {
                    value
                        .split_once('=')
                        .is_some_and(|(name, _)| !reserved_cookie(name))
                })
                .collect();
            if !cookies.is_empty() {
                clean.insert(name.into(), json!(cookies.join("; ")));
            }
        } else {
            clean.insert(name.into(), json!(values));
        }
    }
    http::Headers::parse(Value::Object(clean)).ok()
}

pub(super) fn protocols(headers: &HeaderMap) -> Option<app_socket::Protocols> {
    app_socket::Protocols::parse(json!(tokens(headers, header::SEC_WEBSOCKET_PROTOCOL)?)).ok()
}

pub(super) fn to_browser(headers: http::Headers, parent: &str) -> Option<HeaderMap> {
    let mut clean = HeaderMap::new();
    let connection: Vec<_> = headers
        .entries()
        .filter(|(name, _)| *name == "connection")
        .flat_map(|(_, values)| values.values())
        .flat_map(|value| value.split(','))
        .map(|token| token.trim().to_owned())
        .collect();
    for (name, values) in headers.entries() {
        if hop_header(name, &connection) {
            continue;
        }
        let name = header::HeaderName::from_bytes(name.as_bytes()).ok()?;
        for value in values.values() {
            if name == header::SET_COOKIE {
                let mut parts = value.split(';');
                let Some(pair) = parts.next() else { continue };
                if pair
                    .split_once('=')
                    .is_none_or(|(name, _)| reserved_cookie(name))
                {
                    continue;
                }
                let mut cookie = pair.to_owned();
                for attribute in parts {
                    let name = attribute
                        .split_once('=')
                        .map_or(attribute, |(name, _)| name);
                    if !name.trim().eq_ignore_ascii_case("domain") {
                        cookie.push(';');
                        cookie.push_str(attribute);
                    }
                }
                clean.append(name.clone(), cookie.parse().ok()?);
            } else {
                clean.append(name.clone(), value.parse().ok()?);
            }
        }
    }
    clean.append(
        header::CONTENT_SECURITY_POLICY,
        format!("frame-ancestors {parent}").parse().ok()?,
    );
    common_headers(&mut clean);
    Some(clean)
}
