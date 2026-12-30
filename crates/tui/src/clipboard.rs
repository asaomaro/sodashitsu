//! Read one local clipboard image using the native Linux session helper.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use sodashitsu_protocol::clipboard_image::MAX_IMAGE_BYTES;
use std::{env, ffi::OsString, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
    sync::oneshot::{Receiver, error::TryRecvError},
    time::{Instant, sleep_until, timeout},
};

const READ_TIME: Duration = Duration::from_secs(2);
const WSL_READ_TIME: Duration = Duration::from_secs(5);
const WSL_POWERSHELL: &str = "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe";
const WRITE_TIME: Duration = Duration::from_secs(2);
const MAX_TEXT_BYTES: usize = 64 * 1024;
const TARGET_BYTES: usize = 4096;
const REGISTRY_BYTES: usize = 256 * 1024;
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

/// Read the one named seat of a window already known to use Wayland.
pub async fn read_wayland_image(cancel: &mut Receiver<()>) -> Result<Option<Image>, ReadError> {
    read_local_image(Some(Source::Wayland), cancel).await
}

/// Write UTF-8 text (up to 64 KiB) to the local X11/Wayland clipboard via the OS helper.
/// Returns `false` over SSH, when empty/oversized, or if the helper fails or times out.
pub async fn write_text(text: &str) -> bool {
    if text.is_empty() || text.len() > MAX_TEXT_BYTES {
        return false;
    }
    let Some(source) = local_source(None, |key| env::var_os(key)) else {
        return false;
    };
    write_via_command(source.write_command(), text.as_bytes(), WRITE_TIME).await
}

async fn write_via_command(mut command: Command, text: &[u8], limit: Duration) -> bool {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.start_kill();
        let _ = child.wait().await;
        return false;
    };
    let outcome = timeout(limit, async {
        stdin.write_all(text).await?;
        stdin.shutdown().await?;
        drop(stdin);
        child.wait().await
    })
    .await;
    match outcome {
        Ok(Ok(status)) => status.success(),
        _ => {
            let _ = child.start_kill();
            let _ = child.wait().await;
            false
        }
    }
}

async fn read_local_image(
    requested: Option<Source>,
    cancel: &mut Receiver<()>,
) -> Result<Option<Image>, ReadError> {
    if requested.is_none() && wsl_powershell_available(|key| env::var_os(key)) {
        if let Some(image) = read_wsl_windows_image(cancel).await? {
            return Ok(Some(image));
        }
    }
    let Some(source) = local_source(requested, |key| env::var_os(key)) else {
        return Ok(None);
    };
    let deadline = Instant::now() + READ_TIME;
    if requested != Some(Source::Wayland) {
        return read_selection(source, None, deadline, cancel).await;
    }
    let Some((global, seat)) = inspect_wayland_seat(deadline, cancel).await? else {
        return Ok(None);
    };
    let result = read_selection(source, Some(&seat), deadline, cancel).await?;
    if result.is_some() && inspect_wayland_seat(deadline, cancel).await? != Some((global, seat)) {
        return Ok(None);
    }
    Ok(result)
}

fn wsl_powershell_available(get: impl Fn(&str) -> Option<OsString>) -> bool {
    let set = |name| get(name).is_some_and(|value| !value.is_empty());
    if ["SSH_CONNECTION", "SSH_TTY", "SSH_CLIENT"]
        .into_iter()
        .any(set)
    {
        return false;
    }
    ["WSL_INTEROP", "WSL_DISTRO_NAME"].into_iter().any(set) && Path::new(WSL_POWERSHELL).is_file()
}

async fn read_wsl_windows_image(cancel: &mut Receiver<()>) -> Result<Option<Image>, ReadError> {
    let mut command = Command::new(WSL_POWERSHELL);
    command.args([
        "-STA",
        "-NoProfile",
        "-NonInteractive",
        "-InputFormat",
        "None",
        "-Command",
        "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $img = [System.Windows.Forms.Clipboard]::GetImage(); if ($img -ne $null) { $ms = New-Object System.IO.MemoryStream; $img.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png); [Console]::Out.Write([Convert]::ToBase64String($ms.ToArray())) }",
    ]);
    let b64_limit = MAX_IMAGE_BYTES.saturating_mul(4) / 3 + 64;
    let deadline = Instant::now() + WSL_READ_TIME;
    let Some(raw) = capture(command, b64_limit, deadline, cancel).await? else {
        return Ok(None);
    };
    let trimmed = std::str::from_utf8(&raw)
        .map_err(|_| ReadError::Invalid)?
        .trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let bytes = STANDARD.decode(trimmed).map_err(|_| ReadError::Invalid)?;
    if bytes.is_empty() {
        return Ok(None);
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(ReadError::Limit);
    }
    Ok(Some(Image {
        mime: "image/png",
        bytes,
    }))
}

fn local_source(
    requested: Option<Source>,
    get: impl Fn(&str) -> Option<OsString>,
) -> Option<Source> {
    let set = |name| get(name).is_some_and(|value| !value.is_empty());
    if ["SSH_CONNECTION", "SSH_TTY", "SSH_CLIENT"]
        .into_iter()
        .any(set)
    {
        return None;
    }
    let wsl = ["WSL_INTEROP", "WSL_DISTRO_NAME"].into_iter().any(set);
    if wsl {
        if requested == Some(Source::Wayland) {
            return None;
        }
        return get("DISPLAY")
            .and_then(|value| value.into_string().ok())
            .filter(|value| local_display(value))
            .map(|_| Source::X11);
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
    seat: Option<&str>,
    deadline: Instant,
    cancel: &mut Receiver<()>,
) -> Result<Option<Image>, ReadError> {
    let Some(targets) = capture(source.command(None, seat), TARGET_BYTES, deadline, cancel)
        .await
        .map_err(|_| ReadError::Invalid)?
    else {
        return Ok(None);
    };
    let Some(mime) = image_mime(&targets) else {
        return Ok(None);
    };
    match capture(
        source.command(Some(mime), seat),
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

async fn inspect_wayland_seat(
    deadline: Instant,
    cancel: &mut Receiver<()>,
) -> Result<Option<(u32, String)>, ReadError> {
    let registry = capture(
        wayland_tool("wayland-info"),
        REGISTRY_BYTES,
        deadline,
        cancel,
    )
    .await?;
    Ok(registry
        .as_deref()
        .and_then(single_wayland_seat)
        .map(|(global, seat)| (global, seat.to_owned())))
}

fn single_wayland_seat(output: &[u8]) -> Option<(u32, &str)> {
    let mut seats = std::str::from_utf8(output)
        .ok()?
        .strip_prefix("interface: ")?
        .split("\ninterface: ")
        .filter(|section| section.starts_with("'wl_seat',"));
    let section = seats.next()?;
    if seats.next().is_some() {
        return None;
    }
    let mut lines = section.lines();
    let global = lines
        .next()?
        .rsplit_once(", name: ")?
        .1
        .trim()
        .parse()
        .ok()?;
    let seat = lines.find_map(|line| line.trim_start().strip_prefix("name: "))?;
    (!seat.is_empty() && seat.len() <= 256 && !seat.chars().any(char::is_control))
        .then_some((global, seat))
}

fn image_mime(targets: &[u8]) -> Option<&'static str> {
    FORMATS.into_iter().find(|format| {
        targets
            .split(u8::is_ascii_whitespace)
            .any(|target| target == format.as_bytes())
    })
}

impl Source {
    fn command(self, mime: Option<&str>, seat: Option<&str>) -> Command {
        match self {
            Self::X11 => {
                let mut command = tool("xclip", &["DISPLAY", "XAUTHORITY", "HOME", "PATH"]);
                command.args([
                    "-selection",
                    "clipboard",
                    "-target",
                    mime.unwrap_or("TARGETS"),
                    "-out",
                ]);
                command
            }
            Self::Wayland => {
                let mut command = wayland_tool("wl-paste");
                if let Some(seat) = seat {
                    command.args(["--seat", seat]);
                }
                if let Some(mime) = mime {
                    command.args(["--type", mime]);
                } else {
                    command.arg("--list-types");
                }
                command
            }
        }
    }

    fn write_command(self) -> Command {
        match self {
            Self::X11 => {
                let mut command = tool("xclip", &["DISPLAY", "XAUTHORITY", "HOME", "PATH"]);
                command.args(["-selection", "clipboard", "-in"]);
                command
            }
            Self::Wayland => {
                let mut command = wayland_tool("wl-copy");
                command.args(["--type", "text/plain;charset=utf-8"]);
                command
            }
        }
    }
}

fn wayland_tool(program: &str) -> Command {
    tool(program, &["WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "PATH"])
}

fn tool(program: &str, variables: &[&str]) -> Command {
    let mut command = Command::new(program);
    command.env_clear().envs(
        variables
            .iter()
            .filter_map(|&key| env::var_os(key).map(|value| (key, value))),
    );
    command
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
    fn selects_the_declared_local_session_and_excludes_ssh_and_wsl_wayland() {
        for key in ["SSH_CONNECTION", "SSH_TTY", "SSH_CLIENT"] {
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
        for key in ["WSL_INTEROP", "WSL_DISTRO_NAME"] {
            let wsl_env = |name: &str| match name {
                "DISPLAY" => Some(":0".into()),
                "WAYLAND_DISPLAY" => Some("wayland-0".into()),
                name if name == key => Some("1".into()),
                _ => None,
            };
            assert_eq!(local_source(None, wsl_env), Some(Source::X11));
            assert_eq!(local_source(Some(Source::X11), wsl_env), Some(Source::X11));
            assert_eq!(local_source(Some(Source::Wayland), wsl_env), None);
            assert_eq!(
                local_source(Some(Source::X11), |name| match name {
                    "DISPLAY" => Some("10.0.0.1:0".into()),
                    name if name == key => Some("1".into()),
                    _ => None,
                }),
                None
            );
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
        let list = Source::Wayland.command(None, Some("seat0"));
        let image = Source::Wayland.command(Some("image/png"), Some("seat0"));
        assert_eq!(list.as_std().get_program(), "wl-paste");
        assert_eq!(
            list.as_std().get_args().collect::<Vec<_>>(),
            ["--seat", "seat0", "--list-types"]
        );
        assert_eq!(
            image.as_std().get_args().collect::<Vec<_>>(),
            ["--seat", "seat0", "--type", "image/png"]
        );
    }

    #[test]
    fn requires_one_named_seat_from_the_compositor() {
        let single = b"interface: 'wl_compositor', version: 4, name: 1\ninterface: 'wl_seat', version: 8, name: 12\n\tname: seat0\n\tcapabilities: keyboard\n";
        let unnamed = b"interface: 'wl_seat', version: 1, name: 12\n";
        assert_eq!(single_wayland_seat(single), Some((12, "seat0")));
        assert_eq!(single_wayland_seat(unnamed), None);
        assert_eq!(
            single_wayland_seat(&[single.as_slice(), unnamed].concat()),
            None
        );
        assert_eq!(single_wayland_seat(b""), None);
    }

    #[test]
    fn accepts_right_aligned_single_digit_wayland_seat_global() {
        // Real `wayland-info` formats global ids with `%2u` (e.g. `name:  9` on labwc 0.7.1).
        let labwc = b"interface: 'wl_shm',                                     version:  1, name:  1\ninterface: 'wl_seat',                                    version:  8, name:  9\n\tname: seat0\n\tcapabilities:\n";
        assert_eq!(single_wayland_seat(labwc), Some((9, "seat0")));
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

    #[tokio::test]
    async fn write_text_rejects_empty_and_over_limit_bytes() {
        assert!(!write_text("").await);
        let oversized = "a".repeat(MAX_TEXT_BYTES + 1);
        assert!(!write_text(&oversized).await);
    }

    #[tokio::test]
    async fn write_via_command_delivers_utf8_and_reaps_timed_out_helper() {
        use std::fs;

        let out = env::temp_dir().join(format!(
            "soda-clip-write-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let mut ok_cmd = Command::new("/bin/sh");
        ok_cmd.args(["-c", "cat > \"$1\"", "helper"]).arg(&out);
        assert!(write_via_command(ok_cmd, "日本語テスト".as_bytes(), Duration::from_secs(2)).await);
        assert_eq!(fs::read_to_string(&out).unwrap(), "日本語テスト");
        fs::remove_file(&out).unwrap();

        let pid_file = env::temp_dir().join(format!(
            "soda-clip-hang-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let mut hang_cmd = Command::new("/bin/sh");
        hang_cmd
            .args([
                "-c",
                "printf '%s\\n' \"$$\" > \"$1\"; exec /bin/sleep 20",
                "helper",
            ])
            .arg(&pid_file);
        assert!(!write_via_command(hang_cmd, b"x", Duration::from_millis(120)).await);
        if let Ok(pid) = fs::read_to_string(&pid_file) {
            if let Ok(pid) = pid.trim().parse::<u32>() {
                assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists());
            }
            let _ = fs::remove_file(&pid_file);
        }
    }
}
