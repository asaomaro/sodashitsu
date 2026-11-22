//! Read one local clipboard image using the native Linux session helper.

use sodashitsu_protocol::clipboard_image::MAX_IMAGE_BYTES;
use std::{env, ffi::OsString, process::Stdio, time::Duration};
use tokio::{
    io::AsyncReadExt,
    process::{Child, Command},
    sync::oneshot::{Receiver, error::TryRecvError},
    time::{Instant, sleep_until},
};

const READ_TIME: Duration = Duration::from_secs(2);
const TARGET_BYTES: usize = 4096;
const FORMATS: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

pub struct Image {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    Invalid,
    Limit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    X11,
    Wayland,
}

pub async fn read_image(cancel: &mut Receiver<()>) -> Result<Option<Image>, ReadError> {
    read_local_image(None, cancel).await
}

/// Read the X11 selection used by a window already known to be running on X11.
pub async fn read_x11_image(cancel: &mut Receiver<()>) -> Result<Option<Image>, ReadError> {
    read_local_image(Some(Source::X11), cancel).await
}

/// Read the default named Wayland selection of a window already known to use Wayland.
pub async fn read_wayland_image(cancel: &mut Receiver<()>) -> Result<Option<Image>, ReadError> {
    read_local_image(Some(Source::Wayland), cancel).await
}

async fn read_local_image(
    requested: Option<Source>,
    cancel: &mut Receiver<()>,
) -> Result<Option<Image>, ReadError> {
    let Some(source) = local_source(requested, |key| env::var_os(key)) else {
        return Ok(None);
    };
    read_selection(source, Instant::now() + READ_TIME, cancel).await
}

fn local_source(
    requested: Option<Source>,
    get: impl Fn(&str) -> Option<OsString>,
) -> Option<Source> {
    let set = |name| get(name).is_some_and(|value| !value.is_empty());
    if [
        "SSH_CONNECTION",
        "SSH_TTY",
        "SSH_CLIENT",
        "WSL_INTEROP",
        "WSL_DISTRO_NAME",
    ]
    .into_iter()
    .any(set)
    {
        return None;
    }
    if requested == Some(Source::Wayland) || (requested.is_none() && set("WAYLAND_DISPLAY")) {
        return Some(Source::Wayland);
    }
    get("DISPLAY")
        .and_then(|value| value.into_string().ok())
        .filter(|value| local_display(value))
        .map(|_| Source::X11)
}

fn local_display(value: &str) -> bool {
    let Some((transport, display)) = value.split_once(':') else {
        return false;
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    matches!(transport, "" | "unix" | "unix/")
        && match display.split_once('.') {
            Some((display, screen)) => digits(display) && digits(screen),
            None => digits(display),
        }
}

async fn read_selection(
    source: Source,
    deadline: Instant,
    cancel: &mut Receiver<()>,
) -> Result<Option<Image>, ReadError> {
    let Some(targets) = capture(source.command(None), TARGET_BYTES, deadline, cancel)
        .await
        .map_err(|_| ReadError::Invalid)?
    else {
        return Ok(None);
    };
    let Some(mime) = image_mime(&targets) else {
        return Ok(None);
    };
    match capture(
        source.command(Some(mime)),
        MAX_IMAGE_BYTES,
        deadline,
        cancel,
    )
    .await?
    {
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

impl Source {
    fn command(self, mime: Option<&str>) -> Command {
        let mut command;
        let variables: &[&str];
        match self {
            Self::X11 => {
                command = Command::new("xclip");
                command.args([
                    "-selection",
                    "clipboard",
                    "-target",
                    mime.unwrap_or("TARGETS"),
                    "-out",
                ]);
                variables = &["DISPLAY", "XAUTHORITY", "HOME", "PATH"];
            }
            Self::Wayland => {
                command = Command::new("wl-paste");
                if let Some(mime) = mime {
                    command.args(["--type", mime]);
                } else {
                    command.arg("--list-types");
                }
                variables = &["WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "PATH"];
            }
        }
        command.env_clear().envs(
            variables
                .iter()
                .filter_map(|&key| env::var_os(key).map(|value| (key, value))),
        );
        command
    }
}

async fn capture(
    mut command: Command,
    limit: usize,
    deadline: Instant,
    cancel: &mut Receiver<()>,
) -> Result<Option<Vec<u8>>, ReadError> {
    if Instant::now() >= deadline || !matches!(cancel.try_recv(), Err(TryRecvError::Empty)) {
        return Ok(None);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let Ok(mut child) = command.spawn() else {
        return Ok(None);
    };
    let result = tokio::select! {
        biased;
        _ = cancel => Ok(None),
        _ = sleep_until(deadline) => Ok(None),
        result = collect(&mut child, limit) => result,
    };
    if child.id().is_some() {
        let _ = child.start_kill();
        let _ = child.wait().await;
    }
    result
}

async fn collect(child: &mut Child, limit: usize) -> Result<Option<Vec<u8>>, ReadError> {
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
    fn selects_the_declared_local_session_and_excludes_ssh_and_wsl() {
        for key in [
            "SSH_CONNECTION",
            "SSH_TTY",
            "SSH_CLIENT",
            "WSL_INTEROP",
            "WSL_DISTRO_NAME",
        ] {
            for requested in [None, Some(Source::X11), Some(Source::Wayland)] {
                assert_eq!(
                    local_source(requested, |name| match name {
                        "DISPLAY" => Some(":0".into()),
                        "WAYLAND_DISPLAY" => Some("wayland-0".into()),
                        name if name == key => Some("1".into()),
                        _ => None,
                    }),
                    None
                );
            }
        }
        assert_eq!(local_source(None, |_| None), None);
        assert_eq!(
            local_source(None, |name| (name == "DISPLAY")
                .then(|| OsString::from(":0"))),
            Some(Source::X11)
        );
        let mixed = |name: &str| match name {
            "DISPLAY" => Some(OsString::from(":0")),
            "WAYLAND_DISPLAY" => Some(OsString::from("wayland-0")),
            _ => None,
        };
        assert_eq!(local_source(None, mixed), Some(Source::Wayland));
        assert_eq!(local_source(Some(Source::X11), mixed), Some(Source::X11));
        assert_eq!(
            local_source(Some(Source::Wayland), |name| (name == "DISPLAY")
                .then(|| ":0".into())),
            Some(Source::Wayland)
        );
        assert_eq!(
            local_source(Some(Source::X11), |name| (name == "WAYLAND_DISPLAY")
                .then(|| "wayland-0".into())),
            None
        );
        for local in [":92.0", "unix:0", "unix/:20.1"] {
            assert!(local_display(local));
        }
        for remote_or_invalid in ["localhost:10.0", "remote.example:0", "tcp/:0", ":", ":0."] {
            assert!(!local_display(remote_or_invalid));
        }
    }

    #[test]
    fn builds_the_wayland_commands_from_fixed_arguments() {
        let list = Source::Wayland.command(None);
        let image = Source::Wayland.command(Some("image/png"));
        assert_eq!(list.as_std().get_program(), "wl-paste");
        assert_eq!(
            list.as_std().get_args().collect::<Vec<_>>(),
            ["--list-types"]
        );
        assert_eq!(
            image.as_std().get_args().collect::<Vec<_>>(),
            ["--type", "image/png"]
        );
    }

    #[tokio::test]
    async fn reaps_a_real_helper_before_returning_from_cancel() {
        use std::fs;
        use tokio::{
            sync::oneshot,
            time::{sleep, timeout},
        };

        let marker = env::temp_dir().join(format!(
            "soda-xclip-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let mut command = Command::new("/bin/sh");
        command
            .args([
                "-c",
                "printf '%s\\n' \"$$\" > \"$1\"; exec /bin/sleep 20",
                "helper",
            ])
            .arg(&marker);
        let (stop, mut cancel) = oneshot::channel();
        let task = tokio::spawn(async move {
            capture(
                command,
                64,
                Instant::now() + Duration::from_secs(5),
                &mut cancel,
            )
            .await
        });
        let process = timeout(Duration::from_secs(2), async {
            loop {
                if let Ok(pid) = fs::read_to_string(&marker) {
                    if let Ok(pid) = pid.trim().parse::<u32>() {
                        break format!("/proc/{pid}");
                    }
                }
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        assert!(std::path::Path::new(&process).exists());
        stop.send(()).unwrap();
        assert_eq!(task.await.unwrap(), Ok(None));
        assert!(!std::path::Path::new(&process).exists());
        fs::remove_file(marker).unwrap();
    }
}
