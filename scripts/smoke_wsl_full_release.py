#!/usr/bin/env python3
"""Real WSL2 + WSLg E2E verification for T11.01.wsl-full & T11.03.wsl-full:
1. Core archive compatibility: package-linux.py default core archive passes smoke_linux_release.py::extract().
2. Full archives (v1=HEAD~1, v2=HEAD): verify manifest.json (bundle=='full', bytes, sha256) and tar permissions
   (bin/* == 0o755, all other files == 0o644).
3. Fresh install (v1):
   - Unauthenticated POST /api/v1/workspaces -> 401
   - Extracted v1 `bin/sodactl` login/session/state + workspace + real bash PTY command execution
   - Node.js JS extension (`packages/extension-sdk/examples/app.mjs`): pre-approval pending/run_id None -> approve -> run_id live
   - Extracted v1 `bin/soda voice speak --device null` with extracted `share/sodashitsu/voice-core` + real VOICEVOX CORE 0.17.1
   - Live WSLg `DISPLAY=:0` (`GDK_BACKEND=x11`, `NO_AT_BRIDGE=0`): extracted v1 `bin/soda-desktop-assistant settings`
     ("操舵室の設定" -> "閉じる" exit 0) & `bin/soda-desktop-webview` ("操舵室 WebView" -> WebKit children -> "閉じる" exit 0 + reclamation)
   - Write isolated `XDG_CONFIG_HOME/sodashitsu/desktop.json` baseline
4. Normal upgrade (v1 -> v2):
   - SIGTERM v1 `soda` (old PTY terminates) -> start extracted v2 `bin/soda` on same isolated state/HOME/XDG_*
   - Verify v1 session valid via v2 `bin/sodactl`, workspace UUID preserved, approved extension still approved & running,
     `desktop.json` preserved byte-for-byte, v2 voice playback ok, v2 WSLg WebView launch/close/reclamation ok, new PTY command ok
5. Startup failure & recovery:
   - Stop v2 `soda`, snapshot SHA-256 of all files in `state` dir
   - Occupy a loopback TCP port and start v2 `bin/soda serve --listen 127.0.0.1:<occupied>` -> assert non-zero exit
   - Verify all `state` file SHA-256 hashes are completely unchanged
   - Release port, restart v2 `bin/soda serve` on same state -> verify workspace UUID, approved extension live,
     `desktop.json` intact, and new real PTY command ok.
"""
from contextlib import ExitStack
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import select
import shutil
import signal
import socket
import subprocess
import sys
import tarfile
import tempfile
import time

SCRIPTS_DIR = Path(__file__).resolve().parent
ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

import desktop_accessibility as gui
from smoke_agent_conversation import login
from smoke_agent_extra_detection import output, pane_status, with_socket
from smoke_desktop_extension_webview import Operator, prepare_project
from smoke_desktop_webview import WINDOW, close as close_webview, processes_of, window
import smoke_linux_release as core_release
import smoke_machine_ssh as fixture
from smoke_voice_alsa_playback import speak
from smoke_web_preview_registration import pane
from smoke_wsl_voice_playback import clean_wslg_env, require_wslg_audio_env, resolve_aplay


def until(predicate, timeout=15.0, interval=0.05, message="condition timed out"):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        val = predicate()
        if val:
            return val
        time.sleep(interval)
    raise AssertionError(message)


def require_wslg_full_env():
    if not (os.environ.get("WSL_INTEROP") or os.environ.get("WSL_DISTRO_NAME")):
        raise AssertionError("WSL_INTEROP or WSL_DISTRO_NAME required (real WSL2)")
    display = os.environ.get("DISPLAY", "")
    assert display.startswith(":"), f"expected local WSLg DISPLAY=:N, got {display!r}"
    require_wslg_audio_env()


def git_commit(rev: str) -> str:
    return subprocess.check_output(
        ["git", "-C", str(ROOT), "rev-parse", "--verify", f"{rev}^{{commit}}"],
        text=True,
        timeout=10,
    ).strip()


def run_packager(out_dir: Path, revision: str, prebuilt_dir: Path, full: bool) -> Path:
    cmd = [
        sys.executable,
        str(ROOT / "scripts/package-linux.py"),
        str(out_dir),
        "--revision",
        revision,
        "--prebuilt-dir",
        str(prebuilt_dir),
    ]
    if full:
        cmd.append("--full")
    env = dict(os.environ)
    cargo_bin = str(Path.home() / ".cargo/bin")
    env["PATH"] = f"{cargo_bin}:{env.get('PATH', '/usr/bin:/bin')}"
    res = subprocess.run(cmd, cwd=ROOT, env=env, capture_output=True, text=True, timeout=60)
    assert res.returncode == 0, f"package-linux.py failed: {res.stderr}"
    archive = Path(res.stdout.strip().splitlines()[-1])
    assert archive.is_file(), f"archive missing: {archive}"
    return archive


def verify_and_extract_full(archive: Path, dest: Path, expected_commit: str) -> Path:
    with tarfile.open(archive, "r:gz") as pkg:
        members = pkg.getmembers()
        assert members, "empty full archive"
        pkg_root, sep, _ = members[0].name.partition("/")
        assert sep and re.fullmatch(r"sodashitsu-linux-x86_64-full-[0-9a-f]{12}", pkg_root), pkg_root
        assert pkg_root.endswith(expected_commit[:12]), (pkg_root, expected_commit)
        for m in members:
            assert m.isfile() and m.size > 0, (m.name, m.size)
            rel = m.name[len(pkg_root) + 1 :]
            if rel.startswith("bin/"):
                assert (m.mode & 0o777) == 0o755, f"expected 0755 for {rel}, got {oct(m.mode)}"
            else:
                assert (m.mode & 0o777) == 0o644, f"expected 0644 for {rel}, got {oct(m.mode)}"
        pkg.extractall(dest, filter="data")

    release_dir = dest / pkg_root
    manifest = json.loads((release_dir / "manifest.json").read_bytes())
    assert manifest.get("bundle") == "full", manifest
    assert manifest["sourceCommit"] == expected_commit
    assert manifest["target"] == "x86_64-unknown-linux-gnu" and manifest["profile"] == "release"

    for bin_name in ("soda", "sodactl", "soda-desktop-assistant", "soda-desktop-webview"):
        assert f"bin/{bin_name}" in manifest["files"], f"missing bin/{bin_name} in manifest"
        assert os.access(release_dir / "bin" / bin_name, os.X_OK)

    voice_files = [k for k in manifest["files"] if k.startswith("share/sodashitsu/voice-core/")]
    assert len(voice_files) >= 10, f"expected voice-core assets in manifest, got {len(voice_files)}"

    for rel, rec in manifest["files"].items():
        p = release_dir / rel
        data = p.read_bytes()
        assert rec == {"bytes": len(data), "sha256": sha256(data).hexdigest()}, (rel, rec)

    return release_dir


def start_soda_bin(soda_bin: Path, state_dir: Path, env: dict, listen="127.0.0.1:0", expect_token=True):
    proc = subprocess.Popen(
        [str(soda_bin), "serve", "--state-dir", str(state_dir), "--listen", listen],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    url = None
    token = None
    out_buf = ""
    err_buf = ""
    deadline = time.monotonic() + 15.0
    while time.monotonic() < deadline and (not url or (expect_token and not token)):
        if proc.poll() is not None:
            raise AssertionError(f"soda exited early ({proc.returncode}): out={out_buf} err={err_buf}")
        rlist, _, _ = select.select([proc.stdout, proc.stderr], [], [], 0.1)
        for s in rlist:
            line = s.readline()
            if not line:
                continue
            if s is proc.stdout:
                out_buf += line
            else:
                err_buf += line
            t = line.strip()
            if t.startswith("{"):
                try:
                    obj = json.loads(t)
                    if isinstance(obj.get("url"), str):
                        url = obj["url"]
                    if isinstance(obj.get("token"), str):
                        token = obj["token"]
                except Exception:
                    pass
    if not url or (expect_token and not token):
        proc.kill()
        raise AssertionError(f"soda startup timeout: out={out_buf} err={err_buf}")
    return proc, url, token


def proc_start_ticks(pid: int):
    try:
        stat = Path(f"/proc/{pid}/stat").read_text()
        rest = stat.rsplit(")", 1)[1].split()
        # rest[0] is state (field 3); field 22 (starttime) is index 19
        if rest[0] in ("Z", "X", "x"):
            return None
        return rest[19]
    except OSError:
        return None


def stop_proc(proc: subprocess.Popen, expect_clean=True):
    if proc.poll() is None:
        proc.send_signal(signal.SIGTERM)
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)
            if expect_clean:
                raise AssertionError("soda did not exit cleanly on SIGTERM within 10s")


def snapshot_tree_sha256(root: Path) -> dict:
    snap = {}
    for p in sorted(root.rglob("*")):
        if p.is_file():
            snap[p.relative_to(root).as_posix()] = sha256(p.read_bytes()).hexdigest()
    return snap


def observe_webkit_helpers(pid, timeout=12.0):
    return until(
        lambda: (
            h := processes_of(pid),
            h
            if any(v[0].startswith("WebKitWebProc") for v in h.values())
            and any(v[0].startswith("WebKitNetwork") for v in h.values())
            else None,
        )[1],
        timeout=timeout,
        message="expected WebKitWebProcess & WebKitNetworkProcess",
    )


def verify_wslg_webview(webview_bin: Path, screen, url: str):
    gui.WINDOW = WINDOW
    with window(webview_bin, url) as child:
        screen.observe(child.pid, WINDOW, "ログイン", "閉じる")
        observe_webkit_helpers(child.pid)
        close_webview(screen, child)


def verify_wslg_settings(assistant_bin: Path, screen, env: dict):
    title = "操舵室の設定"
    gui.WINDOW = title
    proc = subprocess.Popen(
        [str(assistant_bin), "settings"],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    try:
        frame = screen.observe(proc.pid, title, "閉じる")
        assert frame["閉じる"].do_action(0)
        rc = proc.wait(timeout=10)
        assert rc == 0, f"soda-desktop-assistant settings exited {rc}"
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait(timeout=5)
        gui.WINDOW = WINDOW


def verify_voice_null(soda_bin: Path, voice_assets: Path, voice_home: Path, aplay: Path, work_root: Path, label: str):
    aplay_dir = work_root / f"aplay-{label}"
    aplay_dir.mkdir(mode=0o700, exist_ok=True)
    link = aplay_dir / "aplay"
    if not link.exists():
        link.symlink_to(aplay)
    env = clean_wslg_env(aplay_dir)
    data_dir = work_root / f"voice-data-{label}"
    data_dir.mkdir(mode=0o700, exist_ok=True)
    cmd = speak(str(soda_bin), voice_assets, voice_home / "runtime", data_dir, "null", voice_home / "python")
    res = subprocess.run(cmd, env=env, capture_output=True, timeout=35)
    assert res.returncode == 0 and not res.stdout, (label, res.returncode, res.stderr)


def verify_new_pty(url: str, cookie: str, work_dir: Path, marker_name: str):
    code, _, created = fixture.http(url, "POST", "/api/v1/workspaces", {"cwd": str(work_dir), "shell": "/bin/bash"}, cookie)
    assert code in (200, 201), (code, created)
    pane_id = created["pane_id"]
    ws_id = created["workspace_id"]
    st = pane_status(url, cookie, pane_id)
    run_id = st["run_id"]
    sock = with_socket(url, cookie)
    try:
        marker_file = work_dir / marker_name
        pid_file = work_dir / (marker_name + ".pid")
        output(sock, {"pane_id": pane_id, "run_id": run_id}, f"printf '%s\\n' $$ > '{pid_file}' && touch '{marker_file}'\r")
        until(lambda: marker_file.exists() and pid_file.exists(), timeout=10.0, message=f"PTY marker {marker_name} not created")
        shell_pid = int(pid_file.read_text().strip())
        shell_start = proc_start_ticks(shell_pid)
        assert shell_start is not None, f"PTY shell pid {shell_pid} not alive"
    finally:
        sock.socket.close()
    return ws_id, pane_id, run_id, shell_pid, shell_start


def main():
    os.umask(0o077)
    require_wslg_full_env()
    prebuilt = ROOT / "target/release"
    aplay = resolve_aplay()
    voice_home = Path(os.environ.get("SODA_TEST_VOICE_HOME", Path.home() / ".local/share/sodashitsu/voice-core")).resolve(strict=True)
    node_bin = shutil.which("node")
    js_ext = ROOT / "packages/extension-sdk/examples/app.mjs"
    assert node_bin and js_ext.is_file()

    v1_commit = git_commit("HEAD~1")
    v2_commit = git_commit("HEAD")
    assert v1_commit != v2_commit

    with tempfile.TemporaryDirectory(prefix="soda-wsl-full-release-") as tmp:
        root = Path(tmp)
        os.chmod(root, 0o700)
        pkg_out = root / "archives"
        pkg_out.mkdir(mode=0o700)

        # 1. Core archive compatibility check via existing smoke_linux_release.py::extract()
        core_archive = run_packager(pkg_out, "HEAD", prebuilt, full=False)
        core_extract = root / "extract-core"
        core_extract.mkdir(mode=0o700)
        core_release.extract(core_archive, core_extract, v2_commit, str(ROOT))
        print(f"ok core archive compatibility verified via smoke_linux_release.extract(): {core_archive.name}", flush=True)

        # 2. Full archives (v1 & v2) build & verification
        v1_archive = run_packager(pkg_out, "HEAD~1", prebuilt, full=True)
        v2_archive = run_packager(pkg_out, "HEAD", prebuilt, full=True)
        v1_dir = verify_and_extract_full(v1_archive, root / "extract-v1", v1_commit)
        v2_dir = verify_and_extract_full(v2_archive, root / "extract-v2", v2_commit)
        print(f"ok full archives verified (v1={v1_archive.name}, v2={v2_archive.name})", flush=True)

        # Isolated environment for v1/v2 runtime & GUI
        home = root / "home"
        state_dir = root / "state"
        work_dir = root / "work"
        project = root / "project"
        xdg_cfg = root / "xdg-config"
        xdg_state = root / "xdg-state"
        xdg_data = root / "xdg-data"
        for d in (home, state_dir, work_dir, xdg_cfg, xdg_state, xdg_data):
            d.mkdir(mode=0o700)

        for k in list(os.environ.keys()):
            if k.startswith("SODA_"):
                os.environ.pop(k, None)
        os.environ["HOME"] = str(home)
        os.environ["XDG_CONFIG_HOME"] = str(xdg_cfg)
        os.environ["XDG_STATE_HOME"] = str(xdg_state)
        os.environ["XDG_DATA_HOME"] = str(xdg_data)
        os.environ["GDK_BACKEND"] = "x11"
        os.environ["NO_AT_BRIDGE"] = "0"

        srv_env = {
            k: v for k, v in os.environ.items()
            if not k.startswith("SODA_") and k not in ("DISPLAY", "WAYLAND_DISPLAY")
        }
        gui_env = dict(os.environ)
        screen = gui.Screen()

        # Prepare isolated extension project
        extension_id = "wsl-full-node"
        prepare_project(
            project,
            {"kind": "javascript", "node": str(node_bin), "script": str(js_ext), "args": []},
            extension_id,
            {"PATH": "/usr/bin:/bin", "HOME": str(home), "TMPDIR": str(root), "LANG": "C.UTF-8"},
        )

        # Write isolated desktop settings baseline
        desktop_cfg = xdg_cfg / "sodashitsu" / "desktop.json"
        desktop_cfg.parent.mkdir(mode=0o700, exist_ok=True)
        desktop_cfg_bytes = json.dumps({"schemaVersion": 1, "serverUrl": "http://127.0.0.1:4400"}, indent=2).encode() + b"\n"
        desktop_cfg.write_bytes(desktop_cfg_bytes)
        desktop_cfg.chmod(0o600)

        # --- 3. Fresh install (v1) ---
        v1_proc, v1_url, v1_token = start_soda_bin(v1_dir / "bin/soda", state_dir, srv_env)
        try:
            # Unauthenticated 401
            code, _, _ = fixture.http(v1_url, "POST", "/api/v1/workspaces", {"cwd": str(work_dir)})
            assert code == 401, f"expected 401, got {code}"

            # v1 sodactl login / session / state
            v1_cli_env = {**srv_env, "PATH": f"{v1_dir / 'bin'}:/usr/bin:/bin"}
            v1_session = core_release.cli(v1_dir / "bin", v1_cli_env, v1_url, "login", "SODA_TOKEN", v1_token)
            core_release.state_from_cli(v1_dir / "bin", v1_cli_env, v1_url, v1_session)

            # v1 workspace + real PTY + extension registration & approval
            v1_cookie = login(v1_url, v1_token)
            ws_id, _, _, v1_shell_pid, v1_shell_start = verify_new_pty(v1_url, v1_cookie, work_dir, "v1-pty-ok.txt")

            sock = with_socket(v1_url, v1_cookie)
            try:
                op = Operator(v1_url, v1_cookie, sock)
                op.app(ws_id, {"kind": "set_project", "workspace_id": ws_id, "project_dir": str(project)})
                op.call("POST", "extensions/reload")
                until(lambda: op.extension(extension_id), timeout=15.0, message="v1 extension discovered")
                row = op.extension(extension_id)
                assert row["decision"] == "pending" and row["run_id"] is None, row
                op.change("extensions", {"key": row["key"], "digest": row["digest"], "change": {"kind": "approve"}})
                until(lambda: (op.extension(extension_id) or {}).get("run_id") is not None, timeout=15.0, message="v1 extension running")
            finally:
                sock.socket.close()

            # v1 voice synthesis/playback using packaged share/sodashitsu/voice-core
            verify_voice_null(v1_dir / "bin/soda", v1_dir / "share/sodashitsu/voice-core", voice_home, aplay, root, "v1")

            # v1 live WSLg desktop assistant & WebView
            verify_wslg_settings(v1_dir / "bin/soda-desktop-assistant", screen, gui_env)
            verify_wslg_webview(v1_dir / "bin/soda-desktop-webview", screen, v1_url)
            print("ok v1 fresh install (unauth=401, sodactl, PTY, Node ext approved, voice, WSLg GTK+WebView)", flush=True)
        finally:
            stop_proc(v1_proc, expect_clean=True)

        # Verify old v1 PTY shell terminated after v1 SIGTERM stop
        until(
            lambda: proc_start_ticks(v1_shell_pid) != v1_shell_start,
            timeout=10.0,
            message=f"old v1 PTY shell pid {v1_shell_pid} still alive after v1 SIGTERM",
        )
        print(f"ok v1 SIGTERM clean stop & old PTY shell terminated (pid={v1_shell_pid})", flush=True)

        # --- 4. Normal upgrade (v1 -> v2) ---
        v2_proc, v2_url, _ = start_soda_bin(v2_dir / "bin/soda", state_dir, srv_env, expect_token=False)
        try:
            # v1 session remains valid on v2 and preserves workspace UUID
            v2_cli_env = {**srv_env, "PATH": f"{v2_dir / 'bin'}:/usr/bin:/bin"}
            snap = core_release.state_from_cli(v2_dir / "bin", v2_cli_env, v2_url, v1_session)
            ws_ids = [w["id"] for w in snap["workspaces"]]
            assert ws_id in ws_ids, f"workspace {ws_id} not preserved after v1->v2 upgrade: {ws_ids}"

            # Approved extension remains approved & running on v2
            v2_cookie = f"soda_rust_session={v1_session}"
            sock = with_socket(v2_url, v2_cookie)
            try:
                op = Operator(v2_url, v2_cookie, sock)
                until(
                    lambda: (r := op.extension(extension_id)) and r["approval"] == "approved" and r.get("run_id") is not None,
                    timeout=15.0,
                    message="approved extension did not resume on v2",
                )
            finally:
                sock.socket.close()

            # Desktop config preserved byte-for-byte
            assert desktop_cfg.read_bytes() == desktop_cfg_bytes
            # v2 voice, WSLg WebView, and new real PTY
            verify_voice_null(v2_dir / "bin/soda", v2_dir / "share/sodashitsu/voice-core", voice_home, aplay, root, "v2")
            verify_wslg_webview(v2_dir / "bin/soda-desktop-webview", screen, v2_url)
            verify_new_pty(v2_url, v2_cookie, work_dir, "v2-pty-ok.txt")
            print("ok v1->v2 normal upgrade (session+workspace+approved ext+desktop.json preserved, v2 voice+WebView+PTY)", flush=True)
        finally:
            stop_proc(v2_proc)

        # --- 5. Startup failure & recovery ---
        before_sha = snapshot_tree_sha256(state_dir)
        assert before_sha, "expected non-empty state directory before failure test"

        blocker = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        blocker.bind(("127.0.0.1", 0))
        blocker.listen(1)
        occupied_port = blocker.getsockname()[1]
        try:
            failed = subprocess.run(
                [str(v2_dir / "bin/soda"), "serve", "--state-dir", str(state_dir), "--listen", f"127.0.0.1:{occupied_port}"],
                env=srv_env,
                stdin=subprocess.DEVNULL,
                capture_output=True,
                text=True,
                timeout=10,
            )
            assert failed.returncode != 0, "expected non-zero exit when listen port is occupied"
        finally:
            blocker.close()

        after_fail_sha = snapshot_tree_sha256(state_dir)
        assert after_fail_sha == before_sha, f"state modified on startup failure: {before_sha} vs {after_fail_sha}"

        rec_proc, rec_url, _ = start_soda_bin(v2_dir / "bin/soda", state_dir, srv_env, expect_token=False)
        try:
            v2_cli_env = {**srv_env, "PATH": f"{v2_dir / 'bin'}:/usr/bin:/bin"}
            snap = core_release.state_from_cli(v2_dir / "bin", v2_cli_env, rec_url, v1_session)
            assert ws_id in [w["id"] for w in snap["workspaces"]]
            rec_cookie = f"soda_rust_session={v1_session}"
            sock = with_socket(rec_url, rec_cookie)
            try:
                op = Operator(rec_url, rec_cookie, sock)
                until(
                    lambda: (r := op.extension(extension_id)) and r["approval"] == "approved" and r.get("run_id") is not None,
                    timeout=15.0,
                    message="approved extension did not recover after startup failure",
                )
            finally:
                sock.socket.close()
            assert desktop_cfg.read_bytes() == desktop_cfg_bytes
            verify_new_pty(rec_url, rec_cookie, work_dir, "recovery-pty-ok.txt")
            print("ok startup failure (state SHA-256 unchanged) & full recovery (workspace+ext+desktop.json+PTY)", flush=True)
        finally:
            stop_proc(rec_proc)

    print("PASS: WSL2 + WSLg full release install, upgrade, and recovery E2E", flush=True)


if __name__ == "__main__":
    main()
