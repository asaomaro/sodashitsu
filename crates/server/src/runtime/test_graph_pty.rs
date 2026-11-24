//! Native stand-ins for graph integration tests. No real model is started.
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

pub(super) const CODEX_IDLE: &str = "\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H";
const CLAUDE_IDLE: &str = concat!(
    "\x1b[2J\x1b[21;1H────────────────\x1b[22;1H❯ ",
    "\x1b[23;1H────────────────\x1b[24;1H? for shortcuts\x1b[22;3H",
);
pub(super) const CODEX_APPROVAL: &str = concat!(
    "\x1b[2J\x1b[20;1HWould you like to run the following command?",
    "\x1b[21;1H› 1. Yes, proceed (y)",
    "\x1b[22;1H  2. No, and tell Codex what to do differently (esc)",
    "\x1b[23;1HPress enter to confirm or esc to cancel\x1b[21;3H",
);

fn executable(path: &Path, script: &str) {
    fs::write(path, script).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

pub(super) fn recording_agent(folder: &Path) -> (PathBuf, PathBuf) {
    recording_composer(folder, "codex", CODEX_IDLE)
}

pub(super) fn recording_claude(folder: &Path) -> (PathBuf, PathBuf) {
    recording_composer(folder, "claude", CLAUDE_IDLE)
}

fn recording_composer(folder: &Path, process: &str, idle: &str) -> (PathBuf, PathBuf) {
    fs::create_dir(folder).unwrap();
    let binary = folder.join(process);
    let fixture = folder.join("read.py");
    let launcher = folder.join("launch");
    let observed = folder.join("bytes");
    fs::copy("/usr/bin/python3", &binary).unwrap();
    fs::write(
        &fixture,
        format!("idle = {}\n", serde_json::to_string(idle).unwrap())
            + r#"import os
import select
import sys
import tty
from pathlib import Path

tty.setraw(0)
os.write(1, b"\x1b[?2004h" + idle.encode())
control = Path(sys.argv[1]).with_name('screen') if Path(sys.executable).name == 'claude' else None
with open(sys.argv[1], "wb", buffering=0) as received:
    while True:
        if control is not None and control.exists():
            os.write(1, control.read_bytes())
            control.unlink()
        if select.select([0], [], [], 0.01 if control is not None else None)[0]:
            data = os.read(0, 1)
            if not data:
                break
            received.write(data)
"#,
    )
    .unwrap();
    executable(
        &launcher,
        &format!(
            "#!/bin/sh\nexec '{}' '{}' '{}'\n",
            binary.display(),
            fixture.display(),
            observed.display()
        ),
    );
    (launcher, observed)
}

pub(super) fn drawable_agent(folder: &Path) -> PathBuf {
    fs::create_dir(folder).unwrap();
    let binary = folder.join("codex");
    let launcher = folder.join("launch");
    fs::copy("/bin/cat", &binary).unwrap();
    executable(
        &launcher,
        &format!(
            "#!/bin/sh\n/usr/bin/stty -echo -icanon\nexec '{}'\n",
            binary.display()
        ),
    );
    launcher
}

pub(super) fn recording_key_agent(folder: &Path) -> (PathBuf, PathBuf, PathBuf) {
    fs::create_dir(folder).unwrap();
    let binary = folder.join("codex");
    let fixture = folder.join("keys.py");
    let launcher = folder.join("launch");
    let captured = folder.join("bytes");
    let mode = folder.join("approval");
    let replacement = folder.join("replacement");
    fs::create_dir(&replacement).unwrap();
    fs::copy("/usr/bin/python3", replacement.join("codex")).unwrap();
    fs::copy("/usr/bin/python3", &binary).unwrap();
    let idle = serde_json::to_string(CODEX_IDLE).unwrap();
    let approval = serde_json::to_string(CODEX_APPROVAL).unwrap();
    let script = format!("idle = {idle}\napproval = {approval}\n");
    fs::write(
        &fixture,
        script
            + r#"import os
import select
import sys
import tty
from pathlib import Path

tty.setraw(0)
os.write(1, b"\x1b[?2004h" + idle.encode())
switched = False
phase = Path(sys.argv[2])
replacement = phase.with_name("replacement")
repaint = phase.with_name("repaint")
repainted = phase.with_name("repainted")
with open(sys.argv[1], "ab", buffering=0) as captured:
    while True:
        if len(sys.argv) == 3 and (replacement / "go").exists():
            os.execv(replacement / "codex", [str(replacement / "codex"), *sys.argv, "new-image"])
        if not switched and os.path.exists(sys.argv[2]):
            os.write(1, b"\x1b[?1h" + approval.encode())
            switched = True
        if repaint.exists() and not repainted.exists():
            os.write(1, idle.encode())
            repainted.touch()
        if select.select([0], [], [], 0.01)[0]:
            data = os.read(0, 4096)
            if not data:
                break
            captured.write(data)
"#,
    )
    .unwrap();
    executable(
        &launcher,
        &format!(
            "#!/bin/sh\nexec '{}' '{}' '{}' '{}'\n",
            binary.display(),
            fixture.display(),
            captured.display(),
            mode.display()
        ),
    );
    (launcher, captured, mode)
}
