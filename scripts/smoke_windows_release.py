#!/usr/bin/env python3
"""Real Windows 11 release install, per-feature usage, normal upgrade (v1->v2), and failure recovery smoke (T11.01.windows / T11.03.windows)."""

import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

from smoke_windows_cli import assert_single_line_json, run_win_sodactl, start_soda, stop_soda
from smoke_windows_desktop_webview import (
    close_win_window,
    http_json,
    launch_webview,
    pick_free_port,
    run_cmd_echo,
    sha256_file,
    wait_for_win_window,
    wslpath,
)
from smoke_windows_screenshot import parse_png_ihdr, run_ps_case


def verify_and_extract(zip_path: Path, dest_dir: Path) -> dict:
    """Verify manifest.json SHA-256, byte sizes, and PE MZ headers before extracting into dest_dir."""
    with zipfile.ZipFile(zip_path, "r") as zf:
        names = zf.namelist()
        manifest_entries = [n for n in names if n.endswith("/manifest.json")]
        if len(manifest_entries) != 1:
            raise ValueError(f"expected exactly 1 manifest.json in {zip_path}, found {manifest_entries}")
        prefix = manifest_entries[0][: -len("manifest.json")]
        manifest = json.loads(zf.read(manifest_entries[0]).decode("utf-8"))
        files_spec = manifest.get("files")
        if not isinstance(files_spec, dict) or not files_spec:
            raise ValueError("manifest.json missing files table")

        staged: list[tuple[str, bytes]] = []
        for rel, spec in files_spec.items():
            member = prefix + rel
            if member not in names:
                raise ValueError(f"missing member in archive: {member}")
            data = zf.read(member)
            if len(data) != spec["bytes"]:
                raise ValueError(f"byte length mismatch for {rel}: got {len(data)}, expected {spec['bytes']}")
            digest = sha256(data).hexdigest()
            if digest != spec["sha256"]:
                raise ValueError(f"SHA-256 mismatch for {rel}: got {digest}, expected {spec['sha256']}")
            if rel.endswith(".exe") and (len(data) < 2 or data[:2] != b"MZ"):
                raise ValueError(f"invalid PE header for {rel}")
            staged.append((rel, data))

    if dest_dir.exists():
        shutil.rmtree(dest_dir)
    dest_dir.mkdir(parents=True, exist_ok=True)
    for rel, data in staged:
        out = dest_dir / rel
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(data)
    (dest_dir / "manifest.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return manifest


def snapshot_tree_sha256(root: Path) -> dict[str, str]:
    out: dict[str, str] = {}
    for p in sorted(root.rglob("*")):
        if p.is_file():
            out[str(p.relative_to(root))] = sha256_file(p)
    return out


def tamper_archive(src_zip: Path, dst_zip: Path, target_suffix: str) -> None:
    with zipfile.ZipFile(src_zip, "r") as zin, zipfile.ZipFile(dst_zip, "w", compression=zipfile.ZIP_DEFLATED) as zout:
        tampered = False
        for item in zin.infolist():
            data = zin.read(item.filename)
            if item.filename.endswith(target_suffix) and len(data) > 64:
                mutable = bytearray(data)
                mutable[-1] ^= 0xFF
                data = bytes(mutable)
                tampered = True
            zout.writestr(item, data)
        assert tampered, f"failed to tamper {target_suffix} in {src_zip}"


def verify_webview_launch_and_close(webview_exe: Path, url: str, win_userdata_win: str) -> int:
    help_r = subprocess.run(
        [str(webview_exe), "--help"], stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=15
    )
    assert help_r.returncode == 0 and "Usage: soda-desktop-webview" in help_r.stdout, help_r
    cdp_port = pick_free_port()
    proc = launch_webview(webview_exe, ["--url", url], win_userdata_win, cdp_port)
    try:
        win_pid = wait_for_win_window("操舵室 WebView")
        close_win_window(win_pid)
        rc = proc.wait(timeout=20)
        assert rc == 0, f"webview did not exit with 0: rc={rc}"
        return rc
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait(timeout=5)


def verify_screenshot_capture(shot_exe: Path, out_png_wsl: Path) -> dict:
    help_r = subprocess.run(
        [str(shot_exe), "--help"], stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=15
    )
    assert help_r.returncode == 0 and "Usage: soda-desktop-screenshot" in help_r.stdout, help_r
    exe_win = wslpath(str(shot_exe), to_windows=True)
    out_win = wslpath(str(out_png_wsl), to_windows=True)
    res = run_ps_case(exe_win, "capture-save", out_win)
    assert res["exitCode"] == 0, res
    assert res["affinityOk"] is True and res["affinity"] == 0x11, res
    assert "取得完了" in res["afterCaptureStatus"] and "一度だけ取得" in res["afterSecondCaptureStatus"], res
    assert "保存完了" in res["afterSaveStatus"], res
    w, h, n = parse_png_ihdr(out_png_wsl)
    assert 0 < w <= 8192 and 0 < h <= 8192 and 0 < n <= 8 * 1024 * 1024, (w, h, n)
    return {"width": w, "height": h, "bytes": n, "exitCode": res["exitCode"]}


def main() -> int:
    os.umask(0o077)
    parser = argparse.ArgumentParser()
    parser.add_argument("--soda", default=str(REPO_ROOT / "target" / "release" / "soda"))
    parser.add_argument("--prebuilt-dir", default=None)
    args = parser.parse_args()

    win_temp = run_cmd_echo("TEMP")
    win_temp_wsl = Path(wslpath(win_temp, to_windows=False))
    prebuilt_dir = (
        Path(args.prebuilt_dir) if args.prebuilt_dir else (win_temp_wsl / "soda-win-target" / "release")
    )
    soda_bin = Path(args.soda).resolve(strict=True)

    run_root_win_wsl = win_temp_wsl / f"soda-win-rel-smoke-{os.getpid()}-{int(time.time())}"
    run_root_win_wsl.mkdir(parents=True, exist_ok=True)
    win_userdata_wsl = run_root_win_wsl / "wv2-userdata"
    win_userdata_wsl.mkdir(parents=True, exist_ok=True)
    win_userdata_win = wslpath(str(win_userdata_wsl), to_windows=True)

    soda_proc = None
    try:
        with tempfile.TemporaryDirectory(prefix="soda-win-rel-linux-") as tmp_linux:
            linux_root = Path(tmp_linux)
            os.chmod(linux_root, 0o700)
            archive_dir = linux_root / "archives"
            state_dir = linux_root / "state"
            home_dir = linux_root / "home"
            work_dir = linux_root / "work"
            for d in (archive_dir, state_dir, home_dir, work_dir):
                d.mkdir(mode=0o700)

            # 1. Package v1 (HEAD~1) and v2 (HEAD), plus verify overwrite refusal
            pkg_script = REPO_ROOT / "scripts" / "package-windows.py"
            v1_zip = Path(
                subprocess.check_output(
                    [sys.executable, str(pkg_script), str(archive_dir), "--revision", "HEAD~1", "--prebuilt-dir", str(prebuilt_dir)],
                    text=True,
                ).strip()
            )
            v2_zip = Path(
                subprocess.check_output(
                    [sys.executable, str(pkg_script), str(archive_dir), "--revision", "HEAD", "--prebuilt-dir", str(prebuilt_dir)],
                    text=True,
                ).strip()
            )
            dup = subprocess.run(
                [sys.executable, str(pkg_script), str(archive_dir), "--revision", "HEAD", "--prebuilt-dir", str(prebuilt_dir)],
                capture_output=True,
                text=True,
            )
            assert dup.returncode != 0, "package-windows.py must refuse overwriting an existing archive"

            # 2. Fresh install v1 into current/
            current_dir = run_root_win_wsl / "current"
            v1_manifest = verify_and_extract(v1_zip, current_dir)

            soda_proc, url, token = start_soda(soda_bin, state_dir, home_dir)
            sodactl_exe = current_dir / "bin" / "sodactl.exe"
            webview_exe = current_dir / "bin" / "soda-desktop-webview.exe"
            shot_exe = current_dir / "bin" / "soda-desktop-screenshot.exe"

            # v1 sodactl.exe: unauth 3 -> login -> session -> state -> workspace create
            r_unauth = run_win_sodactl(sodactl_exe, ["session", "--url", url], {"SODA_SESSION": "A" * 43})
            assert r_unauth.returncode == 3, r_unauth

            r_login = run_win_sodactl(sodactl_exe, ["login", "--url", url], {"SODA_TOKEN": token})
            assert r_login.returncode == 0 and not r_login.stderr.strip(), r_login
            session = r_login.stdout.strip()
            assert len(session) == 43, session

            r_sess = run_win_sodactl(sodactl_exe, ["session", "--url", url], {"SODA_SESSION": session})
            assert r_sess.returncode == 0 and assert_single_line_json(r_sess.stdout, "v1 session")["authenticated"] is True

            r_ws = run_win_sodactl(
                sodactl_exe,
                ["workspace", "create", "--cwd", str(work_dir), "--shell", "/bin/bash", "--url", url],
                {"SODA_SESSION": session},
            )
            assert r_ws.returncode == 0, r_ws
            ws_obj = assert_single_line_json(r_ws.stdout, "v1 workspace create")
            ws_id = ws_obj["workspace_id"]
            pane_id = ws_obj["pane_id"]
            code_st, st_body, _ = http_json(f"{url}/api/v1/panes/{pane_id}/status", headers={"Cookie": f"soda_rust_session={session}"})
            assert code_st == 200 and st_body.get("run_id"), st_body
            pty_run_id = st_body["run_id"]

            # v1 webview + screenshot on real Windows 11
            v1_wv_rc = verify_webview_launch_and_close(webview_exe, url, win_userdata_win)
            code_st2, st_body2, _ = http_json(f"{url}/api/v1/panes/{pane_id}/status", headers={"Cookie": f"soda_rust_session={session}"})
            assert code_st2 == 200 and st_body2.get("run_id") == pty_run_id, st_body2
            v1_shot = verify_screenshot_capture(shot_exe, run_root_win_wsl / "v1-capture.png")

            # 3. Normal upgrade v1 -> v2 (stage + verify + backup + swap)
            stage_v2 = run_root_win_wsl / "stage-v2"
            backup_v1 = run_root_win_wsl / "backup-v1"
            v2_manifest = verify_and_extract(v2_zip, stage_v2)
            assert v2_manifest["sourceCommit"] != v1_manifest["sourceCommit"]
            current_dir.rename(backup_v1)
            stage_v2.rename(current_dir)

            # Verify v2 binaries work and preserve existing session, workspace UUID, and live PTY run_id
            r_state_v2 = run_win_sodactl(sodactl_exe, ["state", "--url", url], {"SODA_SESSION": session})
            assert r_state_v2.returncode == 0, r_state_v2
            state_v2 = assert_single_line_json(r_state_v2.stdout, "v2 state")
            ws_ids = [w["id"] for w in state_v2["snapshot"]["workspaces"]]
            assert ws_id in ws_ids, f"workspace {ws_id} lost after upgrade: {ws_ids}"

            v2_wv_rc = verify_webview_launch_and_close(webview_exe, url, win_userdata_win)
            code_st3, st_body3, _ = http_json(f"{url}/api/v1/panes/{pane_id}/status", headers={"Cookie": f"soda_rust_session={session}"})
            assert code_st3 == 200 and st_body3.get("run_id") == pty_run_id, st_body3
            v2_shot = verify_screenshot_capture(shot_exe, run_root_win_wsl / "v2-capture.png")

            # 4. Tampered upgrade archive rejection + existing install & server state preservation + recovery
            bins_before = snapshot_tree_sha256(current_dir / "bin")
            state_before = snapshot_tree_sha256(state_dir)

            bad_zip = archive_dir / "tampered-upgrade.zip"
            tamper_archive(v2_zip, bad_zip, "/bin/sodactl.exe")
            stage_bad = run_root_win_wsl / "stage-bad"
            tamper_rejected = False
            tamper_error = ""
            try:
                verify_and_extract(bad_zip, stage_bad)
            except ValueError as exc:
                tamper_rejected = True
                tamper_error = str(exc)
            assert tamper_rejected and "SHA-256 mismatch" in tamper_error, tamper_error
            assert not stage_bad.exists(), "failed staging directory must not remain"

            bins_after = snapshot_tree_sha256(current_dir / "bin")
            state_after = snapshot_tree_sha256(state_dir)
            assert bins_after == bins_before, "existing installed binaries were modified after failed upgrade"
            assert state_after == state_before, "server state files were modified after failed upgrade"

            # Verify continued operation & logout revocation on preserved v2 install
            r_state_after = run_win_sodactl(sodactl_exe, ["state", "--url", url], {"SODA_SESSION": session})
            assert r_state_after.returncode == 0, r_state_after
            assert ws_id in [w["id"] for w in assert_single_line_json(r_state_after.stdout, "post-recovery state")["snapshot"]["workspaces"]]

            r_logout = run_win_sodactl(sodactl_exe, ["logout", "--url", url], {"SODA_SESSION": session})
            assert r_logout.returncode == 0 and assert_single_line_json(r_logout.stdout, "logout")["authenticated"] is False
            r_post_logout = run_win_sodactl(sodactl_exe, ["session", "--url", url], {"SODA_SESSION": session})
            assert r_post_logout.returncode == 3, r_post_logout

            summary = {
                "status": "PASS",
                "v1Commit": v1_manifest["sourceCommit"][:12],
                "v2Commit": v2_manifest["sourceCommit"][:12],
                "overwriteRefused": True,
                "v1Install": {
                    "workspaceId": ws_id,
                    "ptyRunId": pty_run_id,
                    "webviewExit": v1_wv_rc,
                    "screenshot": v1_shot,
                },
                "v2Upgrade": {
                    "workspacePreserved": True,
                    "ptyRunContinued": True,
                    "webviewExit": v2_wv_rc,
                    "screenshot": v2_shot,
                },
                "tamperedUpgradeRecovery": {
                    "rejected": tamper_rejected,
                    "error": tamper_error,
                    "installedBinariesUnchanged": True,
                    "serverStateUnchanged": True,
                    "logoutRevokedExit": r_post_logout.returncode,
                },
            }
            print(json.dumps(summary, ensure_ascii=False, indent=2))
            return 0
    finally:
        if soda_proc is not None:
            stop_soda(soda_proc)
        shutil.rmtree(run_root_win_wsl, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
