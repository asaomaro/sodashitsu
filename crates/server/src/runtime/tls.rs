use super::{Error, Result};
use rustls::{
    ServerConfig,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use sodashitsu_persist::{
    file::{self, BoundedFile, ReadPolicy},
    operation::{Context, OperationPool, Outcome},
};
use std::{
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio_rustls::TlsAcceptor;
use zeroize::Zeroizing;

const MAX_BYTES: usize = 256 * 1024;
#[derive(Clone, Debug)]
pub struct TlsConfig {
    pub certificate: PathBuf,
    pub private_key: PathBuf,
    /// Primary public host first. IPv6 input is bare, without brackets or port.
    pub hosts: Vec<String>,
}
impl TlsConfig {
    pub(super) fn validate(&self) -> Result<()> {
        if !self.certificate.is_absolute()
            || !self.private_key.is_absolute()
            || self.hosts.is_empty()
            || self.hosts.len() > 8
        {
            return Err(Error::InvalidConfig);
        }
        for (index, host) in self.hosts.iter().enumerate() {
            if !valid_host(host) || self.hosts[..index].contains(host) {
                return Err(Error::InvalidConfig);
            }
        }
        Ok(())
    }
}
fn valid_host(host: &str) -> bool {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return host == ip.to_string();
    }
    if host.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return false;
    }
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label.as_bytes()[0].is_ascii_alphanumeric()
                && label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}
pub(super) struct PreparedTls {
    pub acceptor: TlsAcceptor,
    hosts: Vec<String>,
}
#[derive(Clone)]
pub(super) struct Access {
    pub authorities: Vec<String>,
    pub origins: Vec<String>,
    pub origin: String,
    pub secure: bool,
    dynamic: std::sync::Arc<std::sync::RwLock<(Vec<String>, Vec<String>)>>,
}
impl Access {
    pub fn allows_authority(&self, host: &str) -> bool {
        let host = host.trim().to_ascii_lowercase();
        if self.authorities.iter().any(|v| v == &host) {
            return true;
        }
        self.dynamic
            .read()
            .ok()
            .is_some_and(|g| g.0.iter().any(|v| v == &host))
    }

    pub fn allows_origin(&self, origin: &str) -> bool {
        let origin = origin.trim().to_ascii_lowercase();
        if self.origins.iter().any(|v| v == &origin) {
            return true;
        }
        self.dynamic
            .read()
            .ok()
            .is_some_and(|g| g.1.iter().any(|v| v == &origin))
    }

    pub fn set_dynamic_origins(&self, list: &[String]) {
        let mut auths = Vec::new();
        let mut origs = Vec::new();
        for raw in list {
            let trimmed = raw.trim().to_ascii_lowercase();
            let Some((proto, host_port)) = trimmed.split_once("://") else {
                continue;
            };
            if !matches!(proto, "http" | "https")
                || host_port.is_empty()
                || host_port.contains('/')
                || host_port.contains('?')
                || host_port.contains('#')
            {
                continue;
            }
            let origin = format!("{proto}://{host_port}");
            if !origs.iter().any(|v| v == &origin) {
                origs.push(origin);
            }
            if !auths.iter().any(|v| v == host_port) {
                auths.push(host_port.to_owned());
            }
            if !host_port.contains(':') || (host_port.starts_with('[') && host_port.ends_with(']')) {
                let default_port = if proto == "https" { 443 } else { 80 };
                let with_port = format!("{host_port}:{default_port}");
                if !auths.iter().any(|v| v == &with_port) {
                    auths.push(with_port);
                }
            }
        }
        if let Ok(mut g) = self.dynamic.write() {
            *g = (auths, origs);
        }
    }
    pub fn scheme(&self) -> &'static str {
        if self.secure { "https" } else { "http" }
    }
    pub fn new(address: SocketAddr, tls: Option<&PreparedTls>) -> Self {
        let secure = tls.is_some();
        let scheme = if secure { "https" } else { "http" };
        let mut authorities = Vec::new();
        let mut push_auth = |a: String| {
            let low = a.to_ascii_lowercase();
            if !authorities.iter().any(|v| v == &low) {
                authorities.push(low);
            }
        };
        if let Some(tls) = tls {
            for host in &tls.hosts {
                let host = if host.parse::<std::net::Ipv6Addr>().is_ok() {
                    format!("[{host}]")
                } else {
                    host.clone()
                };
                push_auth(format!("{host}:{}", address.port()));
                if address.port() == 443 {
                    push_auth(host);
                }
            }
        } else {
            let port = address.port();
            push_auth(address.to_string());
            if port == 80 {
                let ip = address.ip();
                let bare = if ip.is_ipv6() {
                    format!("[{ip}]")
                } else {
                    ip.to_string()
                };
                push_auth(bare);
            }
            if address.ip().is_loopback() || address.ip().is_unspecified() {
                for host in ["localhost", "127.0.0.1", "[::1]"] {
                    push_auth(format!("{host}:{port}"));
                    if port == 80 {
                        push_auth(host.to_owned());
                    }
                }
            }
        }
        let mut origins: Vec<_> = authorities
            .iter()
            .map(|v| format!("{scheme}://{v}"))
            .collect();
        if let Ok(extra) = std::env::var("SODA_ALLOWED_ORIGINS") {
            for raw in extra.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                let low = raw.to_ascii_lowercase();
                let Some((proto, host_port)) = low.split_once("://") else {
                    continue;
                };
                if !matches!(proto, "http" | "https")
                    || host_port.is_empty()
                    || host_port.contains('/')
                    || host_port.contains('?')
                    || host_port.contains('#')
                {
                    continue;
                }
                let origin = format!("{proto}://{host_port}");
                if !origins.iter().any(|v| v == &origin) {
                    origins.push(origin);
                }
                if !authorities.iter().any(|v| v == host_port) {
                    authorities.push(host_port.to_owned());
                }
            }
        }
        // Browsers serialize default ports without :443.
        let primary = if secure && address.port() == 443 {
            1
        } else {
            0
        };
        Self {
            origin: origins[primary].clone(),
            origins,
            authorities,
            secure,
            dynamic: std::sync::Arc::new(std::sync::RwLock::new((Vec::new(), Vec::new()))),
        }
    }

    pub fn allow_origin_str(&mut self, raw: &str) {
        let trimmed = raw.trim().to_ascii_lowercase();
        let Some((proto, host_port)) = trimmed.split_once("://") else {
            return;
        };
        if !matches!(proto, "http" | "https")
            || host_port.is_empty()
            || host_port.contains('/')
            || host_port.contains('?')
            || host_port.contains('#')
        {
            return;
        }
        let origin = format!("{proto}://{host_port}");
        if !self.origins.iter().any(|v| v == &origin) {
            self.origins.push(origin);
        }
        if !self.authorities.iter().any(|v| v == host_port) {
            self.authorities.push(host_port.to_owned());
        }
    }

    /// Load `allowed-origins.json` (`{"version":1,"origins":[...]}` or `[...]`) from `state_dir`
    /// when serving HTTP on loopback behind a reverse proxy (Caddy/Tailscale).
    pub fn load_allowed_origins_file(&mut self, state_dir: &Path, address: SocketAddr) {
        if self.secure || !address.ip().is_loopback() {
            return;
        }
        let Ok(bytes) = std::fs::read(state_dir.join("allowed-origins.json")) else {
            return;
        };
        let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            return;
        };
        let list = val
            .get("origins")
            .and_then(serde_json::Value::as_array)
            .or_else(|| val.as_array());
        if let Some(items) = list {
            for item in items {
                if let Some(s) = item.as_str() {
                    self.allow_origin_str(s);
                }
            }
        }
    }
}
fn read(ctx: &Context, path: &Path, private: bool) -> Result<Zeroizing<Vec<u8>>> {
    let policy = ReadPolicy {
        max_bytes: MAX_BYTES,
        expected_uid: Some(file::current_uid().map_err(|_| Error::InvalidConfig)?),
        forbidden_mode: if private { 0o077 } else { 0o022 },
    };
    let file = BoundedFile::open(ctx, path, policy).map_err(|_| Error::InvalidConfig)?;
    let before = file.metadata();
    let bytes = Zeroizing::new(file.read(ctx).map_err(|_| Error::InvalidConfig)?);
    if file::metadata(ctx, path).map_err(|_| Error::InvalidConfig)? != before {
        return Err(Error::InvalidConfig);
    }
    Ok(bytes)
}
fn load(ctx: &Context, config: TlsConfig) -> Result<PreparedTls> {
    let cert = read(ctx, &config.certificate, false)?;
    let key = read(ctx, &config.private_key, true)?;
    let certificates = CertificateDer::pem_slice_iter(&cert)
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| Error::InvalidConfig)?;
    if certificates.is_empty() || certificates.len() > 8 {
        return Err(Error::InvalidConfig);
    }
    let mut keys = PrivateKeyDer::pem_slice_iter(&key);
    let key = keys
        .next()
        .ok_or(Error::InvalidConfig)?
        .map_err(|_| Error::InvalidConfig)?;
    if keys.next().is_some() {
        return Err(Error::InvalidConfig);
    }
    let mut tls =
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(|_| Error::InvalidConfig)?
            .with_no_client_auth()
            .with_single_cert(certificates, key)
            .map_err(|_| Error::InvalidConfig)?;
    tls.alpn_protocols = vec![b"http/1.1".to_vec()];
    tls.session_storage = Arc::new(rustls::server::NoServerSessionStorage {});
    ctx.ensure_live().map_err(|_| Error::InvalidConfig)?;
    Ok(PreparedTls {
        acceptor: TlsAcceptor::from(Arc::new(tls)),
        hosts: config.hosts,
    })
}
pub(super) async fn prepare(config: Option<TlsConfig>) -> Result<Option<PreparedTls>> {
    let Some(config) = config else {
        return Ok(None);
    };
    let pool = OperationPool::with_limit(2).map_err(|_| Error::Internal)?;
    let operation = pool
        .start(Duration::from_secs(5), move |ctx| Ok(load(ctx, config)))
        .map_err(|_| Error::InvalidConfig)?;
    let result = match operation.wait().await {
        Outcome::Finished(result) => result.map_err(|_| Error::InvalidConfig)?,
        Outcome::CommitInProgress(pending) => {
            pending.wait().await.map_err(|_| Error::InvalidConfig)?
        }
        Outcome::Cancelled(monitor) | Outcome::TimedOut(monitor) => {
            monitor.settled().await;
            Err(Error::InvalidConfig)
        }
    };
    result.map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_names_are_canonical_and_default_https_port_is_allowed() {
        for host in ["localhost", "soda.example.test", "127.0.0.1", "::1"] {
            assert!(valid_host(host));
        }
        for host in [
            "",
            "*.test",
            "127.00.0.1",
            "LOCALHOST",
            "-bad.test",
            "bad-.test",
            "[::1]",
            "soda.test:443",
        ] {
            assert!(!valid_host(host));
        }
        let mut tls =
            ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_cert_resolver(Arc::new(rustls::server::ResolvesServerCertUsingSni::new()));
        tls.alpn_protocols = vec![b"http/1.1".to_vec()];
        let tls = PreparedTls {
            acceptor: TlsAcceptor::from(Arc::new(tls)),
            hosts: vec!["soda.test".into(), "::1".into()],
        };
        let access = Access::new("[::]:443".parse().unwrap(), Some(&tls));
        assert_eq!(access.origin, "https://soda.test");
        assert_eq!(
            access.authorities,
            ["soda.test:443", "soda.test", "[::1]:443", "[::1]"]
        );
        assert!(access.origins.contains(&"https://[::1]".to_owned()));
        assert!(!access.authorities.contains(&"[::]:443".to_owned()));
    }
}
