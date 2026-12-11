#!/usr/bin/env python3
"""Formal smoke for T9.01.command-contract: sodactl exit codes, JSON 1-line, auth & command contracts."""
import json
import os
import select
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIN_DIR = Path(os.environ.get("SODA_TEST_FIXED_BIN_DIR") or (ROOT / "target/release"))
SODA = BIN_DIR / "soda"
SODACTL = BIN_DIR / "sodactl"


def run_cli(args, env):
    return subprocess.run(
        [str(SODACTL), *args],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=20,
    )


def parse_single_line_json(text: str, label: str):
    lines = [line for line in text.splitlines() if line != ""]
    assert len(lines) == 1, f"{label}: expected 1 JSON line, got {len(lines)} lines: {text!r}"
    return json.loads(lines[0])


def assert_failure_contract(args, env, expected_exit: int, label: str):
    proc = run_cli(args, env)
    assert proc.returncode == expected_exit, (
        f"{label}: expected exit {expected_exit}, got {proc.returncode}: "
        f"stdout={proc.stdout!r} stderr={proc.stderr!r}"
    )
    assert proc.stdout == "", f"{label}: expected empty stdout on failure, got {proc.stdout!r}"
    err_obj = parse_single_line_json(proc.stderr, f"{label} stderr")
    assert isinstance(err_obj, dict) and err_obj, f"{label}: expected non-empty JSON object on stderr: {err_obj}"
    return err_obj


def assert_success_json(args, env, label: str):
    proc = run_cli(args, env)
    assert proc.returncode == 0, (
        f"{label}: expected exit 0, got {proc.returncode}: "
        f"stdout={proc.stdout!r} stderr={proc.stderr!r}"
    )
    return parse_single_line_json(proc.stdout, f"{label} stdout")


def start_server(state_dir, env):
    proc = subprocess.Popen(
        [str(SODA), "serve", "--state-dir", str(state_dir), "--listen", "127.0.0.1:0"],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    url = None
    token = None
    deadline = time.monotonic() + 20.0
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            out, err = proc.communicate(timeout=5)
            raise AssertionError(
                f"soda serve exited early ({proc.returncode}): stdout={out} stderr={err}"
            )
        ready, _, _ = select.select([proc.stdout, proc.stderr], [], [], 0.2)
        for stream in ready:
            line = stream.readline()
            if not line:
                continue
            stripped = line.strip()
            if stripped.startswith("{") and stripped.endswith("}"):
                try:
                    obj = json.loads(stripped)
                    if obj.get("url"):
                        url = obj["url"]
                    if obj.get("token"):
                        token = obj["token"]
                except json.JSONDecodeError:
                    pass
        if url and token:
            break
    if not url or not token:
        stop_server(proc)
        raise AssertionError(
            f"soda serve startup incomplete (url={url}, token={'set' if token else 'missing'})"
        )
    return proc, url, token


def stop_server(proc):
    proc.terminate()
    try:
        proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=5)


def main():
    assert SODA.is_file() and SODACTL.is_file(), f"missing release binaries in {BIN_DIR}"
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix="soda-cli-contract-") as td:
        root = Path(td)
        os.chmod(root, 0o700)
        state = root / "state"
        home = root / "home"
        for d in (state, home):
            d.mkdir(mode=0o700)

        env = {k: v for k, v in os.environ.items() if not k.startswith("SODA_")}
        env.update(
            {
                "HOME": str(home),
                "XDG_CONFIG_HOME": str(home / ".config"),
                "XDG_DATA_HOME": str(home / ".local/share"),
                "XDG_CACHE_HOME": str(home / ".cache"),
                "LANG": "C.UTF-8",
            }
        )

        # Offline contracts: unknown subcommand (exit 2), non-loopback HTTP URL (exit 2), debug frame-inspect (exit 0)
        assert_failure_contract(["no-such-subcommand"], env, 2, "unknown subcommand")
        non_loopback_err = assert_failure_contract(
            ["state", "--url", "http://example.invalid:3000"],
            {**env, "SODA_SESSION": "A" * 43},
            2,
            "non-loopback HTTP URL",
        )
        non_loopback_msg = json.dumps(non_loopback_err).lower()
        assert "https" in non_loopback_msg or "loopback" in non_loopback_msg or "url" in non_loopback_msg, (
            f"expected URL/loopback rejection message, got: {non_loopback_err}"
        )
        debug_out = assert_success_json(
            ["debug", "frame-inspect", "--hex", "5344010311111111111111111111111111111111"],
            env,
            "debug frame-inspect",
        )
        assert debug_out.get("type") == 3, f"unexpected debug frame-inspect output: {debug_out}"

        proc, url, token = start_server(state, env)
        try:
            # Auth failure contracts (exit 3) using syntactically valid 43-char base64url secrets
            wrong_token = "A" * 43 if token != "A" * 43 else "B" * 43
            assert_failure_contract(
                ["login", "--url", url],
                {**env, "SODA_TOKEN": wrong_token},
                3,
                "login wrong token",
            )

            bad_session_env = {**env, "SODA_SESSION": "A" * 43}
            mgmt_commands = [
                ("state", ["state", "--url", url]),
                ("workspace list", ["workspace", "list", "--url", url]),
                ("workspace organize list", ["workspace", "organize", "list", "--url", url]),
                ("ext list", ["ext", "list", "--url", url]),
                ("machine list", ["machine", "list", "--url", url]),
                ("agent list", ["agent", "list", "--url", url]),
                ("agent integrations --json", ["agent", "integrations", "--json", "--url", url]),
                ("graph show --json", ["graph", "show", "--json", "--url", url]),
            ]
            for label, cmd in mgmt_commands:
                assert_failure_contract(cmd, bad_session_env, 3, f"unauth {label}")

            # Login success contract (exit 0 + 1-line 43-char session secret on stdout)
            login_proc = run_cli(["login", "--url", url], {**env, "SODA_TOKEN": token})
            assert login_proc.returncode == 0, (
                f"login failed ({login_proc.returncode}): stdout={login_proc.stdout!r} stderr={login_proc.stderr!r}"
            )
            login_lines = [line for line in login_proc.stdout.splitlines() if line != ""]
            assert len(login_lines) == 1 and len(login_lines[0]) == 43, (
                f"expected 43-char session secret on 1 line, got: {login_proc.stdout!r}"
            )
            session = login_lines[0]
            authed_env = {**env, "SODA_SESSION": session}

            # Session check + all 8 management commands (exit 0 + single-line JSON)
            session_out = assert_success_json(["session", "--url", url], authed_env, "session")
            assert isinstance(session_out, dict), f"unexpected session output: {session_out}"

            for label, cmd in mgmt_commands:
                out = assert_success_json(cmd, authed_env, f"authed {label}")
                assert isinstance(out, (dict, list)), f"unexpected JSON payload for {label}: {out}"

            # Logout + post-logout revocation contract (exit 0 then exit 3)
            logout_out = assert_success_json(["logout", "--url", url], authed_env, "logout")
            assert isinstance(logout_out, dict), f"unexpected logout output: {logout_out}"
            assert_failure_contract(["session", "--url", url], authed_env, 3, "session after logout")
        finally:
            stop_server(proc)

        print(
            "ok sodactl command contract smoke "
            "(exit 2 input/non-loopback, exit 3 auth/logout-revocation, exit 0 single-line JSON across login/session/8 mgmt/logout/debug)"
        )


if __name__ == "__main__":
    main()
