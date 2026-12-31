//! Server-side VSCode CDP auto-launcher for WSL2 / Windows hosts.
//!
//! Launches a dedicated VSCode instance (`--remote-debugging-port=9222` with a
//! dedicated `Sodashitsu\vscode-cdp-profile` user-data-dir), lists connectable
//! running VSCode CDP targets, spawns `sodactl.exe cdp-bridge` on demand, and
//! distinguishes explicit disconnect (stops bridge + dedicated VSCode) from
//! tab close (stops bridge only, leaving VSCode running for reconnection).

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, OnceLock},
    time::Duration,
};
use tokio::{
    process::{Child, Command},
    sync::Mutex,
};
use uuid::Uuid;

pub(super) const CDP_ENDPOINT: &str = "http://127.0.0.1:9222";
const CDP_PROFILE_MARKER: &str = "vscode-cdp-profile";
#[cfg(target_os = "linux")]
const WSL_POWERSHELL: &str = "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe";
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(in crate::runtime) struct LaunchTarget {
    pub id: String,
    pub title: String,
}

#[derive(Deserialize)]
struct RawListItem {
    id: String,
    #[serde(default)]
    title: String,
}

pub(in crate::runtime) struct Launcher {
    soda_origin: String,
    state_dir: PathBuf,
    sodactl_exe: Option<PathBuf>,
    bridges: Mutex<BTreeMap<Uuid, Child>>,
}

static DETECTED_SODACTL: OnceLock<Option<PathBuf>> = OnceLock::new();

fn is_wsl_host() -> bool {
    #[cfg(target_os = "linux")]
    {
        if !Path::new(WSL_POWERSHELL).exists() {
            return false;
        }
        std::fs::read_to_string("/proc/version")
            .map(|v| {
                let lower = v.to_ascii_lowercase();
                lower.contains("microsoft") || lower.contains("wsl")
            })
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

fn find_sodactl_exe() -> Option<PathBuf> {
    if cfg!(not(any(target_os = "windows", target_os = "linux"))) {
        return None;
    }
    #[cfg(target_os = "linux")]
    if !is_wsl_host() {
        return None;
    }
    if let Ok(env_path) = std::env::var("SODA_WIN_SODACTL") {
        let p = PathBuf::from(env_path);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("sodactl.exe");
            if sibling.is_file() {
                return Some(sibling);
            }
        }
    }
    None
}

fn valid_target_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn powershell_cmd(script: &str) -> Command {
    #[cfg(target_os = "linux")]
    let mut cmd = Command::new(WSL_POWERSHELL);
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("powershell.exe");
        c.creation_flags(CREATE_NO_WINDOW);
        c
    };
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    let mut cmd = Command::new("powershell.exe");

    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    cmd
}

impl Launcher {
    pub fn new(state_dir: PathBuf, soda_origin: String) -> Arc<Self> {
        let sodactl_exe = DETECTED_SODACTL.get_or_init(find_sodactl_exe).clone();
        Arc::new(Self {
            soda_origin,
            state_dir,
            sodactl_exe,
            bridges: Mutex::new(BTreeMap::new()),
        })
    }

    pub fn available(&self) -> bool {
        self.sodactl_exe.is_some()
    }

    pub fn state_dir(&self) -> &Path {
        &self.state_dir
    }

    pub fn soda_origin(&self) -> &str {
        &self.soda_origin
    }

    /// Queries running VSCode workbench targets on Windows CDP port 9222.
    /// Returns an empty list if CDP is not listening or no workbench is open.
    pub async fn list_targets(&self) -> Vec<LaunchTarget> {
        let Some(exe) = &self.sodactl_exe else {
            return Vec::new();
        };
        let mut cmd = Command::new(exe);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.args(["cdp-bridge", "--cdp", CDP_ENDPOINT, "--list"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let output = match tokio::time::timeout(Duration::from_secs(5), cmd.output()).await {
            Ok(Ok(out)) if out.status.success() => out,
            _ => return Vec::new(),
        };
        let Ok(items) = serde_json::from_slice::<Vec<RawListItem>>(&output.stdout) else {
            return Vec::new();
        };
        items
            .into_iter()
            .filter(|t| valid_target_id(&t.id))
            .take(32)
            .map(|t| LaunchTarget {
                id: t.id,
                title: t.title.chars().take(256).collect(),
            })
            .collect()
    }

    /// Launches Windows VSCode with CDP port 9222 and a dedicated profile dir.
    pub async fn launch_vscode(&self) -> Result<(), String> {
        if !self.available() {
            return Err("Windows側の自動起動は利用できません".into());
        }
        let script = r#"
$ErrorActionPreference = 'Stop'
$candidates = @(
  (Join-Path $env:LOCALAPPDATA 'Programs\Microsoft VS Code\Code.exe'),
  (Join-Path $env:ProgramFiles 'Microsoft VS Code\Code.exe'),
  (Join-Path ${env:ProgramFiles(x86)} 'Microsoft VS Code\Code.exe')
)
$code = $candidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $code) {
  $cmd = Get-Command code.cmd -ErrorAction SilentlyContinue
  if ($cmd) {
    $cand = Join-Path (Split-Path (Split-Path $cmd.Source -Parent) -Parent) 'Code.exe'
    if (Test-Path $cand) { $code = $cand }
  }
}
if (-not $code) {
  Write-Error 'VSCode (Code.exe) が見つかりません'
  exit 2
}
$profileDir = Join-Path $env:LOCALAPPDATA 'Sodashitsu\vscode-cdp-profile'
$userDir = Join-Path $profileDir 'User'
New-Item -ItemType Directory -Force -Path $userDir | Out-Null
$settingsPath = Join-Path $userDir 'settings.json'
$settings = @{}
if (Test-Path $settingsPath) {
  try {
    $parsed = Get-Content -Raw -Encoding UTF8 $settingsPath | ConvertFrom-Json
    if ($parsed -is [System.Management.Automation.PSCustomObject]) {
      foreach ($p in $parsed.PSObject.Properties) { $settings[$p.Name] = $p.Value }
    }
  } catch { $settings = @{} }
}
$settings['files.simpleDialog.enable'] = $true
$settings['window.dialogStyle'] = 'custom'
$settings['window.titleBarStyle'] = 'custom'
$json = $settings | ConvertTo-Json -Depth 10
[System.IO.File]::WriteAllText($settingsPath, $json, [System.Text.UTF8Encoding]::new($false))
Start-Process -FilePath $code -ArgumentList @(
  '--remote-debugging-port=9222',
  "--user-data-dir=$profileDir",
  '--no-first-run',
  '--disable-workspace-trust'
) | Out-Null
"#;
        let out = tokio::time::timeout(Duration::from_secs(10), powershell_cmd(script).output())
            .await
            .map_err(|_| "VSCodeの起動がタイムアウトしました".to_owned())?
            .map_err(|e| format!("VSCodeの起動に失敗しました: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            return Err(if err.is_empty() {
                "VSCode (Code.exe) の起動に失敗しました".into()
            } else {
                format!("VSCodeの起動に失敗しました: {err}")
            });
        }
        Ok(())
    }

    /// Spawns `sodactl.exe cdp-bridge` for a viewer and tracks the child handle.
    pub async fn spawn_bridge(
        &self,
        viewer_id: Uuid,
        token: &str,
        target_id: &str,
        allow_input: bool,
        allow_fit: bool,
    ) -> Result<(), String> {
        let Some(exe) = &self.sodactl_exe else {
            return Err("Windows側の自動起動は利用できません".into());
        };
        self.stop_bridge_only(viewer_id).await;
        let mut cmd = Command::new(exe);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.args([
            "cdp-bridge",
            "--soda",
            self.soda_origin(),
            "--token",
            token,
            "--cdp",
            CDP_ENDPOINT,
            "--target",
            target_id,
        ]);
        if allow_input {
            cmd.arg("--allow-input");
            if allow_fit {
                cmd.arg("--allow-fit");
            }
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let child = cmd
            .spawn()
            .map_err(|e| format!("VSCodeブリッジの起動に失敗しました: {e}"))?;
        self.bridges.lock().await.insert(viewer_id, child);
        Ok(())
    }

    /// Stops only the server-spawned `sodactl.exe` bridge for `viewer_id`.
    /// Leaves VSCode running so reopening the tab can reconnect.
    pub async fn stop_bridge_only(&self, viewer_id: Uuid) {
        let child = self.bridges.lock().await.remove(&viewer_id);
        if let Some(mut child) = child {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
    }

    /// Stops all server-spawned `sodactl.exe` bridges (e.g. on server shutdown).
    pub async fn stop_all_bridges(&self) {
        let children: Vec<Child> = {
            let mut guard = self.bridges.lock().await;
            let keys: Vec<Uuid> = guard.keys().copied().collect();
            keys.into_iter().filter_map(|k| guard.remove(&k)).collect()
        };
        for mut child in children {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
    }

    /// Terminates ONLY the dedicated `vscode-cdp-profile` Windows VSCode processes.
    /// Never touches user's normal VSCode windows.
    pub async fn stop_managed_vscode(&self) {
        if !self.available() {
            return;
        }
        let script = format!(
            r#"
$ErrorActionPreference = 'SilentlyContinue'
$procs = Get-CimInstance Win32_Process -Filter "Name='Code.exe'" | Where-Object {{ $_.CommandLine -like '*{marker}*' }}
foreach ($p in $procs) {{
  Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue
}}
"#,
            marker = CDP_PROFILE_MARKER
        );
        let _ = tokio::time::timeout(Duration::from_secs(10), powershell_cmd(&script).output()).await;
    }
}
