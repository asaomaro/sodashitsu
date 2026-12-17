#!/usr/bin/env python3
"""Non-WSL native Linux (e.g. GitHub Actions ubuntu-latest + Xvfb + dbus-run-session)
full release install, upgrade, and recovery E2E verification for
T11.01.linux-full and T11.03.linux-native.
"""
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import shutil
import socket
import subprocess
import sys
import tempfile

SCRIPT_DIR = Path(__file__).resolve().parent
ROOT = SCRIPT_DIR.parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import desktop_accessibility as gui
from smoke_agent_conversation import login
from smoke_desktop_webview import WINDOW
import smoke_linux_release as core_release
import smoke_machine_ssh as fixture
from smoke_agent_extra_detection import with_socket
from smoke_desktop_extension_webview import Operator, prepare_project
from smoke_wsl_full_release import (
    git_commit,
    proc_start_ticks,
    run_packager,
    snapshot_tree_sha256,
    start_soda_bin,
    stop_proc,
    until,
    verify_and_extract_full,
    verify_new_pty,
    verify_wslg_settings,
    verify_wslg_webview,
)


def require_native_linux_env() -> dict:
    assert sys.platform == "linux", f"expected linux, got {sys.platform}"
    assert not os.environ.get("WSL_INTEROP") and not os.environ.get("WSL_DISTRO_NAME"), (
        "must run on non-WSL native Linux, not WSL"
    )
    proc_ver = Path("/proc/version").read_text(encoding="utf-8", errors="replace")
    assert "microsoft" not in proc_ver.lower() and "wsl" not in proc_ver.lower(), (
        f"unexpected WSL kernel in /proc/version: {proc_ver}"
    )
    display = os.environ.get("DISPLAY", "")
    assert display.startswith(":"), f"expected X11 DISPLAY=:N (Xvfb), got {display!r}"
    assert os.environ.get("DBUS_SESSION_BUS_ADDRESS"), "DBUS_SESSION_BUS_ADDRESS required"
    return {
        "uname": " ".join(platform.uname()),
        "procVersion": proc_ver.strip(),
        "display": display,
    }


def main():
    os.umask(0o077)
    host_info = require_native_linux_env()
    prebuilt = ROOT / "target/release"
    node_bin = shutil.which("node")
    js_ext = ROOT / "packages/extension-sdk/examples/app.mjs"
    assert node_bin and js_ext.is_file(), (node_bin, js_ext)

    v1_commit = git_commit("HEAD~1")
    v2_commit = git_commit("HEAD")
    assert v1_commit != v2_commit

    report = {
        "host": host_info,
        "v1Commit": v1_commit,
        "v2Commit": v2_commit,
        "checks": {},
    }

    with tempfile.TemporaryDirectory(prefix="soda-linux-native-full-") as tmp:
        root = Path(tmp)
        os.chmod(root, 0o700)
        pkg_out = root / "archives"
        pkg_out.mkdir(mode=0o700)

        # 1. Core archive compatibility check
        core_archive = run_packager(pkg_out, "HEAD", prebuilt, full=False)
        core_extract = root / "extract-core"
        core_extract.mkdir(mode=0o700)
        core_release.extract(core_archive, core_extract, v2_commit, str(ROOT))
        report["checks"]["coreArchive"] = {
            "name": core_archive.name,
            "sha256": sha256(core_archive.read_bytes()).hexdigest(),
        }
        print(f"ok core archive verified: {core_archive.name}", flush=True)

        # 2. Full archives (v1 & v2) build & verification (including share/sodashitsu/voice-core assets)
        v1_archive = run_packager(pkg_out, "HEAD~1", prebuilt, full=True)
        v2_archive = run_packager(pkg_out, "HEAD", prebuilt, full=True)
        v1_dir = verify_and_extract_full(v1_archive, root / "extract-v1", v1_commit)
        v2_dir = verify_and_extract_full(v2_archive, root / "extract-v2", v2_commit)
        report["checks"]["fullArchives"] = {
            "v1": {"name": v1_archive.name, "sha256": sha256(v1_archive.read_bytes()).hexdigest()},
            "v2": {"name": v2_archive.name, "sha256": sha256(v2_archive.read_bytes()).hexdigest()},
        }
        print(f"ok full archives verified (v1={v1_archive.name}, v2={v2_archive.name})", flush=True)

        # Isolated runtime & GUI dirs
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

        # Prepare isolated Node.js JS extension project
        extension_id = "linux-native-node"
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
            code, _, _ = fixture.http(v1_url, "POST", "/api/v1/workspaces", {"cwd": str(work_dir)})
            assert code == 401, f"expected 401, got {code}"

            v1_cli_env = {**srv_env, "PATH": f"{v1_dir / 'bin'}:/usr/bin:/bin"}
            v1_session = core_release.cli(v1_dir / "bin", v1_cli_env, v1_url, "login", "SODA_TOKEN", v1_token)
            core_release.state_from_cli(v1_dir / "bin", v1_cli_env, v1_url, v1_session)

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

            # v1 GTK3 settings window & WebKitGTK WebView under Xvfb
            verify_wslg_settings(v1_dir / "bin/soda-desktop-assistant", screen, gui_env)
            verify_wslg_webview(v1_dir / "bin/soda-desktop-webview", screen, v1_url)
            report["checks"]["v1FreshInstall"] = "pass"
            print("ok v1 fresh install (unauth=401, sodactl, PTY, Node ext approved, GTK3 settings + WebKitGTK WebView)", flush=True)
        finally:
            stop_proc(v1_proc)

        until(
            lambda: proc_start_ticks(v1_shell_pid) != v1_shell_start,
            timeout=10.0,
            message=f"v1 PTY pid {v1_shell_pid} still alive after v1 SIGTERM",
        )

        # --- 4. Normal upgrade (v1 -> v2) ---
        v2_proc, v2_url, _ = start_soda_bin(v2_dir / "bin/soda", state_dir, srv_env, expect_token=False)
        try:
            v2_cli_env = {**srv_env, "PATH": f"{v2_dir / 'bin'}:/usr/bin:/bin"}
            v2_state = core_release.state_from_cli(v2_dir / "bin", v2_cli_env, v2_url, v1_session)
            ws_ids = [w["id"] for w in v2_state["snapshot"]["workspaces"]]
            assert ws_id in ws_ids, f"workspace UUID {ws_id} lost across upgrade: {ws_ids}"

            v2_cookie = f"soda_session={v1_session}"
            sock = with_socket(v2_url, v2_cookie)
            try:
                op = Operator(v2_url, v2_cookie, sock)
                until(
                    lambda: (op.extension(extension_id) or {}).get("decision") == "approved"
                    and (op.extension(extension_id) or {}).get("run_id") is not None,
                    timeout=15.0,
                    message="v2 approved extension not running after upgrade",
                )
            finally:
                sock.socket.close()

            assert desktop_cfg.read_bytes() == desktop_cfg_bytes, "desktop.json mutated across upgrade"
            verify_wslg_webview(v2_dir / "bin/soda-desktop-webview", screen, v2_url)
            _, _, _, v2_shell_pid, v2_shell_start = verify_new_pty(v2_url, v2_cookie, work_dir, "v2-pty-ok.txt")
            report["checks"]["v1ToV2Upgrade"] = "pass"
            print("ok v1->v2 normal upgrade (session+workspace+approved ext+desktop.json preserved, v2 WebView+PTY)", flush=True)
        finally:
            stop_proc(v2_proc)

        until(
            lambda: proc_start_ticks(v2_shell_pid) != v2_shell_start,
            timeout=10.0,
            message=f"v2 PTY pid {v2_shell_pid} still alive after v2 SIGTERM",
        )

        # --- 5. Startup failure & state SHA-256 preservation + recovery ---
        before_snap = snapshot_tree_sha256(state_dir)
        assert before_snap, "empty state_dir before failure test"
        blocker = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        blocker.bind(("127.0.0.1", 0))
        blocker.listen(1)
        occupied_port = blocker.getsockname()[1]
        try:
            fail_res = subprocess.run(
                [str(v2_dir / "bin/soda"), "serve", "--state-dir", str(state_dir), "--listen", f"127.0.0.1:{occupied_port}"],
                env=srv_env,
                stdin=subprocess.DEVNULL,
                capture_output=True,
                text=True,
                timeout=15,
            )
            assert fail_res.returncode != 0, "expected non-zero exit on occupied port"
            after_snap = snapshot_tree_sha256(state_dir)
            assert after_snap == before_snap, f"state mutated on startup failure: before={before_snap} after={after_snap}"
            print(f"ok startup failure preserved all state SHA-256 ({len(before_snap)} files)", flush=True)
        finally:
            blocker.close()

        rec_proc, rec_url, _ = start_soda_bin(v2_dir / "bin/soda", state_dir, srv_env, expect_token=False)
        try:
            rec_cli_env = {**srv_env, "PATH": f"{v2_dir / 'bin'}:/usr/bin:/bin"}
            rec_state = core_release.state_from_cli(v2_dir / "bin", rec_cli_env, rec_url, v1_session)
            assert ws_id in [w["id"] for w in rec_state["snapshot"]["workspaces"]]
            rec_cookie = f"soda_session={v1_session}"
            sock = with_socket(rec_url, rec_cookie)
            try:
                op = Operator(rec_url, rec_cookie, sock)
                until(
                    lambda: (op.extension(extension_id) or {}).get("decision") == "approved"
                    and (op.extension(extension_id) or {}).get("run_id") is not None,
                    timeout=15.0,
                    message="recovered extension not running",
                )
            finally:
                sock.socket.close()
            assert desktop_cfg.read_bytes() == desktop_cfg_bytes
            verify_new_pty(rec_url, rec_cookie, work_dir, "rec-pty-ok.txt")
            report["checks"]["failureRecovery"] = "pass"
            print("ok recovery after startup failure (workspace+approved ext+desktop.json+new PTY)", flush=True)
        finally:
            stop_proc(rec_proc)

    # Optional OS speech check if espeak-ng is installed
    speech_bin = prebuilt / "soda-desktop-speech"
    if speech_bin.is_file():
        res = subprocess.run([str(speech_bin), "voices"], capture_output=True, text=True, timeout=10)
        report["checks"]["osSpeechVoices"] = {"rc": res.returncode, "stdout": res.stdout.strip()[:200]}

    out_path = os.environ.get("SODA_NATIVE_RELEASE_REPORT")
    if out_path:
        Path(out_path).write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print("PASS: non-WSL native Linux full release install, upgrade, and recovery E2E", flush=True)


if __name__ == "__main__":
    main()
