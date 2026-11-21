use hyper::{HeaderMap, header};
use url::Url;

/// Only an inline navigation that the upstream policies allow can be confirmed.
/// These checks never rewrite the upstream policies or affect forwarded assets.
pub(super) fn allows(headers: &HeaderMap, origin: &str, parent: &str) -> bool {
    let (Ok(origin), Ok(parent)) = (Url::parse(origin), Url::parse(parent)) else {
        return false;
    };
    let inline = headers
        .get_all(header::CONTENT_DISPOSITION)
        .iter()
        .all(|value| {
            value.to_str().is_ok_and(|value| {
                value
                    .split(';')
                    .next()
                    .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("inline"))
            })
        });
    inline
        && headers
            .get_all(header::CONTENT_SECURITY_POLICY)
            .iter()
            .all(|value| {
                value.to_str().is_ok_and(|value| {
                    value
                        .split(',')
                        .all(|policy| allows_ancestor(policy, &origin, &parent))
                })
            })
}

fn allows_ancestor(policy: &str, origin: &Url, parent: &Url) -> bool {
    // CSP uses the first occurrence of each directive in a policy. All
    // policies delivered in the response are enforced independently.
    policy
        .split(';')
        .find_map(|directive| {
            let mut fields = directive.split_ascii_whitespace();
            fields
                .next()?
                .eq_ignore_ascii_case("frame-ancestors")
                .then_some(fields)
        })
        .is_none_or(|mut sources| sources.any(|source| matches_parent(source, origin, parent)))
}

fn matches_parent(source: &str, origin: &Url, parent: &Url) -> bool {
    if source == "*" {
        return true;
    }
    if source.eq_ignore_ascii_case("'self'") {
        return origin.origin() == parent.origin();
    }
    if let Some(scheme) = source.strip_suffix(':') {
        return scheme_matches(scheme, parent.scheme());
    }
    let (scheme, host_source) = source
        .split_once("://")
        .unwrap_or((origin.scheme(), source));
    if !scheme_matches(scheme, parent.scheme()) {
        return false;
    }
    let (authority, path) = host_source.split_once('/').unwrap_or((host_source, ""));
    if !path.is_empty() {
        // An ancestor is matched using its serialized origin. Its path is /.
        return false;
    }
    let (host, port) = split_authority(authority);
    let Some(parent_host) = parent.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    let host_matches = host == "*"
        || host == parent_host
        || host.strip_prefix("*.").is_some_and(|suffix| {
            parent_host
                .strip_suffix(suffix)
                .is_some_and(|prefix| prefix.ends_with('.'))
        });
    host_matches
        && match port {
            None => parent.port().is_none(),
            Some("*") => true,
            Some(port) if port.bytes().all(|byte| byte.is_ascii_digit()) => {
                port.parse::<u16>().ok() == parent.port_or_known_default()
            }
            Some(_) => false,
        }
}

fn split_authority(authority: &str) -> (&str, Option<&str>) {
    let port_separator = match authority.strip_prefix('[') {
        Some(ipv6) => ipv6
            .find(']')
            .map(|end| end + 2)
            .filter(|end| authority.as_bytes().get(*end) == Some(&b':')),
        None => authority.rfind(':'),
    };
    match port_separator {
        Some(separator) => (&authority[..separator], Some(&authority[separator + 1..])),
        None => (authority, None),
    }
}

fn scheme_matches(from: &str, to: &str) -> bool {
    from.eq_ignore_ascii_case(to) || (from.eq_ignore_ascii_case("http") && to == "https")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: &str = "http://p0123456789abcdef0123456789abcdef.localhost:5173";
    const PARENT: &str = "https://soda.example.net:8443";

    #[test]
    fn each_enforced_policy_must_permit_the_parent() {
        for (policies, expected) in [
            (vec!["default-src 'none'"], true),
            (vec!["frame-ancestors 'none'"], false),
            (vec!["frame-ancestors 'self'"], false),
            (vec!["frame-ancestors"], false),
            (vec!["FRAME-ANCESTORS https://SODA.example.net:8443"], true),
            (vec!["frame-ancestors https://soda.example.net"], false),
            (vec!["frame-ancestors https://*.example.net:*"], true),
            (
                vec!["frame-ancestors https://soda.example.net:8443/path"],
                false,
            ),
            (vec!["frame-ancestors https:"], true),
            (vec!["frame-ancestors 'none' *"], true),
            (vec!["frame-ancestors *; frame-ancestors 'none'"], true),
            (vec!["frame-ancestors *", "frame-ancestors 'none'"], false),
            (vec!["frame-ancestors *, frame-ancestors 'none'"], false),
        ] {
            let mut headers = HeaderMap::new();
            for policy in &policies {
                headers.append(header::CONTENT_SECURITY_POLICY, policy.parse().unwrap());
            }
            assert_eq!(allows(&headers, ORIGIN, PARENT), expected, "{policies:?}");
        }
    }

    #[test]
    fn only_an_inline_response_can_confirm_a_document() {
        let mut headers = HeaderMap::new();
        headers.append(
            header::CONTENT_SECURITY_POLICY_REPORT_ONLY,
            "frame-ancestors 'none'".parse().unwrap(),
        );
        headers.append(
            header::CONTENT_DISPOSITION,
            "Inline; filename=app.html".parse().unwrap(),
        );
        assert!(allows(&headers, ORIGIN, PARENT));
        headers.append(
            header::CONTENT_DISPOSITION,
            "attachment; filename=app.html".parse().unwrap(),
        );
        assert!(!allows(&headers, ORIGIN, PARENT));
        assert_eq!(split_authority("[::1]:3000"), ("[::1]", Some("3000")));
        assert_eq!(split_authority("[::1]"), ("[::1]", None));
    }
}
