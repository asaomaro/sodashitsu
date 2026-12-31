use crate::{Error, Result, limits, nonnil};
use serde::Serialize;
use std::net::Ipv6Addr;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Target(String);
impl Target {
    pub fn parse(value: &str) -> Result<Self> {
        if value.is_empty() || value.len() > limits::TARGET_BYTES || !value.is_ascii() {
            return Err(Error::Invalid);
        }
        let uri = value.starts_with("ssh://");
        let address = value.strip_prefix("ssh://").unwrap_or(value);
        let mut parts = address.split('@');
        let first = parts.next().ok_or(Error::Invalid)?;
        let host = if let Some(host) = parts.next() {
            if !atom(first) || parts.next().is_some() {
                return Err(Error::Invalid);
            }
            host
        } else {
            first
        };
        if let Some(rest) = host.strip_prefix('[') {
            let (ip, suffix) = rest.split_once(']').ok_or(Error::Invalid)?;
            ip.parse::<Ipv6Addr>().map_err(|_| Error::Invalid)?;
            if uri {
                port_suffix(suffix)?;
            } else if !suffix.is_empty() {
                return Err(Error::Invalid);
            }
        } else if uri {
            let (host, port) = match host.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (host, None),
            };
            if !atom(host) {
                return Err(Error::Invalid);
            }
            if let Some(port) = port {
                valid_port(port)?;
            }
        } else if !atom(host) {
            // Unbracketed IPv6 is accepted only as a bare host (no URI port).
            host.parse::<Ipv6Addr>().map_err(|_| Error::Invalid)?;
        }
        Ok(Self(value.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn is_reverse(&self) -> bool {
        self.0.starts_with("reverse.")
    }
}
fn atom(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('-')
        && value != "."
        && value != ".."
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}
fn valid_port(value: &str) -> Result<()> {
    if value.is_empty()
        || !value.bytes().all(|c| c.is_ascii_digit())
        || value.parse::<u16>().ok().filter(|p| *p != 0).is_none()
    {
        return Err(Error::Invalid);
    }
    Ok(())
}
fn port_suffix(value: &str) -> Result<()> {
    if value.is_empty() {
        return Ok(());
    }
    valid_port(value.strip_prefix(':').ok_or(Error::Invalid)?)
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct RemoteDirectory(String);
impl RemoteDirectory {
    pub fn parse(value: &str) -> Result<Self> {
        let bytes = value.as_bytes();
        let is_win_abs = bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'\\' || bytes[2] == b'/');
        if (!value.starts_with('/') && !is_win_abs)
            || value.len() > limits::DIRECTORY_BYTES
            || value.chars().any(char::is_control)
        {
            return Err(Error::Invalid);
        }
        Ok(Self(value.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
pub(crate) fn label(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > limits::LABEL_BYTES
        || value.chars().any(char::is_control)
        || value.eq_ignore_ascii_case("local")
    {
        return Err(Error::Invalid);
    }
    Ok(())
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Profile {
    id: Uuid,
    label: String,
    target: Target,
    remote_state_dir: RemoteDirectory,
    enabled: bool,
}
impl Profile {
    pub fn new(
        id: Uuid,
        name: &str,
        target: Target,
        remote_state_dir: RemoteDirectory,
        enabled: bool,
    ) -> Result<Self> {
        nonnil(id)?;
        label(name)?;
        if name == id.to_string() {
            return Err(Error::Invalid);
        }
        Ok(Self {
            id,
            label: name.into(),
            target,
            remote_state_dir,
            enabled,
        })
    }
    pub fn id(&self) -> Uuid {
        self.id
    }
    pub fn label(&self) -> &str {
        &self.label
    }
    pub fn target(&self) -> &Target {
        &self.target
    }
    pub fn remote_state_dir(&self) -> &RemoteDirectory {
        &self.remote_state_dir
    }
    pub fn enabled(&self) -> bool {
        self.enabled
    }
}
