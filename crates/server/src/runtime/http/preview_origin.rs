//! Origin of the actual management WS upgrade, carried only over the bridge.
use super::{HeaderMap, Shared, header, single};
use axum::http::HeaderValue;

#[cfg(target_os = "linux")]
pub(in crate::runtime) const RELAY_HEADER: &str = "soda-preview-origin";
const MAX_BYTES: usize = 288;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::runtime) struct PreviewOrigin(HeaderValue);

impl PreviewOrigin {
    pub(in crate::runtime) fn from_public(headers: &HeaderMap, shared: &Shared) -> Option<Self> {
        let origin = single(headers, header::ORIGIN.as_str())?;
        if shared
            .access
            .origins
            .iter()
            .any(|allowed| allowed == origin)
        {
            Self::parse(headers.get(header::ORIGIN)?.clone())
        } else {
            None
        }
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn take_relay(headers: &mut HeaderMap) -> Result<Option<Self>, ()> {
        if headers.get_all(RELAY_HEADER).iter().count() > 1 {
            return Err(());
        }
        headers
            .remove(RELAY_HEADER)
            .map(|value| Self::parse(value).ok_or(()))
            .transpose()
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn into_header(self) -> HeaderValue {
        self.0
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn as_str(&self) -> &str {
        self.0.to_str().expect("validated management origin")
    }

    fn parse(value: HeaderValue) -> Option<Self> {
        let text = value.to_str().ok()?;
        let (scheme, authority) = text.split_once("://")?;
        if text.len() > MAX_BYTES
            || !matches!(scheme, "http" | "https")
            || authority.is_empty()
            || authority.ends_with(':')
            || !authority
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b".-:[]".contains(&byte))
        {
            return None;
        }
        let origin = url::Url::parse(text).ok()?;
        origin.host().is_some().then_some(Self(value))
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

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
        let long = format!("https://{}.test", "a".repeat(MAX_BYTES));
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
