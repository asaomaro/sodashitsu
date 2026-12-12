#!/usr/bin/env python3
"""Real Windows 11 native `sodactl.exe` packaged E2E verification (T9.01.windows):
1. Package Windows `sodactl.exe` into `sodashitsu-windows-x86_64-cli-<commit12>.zip` via `scripts/package-windows-cli.py`.
2. Extract into a clean Windows `%TEMP%\\soda-win-cli-*` folder and verify `manifest.json` SHA-256, sizes, and PE `MZ` header.
3. Start isolated `target/release/soda` (umask 077, 0700, SODA_* stripped) and run extracted Windows `sodactl.exe`:
   - `--help` -> exit 0 (non-empty stdout)
   - `session --url <url>` with `SODA_SESSION` unset -> exit 2 (stdout == "", single-line JSON stderr)
   - `session --url http://example.invalid:3000` with valid 43-char `SODA_SESSION` -> exit 2 (non-loopback HTTP refusal)
   - `session --url <url>` with invalid 43-char `SODA_SESSION` -> exit 3 (unauth refusal, single-line JSON stderr)
   - `login --url <url>` with `SODA_TOKEN` -> exit 0, empty stderr, 1-line 43-char session token
   - `session --url <url>` with `SODA_SESSION` -> exit 0, empty stderr, `{"authenticated": true}`
   - `state --url <url>` with `SODA_SESSION` -> exit 0, empty stderr, single-line JSON with `snapshot`
   - `logout --url <url>` with `SODA_SESSION` -> exit 0, empty stderr, `{"authenticated": false}`
   - post-logout `session --url <url>` with same `SODA_SESSION` -> exit 3 (revoked)
"""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import secrets
import select
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def start_soda(soda_bin: Path, state_dir: Path, home_dir: Path):
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith("SODA_") and k not in ("DISPLAY", "WAYLAND_DISPLAY")
    }
    env["HOME"] = str(home_dir)
    for sub, var in (("xdg-cfg", "XDG_CONFIG_HOME"), ("xdg-state", "XDG_STATE_HOME"), ("xdg-data", "XDG_DATA_HOME")):
        p = state_dir.parent / sub
        p.mkdir(mode=0o700, exist_ok=True)
        env[var] = str(p)
    proc = subprocess.Popen(
        [str(soda_bin), "serve", "--state-dir", str(state_dir), "--listen", "127.0.0.1:0"],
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
    while time.monotonic() < deadline and (not url or not token):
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
    if not url or not token:
        proc.kill()
        raise AssertionError(f"soda startup timeout: out={out_buf} err={err_buf}")
    return proc, url, token


def stop_soda(proc: subprocess.Popen):
    if proc.poll() is None:
        proc.send_signal(signal.SIGTERM)
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)


def run_win_sodactl(exe_wsl: Path, args: list[str], secret_env: dict[str, str] | None = None):
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith("SODA_") and k != "WSLENV"
    }
    if secret_env:
        wslenv_keys = []
        for k, v in secret_env.items():
            env[k] = v
            wslenv_keys.append(f"{k}/w")
        env["WSLENV"] = ":".join(wslenv_keys)
    return subprocess.run(
        [str(exe_wsl), *args],
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=20,
    )


def assert_single_line_json(raw: str, label: str) -> dict:
    lines = [l for l in raw.splitlines() if l.strip()]
    assert len(lines) == 1, f"{label}: expected single-line JSON, got {raw!r}"
    obj = json.loads(lines[0])
    assert isinstance(obj, dict), f"{label}: expected JSON object, got {obj!r}"
    return obj


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser()
    parser.add_argument("--prebuilt-exe", type=Path, default=None)
    args = parser.parse_args()

    soda_bin = (ROOT / "target/release/soda").resolve(strict=True)

    # Resolve Windows %TEMP% via cmd.exe / wslpath
    win_temp = subprocess.check_output(
        ["cmd.exe", "/c", "echo %TEMP%"],
        stdin=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        text=True,
        timeout=10,
    ).strip()
    win_temp_wsl = Path(
        subprocess.check_output(["wslpath", "-u", win_temp], text=True, timeout=10).strip()
    )
    assert win_temp_wsl.is_dir(), f"Windows TEMP not accessible: {win_temp_wsl}"
    prebuilt_exe = (args.prebuilt_exe or (win_temp_wsl / "soda-win-target/release/sodactl.exe")).resolve(strict=True)
    win_extract_dir = win_temp_wsl / f"soda-win-cli-{secrets.token_hex(6)}"
    win_extract_dir.mkdir(mode=0o700)

    soda_proc = None
    try:
        with tempfile.TemporaryDirectory(prefix="soda-win-cli-host-") as tmp:
            root = Path(tmp)
            os.chmod(root, 0o700)
            pkg_out = root / "pkg"
            pkg_out.mkdir(mode=0o700)
            state_dir = root / "state"
            home_dir = root / "home"
            state_dir.mkdir(mode=0o700)
            home_dir.mkdir(mode=0o700)

            # 1. Build Windows CLI .zip archive
            pkg_res = subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "scripts/package-windows-cli.py"),
                    str(pkg_out),
                    "--prebuilt-exe",
                    str(prebuilt_exe),
                ],
                cwd=ROOT,
                stdin=subprocess.DEVNULL,
                capture_output=True,
                text=True,
                timeout=30,
            )
            assert pkg_res.returncode == 0, f"package-windows-cli.py failed: {pkg_res.stderr}"
            archive = Path(pkg_res.stdout.strip().splitlines()[-1])
            assert archive.is_file() and archive.suffix == ".zip"

            # 2. Extract into Windows %TEMP% and verify manifest.json SHA-256, bytes, and PE MZ header
            with zipfile.ZipFile(archive, "r") as zf:
                names = zf.namelist()
                assert names, "empty zip"
                pkg_root = names[0].split("/", 1)[0]
                zf.extractall(win_extract_dir)

            release_dir = win_extract_dir / pkg_root
            manifest = json.loads((release_dir / "manifest.json").read_bytes())
            assert manifest["target"] == "x86_64-pc-windows-msvc" and manifest["profile"] == "release", manifest
            assert set(manifest["files"].keys()) == {"bin/sodactl.exe", "INSTALL.md"}, manifest["files"]
            for rel, rec in manifest["files"].items():
                data = (release_dir / rel).read_bytes()
                assert rec == {"bytes": len(data), "sha256": sha256(data).hexdigest()}, (rel, rec)
            exe_wsl = release_dir / "bin/sodactl.exe"
            assert exe_wsl.read_bytes()[:2] == b"MZ", "missing PE MZ header"
            print(f"ok Windows CLI zip verified ({archive.name}, exe_sha256={manifest['files']['bin/sodactl.exe']['sha256'][:16]}...)", flush=True)

            # 3. Start isolated soda and exercise extracted Windows sodactl.exe
            soda_proc, url, token = start_soda(soda_bin, state_dir, home_dir)

            # --help -> exit 0
            r_help = run_win_sodactl(exe_wsl, ["--help"])
            assert r_help.returncode == 0 and r_help.stdout.strip(), (r_help.returncode, r_help.stdout, r_help.stderr)

            # SODA_SESSION unset -> exit 2, stdout empty, single-line JSON stderr
            r_unset = run_win_sodactl(exe_wsl, ["session", "--url", url])
            assert r_unset.returncode == 2 and r_unset.stdout == "", (r_unset.returncode, r_unset.stdout, r_unset.stderr)
            assert_single_line_json(r_unset.stderr, "unset session stderr")

            # Non-loopback HTTP URL + syntactically valid 43-char SODA_SESSION -> exit 2
            bogus_43 = "A" * 43
            r_nonloop = run_win_sodactl(exe_wsl, ["session", "--url", "http://example.invalid:3000"], {"SODA_SESSION": bogus_43})
            assert r_nonloop.returncode == 2 and r_nonloop.stdout == "", (r_nonloop.returncode, r_nonloop.stdout, r_nonloop.stderr)
            err_nonloop = assert_single_line_json(r_nonloop.stderr, "non-loopback stderr")
            err_text = json.dumps(err_nonloop).lower()
            assert any(w in err_text for w in ("https", "loopback", "url")), err_nonloop

            # Invalid 43-char SODA_SESSION -> exit 3 (AuthenticationError)
            r_unauth = run_win_sodactl(exe_wsl, ["session", "--url", url], {"SODA_SESSION": bogus_43})
            assert r_unauth.returncode == 3 and r_unauth.stdout == "", (r_unauth.returncode, r_unauth.stdout, r_unauth.stderr)
            assert_single_line_json(r_unauth.stderr, "unauth stderr")

            # login -> exit 0, empty stderr, 1-line 43-char session token
            r_login = run_win_sodactl(exe_wsl, ["login", "--url", url], {"SODA_TOKEN": token})
            assert r_login.returncode == 0 and r_login.stderr == "", (r_login.returncode, r_login.stdout, r_login.stderr)
            session = r_login.stdout.strip()
            assert len(session) == 43 and "\n" not in session, repr(session)

            # session -> exit 0, empty stderr, {"authenticated": true}
            r_sess = run_win_sodactl(exe_wsl, ["session", "--url", url], {"SODA_SESSION": session})
            assert r_sess.returncode == 0 and r_sess.stderr == "", (r_sess.returncode, r_sess.stdout, r_sess.stderr)
            assert assert_single_line_json(r_sess.stdout, "session stdout") == {"authenticated": True}

            # state -> exit 0, empty stderr, single-line JSON with snapshot
            r_state = run_win_sodactl(exe_wsl, ["state", "--url", url], {"SODA_SESSION": session})
            assert r_state.returncode == 0 and r_state.stderr == "", (r_state.returncode, r_state.stdout, r_state.stderr)
            state_obj = assert_single_line_json(r_state.stdout, "state stdout")
            assert "snapshot" in state_obj, state_obj

            # logout -> exit 0, empty stderr, {"authenticated": false}
            r_logout = run_win_sodactl(exe_wsl, ["logout", "--url", url], {"SODA_SESSION": session})
            assert r_logout.returncode == 0 and r_logout.stderr == "", (r_logout.returncode, r_logout.stdout, r_logout.stderr)
            assert assert_single_line_json(r_logout.stdout, "logout stdout") == {"authenticated": False}

            # post-logout session -> exit 3 (revoked)
            r_revoked = run_win_sodactl(exe_wsl, ["session", "--url", url], {"SODA_SESSION": session})
            assert r_revoked.returncode == 3 and r_revoked.stdout == "", (r_revoked.returncode, r_revoked.stdout, r_revoked.stderr)
            assert_single_line_json(r_revoked.stderr, "revoked stderr")

    finally:
        if soda_proc is not None:
            stop_soda(soda_proc)
        shutil.rmtree(win_extract_dir, ignore_errors=True)

    print("PASS: Windows 11 native sodactl.exe packaged launch, auth, state, and logout revocation E2E", flush=True)


if __name__ == "__main__":
    main()
