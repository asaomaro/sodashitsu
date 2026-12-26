//! Origin of the actual management WS upgrade, carried only over the bridge.
use super::{HeaderMap, Shared, header, single};
use axum::http::HeaderValue;

pub(in crate::runtime) const MANAGED_HEADER: &str = "soda-preview-managed";

/// Inserted only at the trusted SSH bridge HTTP ingress.
#[derive(Clone, Copy)]
pub(in crate::runtime) enum ManagedChannel {
    Inspect,
    Helper,
}

#[derive(Clone, Copy)]
pub(in crate::runtime) struct AcceptedPeer {
    remote: std::net::SocketAddr,
    local: std::net::SocketAddr,
    tls: bool,
}

impl AcceptedPeer {
    pub(in crate::runtime) fn is_loopback(self) -> bool {
        self.remote.ip().to_canonical().is_loopback()
            && self.local.ip().to_canonical().is_loopback()
    }

    /// Strict local-only settings check: loopback peer, no reverse-proxy forwarding headers,
    /// single valid loopback `Host`, and (when present) single `url::Url`-parseable loopback `Origin`.
    pub(in crate::runtime) fn is_local_settings(self, headers: &HeaderMap) -> bool {
        if !self.is_loopback() {
            return false;
        }
        if headers.keys().any(|name| {
            let name = name.as_str();
            name.eq_ignore_ascii_case("forwarded")
                || name.to_ascii_lowercase().starts_with("x-forwarded-")
        }) {
            return false;
        }
        let Some(host) = single(headers, header::HOST.as_str()) else {
            return false;
        };
        let host_url = format!("http://{host}/");
        let Ok(parsed_host) = url::Url::parse(&host_url) else {
            return false;
        };
        let is_loopback_host = |h: Option<url::Host<&str>>| match h {
            Some(url::Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => std::net::IpAddr::V6(ip).to_canonical().is_loopback(),
            None => false,
        };
        if !is_loopback_host(parsed_host.host()) {
            return false;
        }
        if headers.contains_key(header::ORIGIN) {
            let Some(origin) = single(headers, header::ORIGIN.as_str()) else {
                return false;
            };
            let Ok(parsed_origin) = url::Url::parse(origin) else {
                return false;
            };
            if !matches!(parsed_origin.scheme(), "http" | "https")
                || !is_loopback_host(parsed_origin.host())
            {
                return false;
            }
        }
        true
    }
    pub(in crate::runtime) fn of(socket: &tokio::net::TcpStream, tls: bool) -> Option<Self> {
        Some(Self {
            remote: socket.peer_addr().ok()?,
            local: socket.local_addr().ok()?,
            tls,
        })
    }

    pub(in crate::runtime) fn terminal_file_auto(self) -> &'static str {
        let remote = self.remote.ip().to_canonical();
        let local = self.local.ip().to_canonical();
        if remote == local || (remote.is_loopback() && local.is_loopback()) {
            "local"
        } else {
            "remote"
        }
    }

    pub(super) fn qualifies(self, headers: &HeaderMap, origin: Option<&PreviewOrigin>) -> bool {
        if !self.remote.ip().to_canonical().is_loopback()
            || !self.local.ip().to_canonical().is_loopback()
            || headers.keys().any(|name| {
                let name = name.as_str();
                name == "forwarded" || name.starts_with("x-forwarded-")
            })
        {
            return false;
        }
        let scheme = if self.tls { "https" } else { "http" };
        let Some(host) = single(headers, header::HOST.as_str()) else {
            return false;
        };
        let Some(origin) = origin.map(PreviewOrigin::as_str) else {
            return false;
        };
        if single(headers, header::ORIGIN.as_str()) != Some(origin)
            || origin
                .strip_prefix(scheme)
                .and_then(|origin| origin.strip_prefix("://"))
                != Some(host)
        {
            return false;
        }
        let Ok(url) = url::Url::parse(origin) else {
            return false;
        };
        if url.origin().ascii_serialization() != origin
            || url.port_or_known_default() != Some(self.local.port())
        {
            return false;
        }
        match url.host() {
            Some(url::Host::Domain(domain)) => domain == "localhost",
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => std::net::IpAddr::V6(ip).to_canonical().is_loopback(),
            None => false,
        }
    }
}

pub(in crate::runtime) const RELAY_HEADER: &str = "soda-preview-origin";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::runtime) struct PreviewOrigin(HeaderValue);

impl PreviewOrigin {
    pub(in crate::runtime) fn from_public(headers: &HeaderMap, shared: &Shared) -> Option<Self> {
        let origin = single(headers, header::ORIGIN.as_str())?;
        if shared.access.allows_origin(origin) {
            Self::parse(headers.get(header::ORIGIN)?.clone())
        } else {
            None
        }
    }

    pub(in crate::runtime) fn take_relay(headers: &mut HeaderMap) -> Result<Option<Self>, ()> {
        if headers.get_all(RELAY_HEADER).iter().count() > 1 {
            return Err(());
        }
        headers
            .remove(RELAY_HEADER)
            .map(|value| Self::parse(value).ok_or(()))
            .transpose()
    }

    pub(in crate::runtime) fn into_header(self) -> HeaderValue {
        self.0
    }

    pub(in crate::runtime) fn as_str(&self) -> &str {
        self.0.to_str().expect("validated management origin")
    }

    fn parse(value: HeaderValue) -> Option<Self> {
        let text = value.to_str().ok()?;
        if !sodashitsu_protocol::web_preview::helper::origin_text_valid(text) {
            return None;
        }
        let origin = url::Url::parse(text).ok()?;
        origin.host().is_some().then_some(Self(value))
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    fn headers(host: &str, origin: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, HeaderValue::from_str(host).unwrap());
        headers.insert(header::ORIGIN, HeaderValue::from_str(origin).unwrap());
        headers
    }

    fn bound(headers: &HeaderMap) -> Option<PreviewOrigin> {
        PreviewOrigin::parse(headers.get(header::ORIGIN)?.clone())
    }

    #[test]
    fn terminal_locality_uses_normalized_addresses_and_loopback_only() {
        let check = |remote: &str, local: &str| {
            AcceptedPeer {
                remote: remote.parse().unwrap(),
                local: local.parse().unwrap(),
                tls: false,
            }
            .terminal_file_auto()
        };
        assert_eq!(check("127.0.0.2:1", "[::1]:2"), "local");
        assert_eq!(check("[::ffff:192.0.2.7]:1", "192.0.2.7:2"), "local");
        assert_eq!(check("192.0.2.7:1", "192.0.2.8:2"), "remote");
        let ip = "fe80::1".parse().unwrap();
        let scoped = AcceptedPeer {
            remote: std::net::SocketAddrV6::new(ip, 1, 0, 2).into(),
            local: std::net::SocketAddrV6::new(ip, 2, 0, 3).into(),
            tls: false,
        };
        assert_eq!(scoped.terminal_file_auto(), "local");
    }
    #[tokio::test]
    async fn physical_preview_peer_qualifies_only_an_origin_matching_the_listener() {
        for listen in ["127.0.0.1:0", "[::1]:0"] {
            let listener = tokio::net::TcpListener::bind(listen).await.unwrap();
            let local = listener.local_addr().unwrap();
            let socket = tokio::net::TcpStream::connect(local).await.unwrap();
            let (accepted, _) = listener.accept().await.unwrap();
            let peer = AcceptedPeer::of(&accepted, false).unwrap();
            let actual = headers(&local.to_string(), &format!("http://{local}"));
            assert!(peer.qualifies(&actual, bound(&actual).as_ref()));
            let false_port = if local.port() == 1 { 2 } else { 1 };
            let other = headers(
                &format!("localhost:{false_port}"),
                &format!("http://localhost:{false_port}"),
            );
            assert!(!peer.qualifies(&other, bound(&other).as_ref()));
            let tls_origin = headers(&local.to_string(), &format!("https://{local}"));
            assert!(!peer.qualifies(&tls_origin, bound(&tls_origin).as_ref()));
            let peer = AcceptedPeer::of(&accepted, true).unwrap();
            assert!(peer.qualifies(&tls_origin, bound(&tls_origin).as_ref()));
            drop(socket);
        }
    }

    #[test]
    fn direct_preview_needs_both_physical_endpoints_and_unforwarded_canonical_headers() {
        let peer = AcceptedPeer {
            remote: "[::ffff:127.0.0.1]:10001".parse().unwrap(),
            local: "[::ffff:127.0.0.1]:443".parse().unwrap(),
            tls: true,
        };
        let direct = headers("localhost", "https://localhost");
        let is_direct = |peer: AcceptedPeer, headers: &HeaderMap| {
            peer.qualifies(headers, bound(headers).as_ref())
        };
        assert!(is_direct(peer, &direct));
        assert!(!peer.qualifies(&direct, None));
        assert!(!is_direct(
            AcceptedPeer {
                remote: "192.0.2.2:10001".parse().unwrap(),
                ..peer
            },
            &direct
        ));
        assert!(!is_direct(
            AcceptedPeer {
                local: "192.0.2.2:443".parse().unwrap(),
                ..peer
            },
            &direct
        ));
        for name in [
            "forwarded",
            "x-forwarded-for",
            "x-forwarded-proto",
            "x-forwarded-custom",
        ] {
            let mut forwarded = direct.clone();
            forwarded.insert(
                axum::http::HeaderName::from_static(name),
                HeaderValue::from_static(""),
            );
            assert!(!is_direct(peer, &forwarded));
        }
        for name in [header::HOST, header::ORIGIN] {
            let mut duplicate = direct.clone();
            duplicate.append(name.clone(), direct[&name].clone());
            assert!(!is_direct(peer, &duplicate));
            duplicate.remove(name);
            assert!(!is_direct(peer, &duplicate));
        }
        for invalid in [
            headers("127.0.0.1", "https://localhost"),
            headers("operator.test", "https://operator.test"),
            headers("localhost:443", "https://localhost:443"),
            headers("localhost", "http://localhost"),
        ] {
            assert!(!is_direct(peer, &invalid));
        }
    }

    #[test]
    fn preview_origin_internal_header_is_single_bounded_and_consumed() {
        for origin in [
            "https://operator.test",
            "https://[::1]:443",
            "http://127.0.0.1:8080",
        ] {
            let headers = &mut HeaderMap::new();
            headers.insert(RELAY_HEADER, HeaderValue::from_static(origin));
            assert_eq!(
                PreviewOrigin::take_relay(headers)
                    .unwrap()
                    .unwrap()
                    .into_header(),
                origin
            );
            assert!(headers.is_empty());
        }
        for origin in [
            "null",
            "http://",
            "https://operator.test/",
            "https://operator.test?foo",
            "https://operator.test#foo",
            "https://user@operator.test",
            "https://%65.test",
            "https://operator.test:65536",
            "https://operator.test,https://else.test",
            "ftp://operator.test",
            "https://[broken]",
            "https:// operator.test",
        ] {
            let headers = &mut HeaderMap::new();
            headers.insert(RELAY_HEADER, HeaderValue::from_static(origin));
            assert!(PreviewOrigin::take_relay(headers).is_err(), "{origin}");
        }
        let mut headers = HeaderMap::new();
        let long = format!(
            "https://{}.test",
            "a".repeat(sodashitsu_protocol::web_preview::helper::ORIGIN_BYTES)
        );
        headers.insert(RELAY_HEADER, HeaderValue::from_str(&long).unwrap());
        assert!(PreviewOrigin::take_relay(&mut headers).is_err());
        headers.append(
            RELAY_HEADER,
            HeaderValue::from_static("https://operator.test"),
        );
        headers.append(
            RELAY_HEADER,
            HeaderValue::from_static("https://second.test"),
        );
        assert!(PreviewOrigin::take_relay(&mut headers).is_err());
    }
}
