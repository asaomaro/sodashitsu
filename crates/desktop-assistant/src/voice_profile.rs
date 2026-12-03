use serde::Deserialize;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    schema: u8,
    python: PathBuf,
    assets_dir: PathBuf,
    runtime_dir: PathBuf,
    data_dir: PathBuf,
    core_version: String,
    pub speaker: u32,
    python_path: Option<PathBuf>,
    device: Option<String>,
}
impl Profile {
    pub fn load(path: &Path) -> Result<Self, &'static str> {
        if !path.is_absolute() {
            return Err("音声設定のパスは絶対パスで指定してください。");
        }
        let fd = nix::fcntl::open(
            path,
            nix::fcntl::OFlag::O_RDONLY
                | nix::fcntl::OFlag::O_NOFOLLOW
                | nix::fcntl::OFlag::O_NONBLOCK
                | nix::fcntl::OFlag::O_CLOEXEC,
            nix::sys::stat::Mode::empty(),
        )
        .map_err(|_| "音声設定を開けません。")?;
        let mut file = fs::File::from(fd);
        let meta = file.metadata().map_err(|_| "音声設定を読めません。")?;
        if !meta.is_file() || meta.len() > 8192 {
            return Err("音声設定は8 KiB以下の通常ファイルにしてください。");
        }
        let mut bytes = Vec::new();
        file.by_ref()
            .take(8193)
            .read_to_end(&mut bytes)
            .map_err(|_| "音声設定を読めません。")?;
        if bytes.len() > 8192 {
            return Err("音声設定が大きすぎます。");
        }
        let profile: Self = serde_json::from_slice(&bytes).map_err(|_| "音声設定が不正です。")?;
        if profile.schema != 1
            || ![
                &profile.python,
                &profile.assets_dir,
                &profile.runtime_dir,
                &profile.data_dir,
            ]
            .iter()
            .all(|p| p.is_absolute())
            || profile
                .python_path
                .as_ref()
                .is_some_and(|p| !p.is_absolute())
            || profile.core_version.is_empty()
            || profile.core_version.len() > 64
            || !profile
                .core_version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
            || profile.speaker > i32::MAX as u32
            || profile
                .device
                .as_ref()
                .is_some_and(|v| v.trim().is_empty() || v.len() > 4096 || v.contains('\0'))
        {
            return Err("音声設定が不正です。");
        }
        Ok(profile)
    }
    pub fn spawn(&self, text: &str) -> std::io::Result<Child> {
        self.command(Some(text), None)?.spawn()
    }
    pub fn command(&self, text: Option<&str>, speaker: Option<u32>) -> std::io::Result<Command> {
        let soda = std::env::current_exe()?.with_file_name("soda");
        let mut cmd = Command::new(soda);
        cmd.arg("voice")
            .arg(if text.is_some() { "speak" } else { "speakers" })
            .arg("--python")
            .arg(&self.python)
            .arg("--assets-dir")
            .arg(&self.assets_dir)
            .arg("--runtime-dir")
            .arg(&self.runtime_dir)
            .arg("--data-dir")
            .arg(&self.data_dir)
            .arg("--core-version")
            .arg(&self.core_version);
        if let Some(text) = text {
            cmd.arg("--speaker")
                .arg(speaker.unwrap_or(self.speaker).to_string())
                .arg("--text")
                .arg(text);
        }
        if let Some(path) = &self.python_path {
            cmd.arg("--python-path").arg(path);
        }
        if let Some(device) = &self.device
            && text.is_some()
        {
            cmd.arg("--device").arg(device);
        }
        cmd.env_clear();
        for key in [
            "PATH",
            "HOME",
            "ALSA_CONFIG_PATH",
            "ALSA_CONFIG_DIR",
            "XDG_CONFIG_HOME",
            "XDG_RUNTIME_DIR",
            "XDG_DATA_HOME",
            "XDG_DATA_DIRS",
            "PIPEWIRE_RUNTIME_DIR",
            "PIPEWIRE_REMOTE",
            "PULSE_RUNTIME_PATH",
            "PULSE_SERVER",
            "PULSE_COOKIE",
            "PULSE_CLIENTCONFIG",
        ] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Ok(cmd)
    }
}
