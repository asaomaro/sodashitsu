//! Read one local X11 clipboard image using the existing xclip convention.

use sodashitsu_protocol::clipboard_image::MAX_IMAGE_BYTES;
use std::{env, ffi::OsString, process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

const READ_TIME: Duration = Duration::from_secs(2);
const TARGET_BYTES: usize = 4096;
const FORMATS: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
const HELPER_ENV: [&str; 4] = ["DISPLAY", "XAUTHORITY", "HOME", "PATH"];

pub struct Image {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    Invalid,
    Limit,
}

pub async fn read_image() -> Result<Option<Image>, ReadError> {
    if !local_x11(|key| env::var_os(key)) {
        return Ok(None);
    }
    timeout(READ_TIME, read_x11()).await.unwrap_or(Ok(None))
}

fn local_x11(get: impl Fn(&str) -> Option<OsString>) -> bool {
    let set = |name| get(name).is_some_and(|value| !value.is_empty());
    set("DISPLAY")
        && ![
            "SSH_CONNECTION",
            "SSH_TTY",
            "SSH_CLIENT",
            "WAYLAND_DISPLAY",
            "WSL_INTEROP",
            "WSL_DISTRO_NAME",
        ]
        .into_iter()
        .any(set)
}

async fn read_x11() -> Result<Option<Image>, ReadError> {
    let Some(targets) = capture("TARGETS", TARGET_BYTES)
        .await
        .map_err(|_| ReadError::Invalid)?
    else {
        return Ok(None);
    };
    let Some(mime) = image_mime(&targets) else {
        return Ok(None);
    };
    match capture(mime, MAX_IMAGE_BYTES).await? {
        Some(bytes) if bytes.is_empty() => Err(ReadError::Invalid),
        Some(bytes) => Ok(Some(Image { mime, bytes })),
        None => Ok(None),
    }
}

fn image_mime(targets: &[u8]) -> Option<&'static str> {
    FORMATS.into_iter().find(|format| {
        targets
            .split(u8::is_ascii_whitespace)
            .any(|target| target == format.as_bytes())
    })
}

async fn capture(target: &str, limit: usize) -> Result<Option<Vec<u8>>, ReadError> {
    let mut command = Command::new("xclip");
    command
        .args(["-selection", "clipboard", "-target", target, "-out"])
        .env_clear()
        .envs(
            HELPER_ENV
                .into_iter()
                .filter_map(|key| env::var_os(key).map(|value| (key, value))),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let Ok(mut child) = command.spawn() else {
        return Ok(None);
    };
    let Some(mut stdout) = child.stdout.take() else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        let Ok(count) = stdout.read(&mut chunk).await else {
            return Ok(None);
        };
        if count == 0 {
            break;
        }
        let needed = bytes.len() + count;
        if needed > limit {
            return Err(ReadError::Limit);
        }
        if needed > bytes.capacity() {
            let capacity = (bytes.capacity() * 2).clamp(needed, limit);
            bytes
                .try_reserve_exact(capacity - bytes.len())
                .map_err(|_| ReadError::Limit)?;
        }
        bytes.extend_from_slice(&chunk[..count]);
    }
    Ok(child
        .wait()
        .await
        .ok()
        .filter(|status| status.success())
        .map(|_| bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_the_supported_mime_in_preference_order() {
        assert_eq!(
            image_mime(b"image/gif\nimage/jpeg\timage/webp image/png"),
            Some("image/png")
        );
        assert_eq!(image_mime(b"image/webp\nimage/gif"), Some("image/gif"));
        assert_eq!(
            image_mime(b"UTF8_STRING\nimage/png-untrusted\nimage/svg+xml"),
            None
        );
    }

    #[test]
    fn requires_a_local_x11_session_before_running_the_helper() {
        for key in [
            "SSH_CONNECTION",
            "SSH_TTY",
            "SSH_CLIENT",
            "WAYLAND_DISPLAY",
            "WSL_INTEROP",
            "WSL_DISTRO_NAME",
        ] {
            assert!(!local_x11(
                |name| (name == "DISPLAY" || name == key).then(|| OsString::from("1"))
            ));
        }
        assert!(!local_x11(|_| None));
        assert!(local_x11(
            |name| (name == "DISPLAY").then(|| OsString::from(":0"))
        ));
    }
}
