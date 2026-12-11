#!/usr/bin/env python3
"""Formal smoke for T11.03.future-schema: fail-closed state schema boundary and recovery."""
import json
import os
import select
import stat
import subprocess
import tempfile
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIN_DIR = Path(os.environ.get("SODA_TEST_FIXED_BIN_DIR") or (ROOT / "target/release"))
SODA = BIN_DIR / "soda"
SODACTL = BIN_DIR / "sodactl"


def run_cli(args, env):
    proc = subprocess.run(
        [str(SODACTL), *args],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=20,
    )
    if proc.returncode != 0:
        raise AssertionError(
            f"sodactl {args} failed ({proc.returncode}): stdout={proc.stdout} stderr={proc.stderr}"
        )
    return proc


def login_session(url, token):
    req = urllib.request.Request(
        f"{url}/api/v1/login",
        data=json.dumps({"token": token}).encode("utf-8"),
        headers={"content-type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=10) as resp:
        assert resp.status == 200
        cookie = (resp.headers.get("Set-Cookie") or "").split(";", 1)[0].strip()
        if "=" in cookie:
            return cookie.split("=", 1)[1]
    raise AssertionError("failed to obtain session cookie")


def start_server(state_dir, env, *, expect_token=True):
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
        if url and (token or not expect_token):
            break
    if not url or (expect_token and not token):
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


def expect_fail_closed(state_dir, env, target_file: Path, payload: bytes, label: str):
    target_file.write_bytes(payload)
    os.chmod(target_file, 0o600)
    proc = subprocess.run(
        [str(SODA), "serve", "--state-dir", str(state_dir), "--listen", "127.0.0.1:0"],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=15,
    )
    assert proc.returncode != 0, (
        f"expected fail-closed non-zero exit for {label}, got exit 0: "
        f"stdout={proc.stdout} stderr={proc.stderr}"
    )
    assert target_file.is_file(), f"{label}: target file disappeared"
    assert target_file.read_bytes() == payload, f"{label}: target file bytes were modified"
    mode = stat.S_IMODE(target_file.stat().st_mode)
    assert mode == 0o600, f"{label}: target file mode changed to {oct(mode)}"


def main():
    assert SODA.is_file() and SODACTL.is_file(), f"missing release binaries in {BIN_DIR}"
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix="soda-schema-smoke-") as td:
        root = Path(td)
        os.chmod(root, 0o700)
        state = root / "state"
        home = root / "home"
        work = root / "work"
        for d in (state, home, work):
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

        # 1. Initial start & create workspace/pane with UUIDs
        proc, url, token = start_server(state, env, expect_token=True)
        try:
            session = login_session(url, token)
            cli_env = {**env, "SODA_SESSION": session}
            created = json.loads(
                run_cli(
                    ["workspace", "create", "--cwd", str(work), "--shell", "/bin/sh", "--url", url],
                    cli_env,
                ).stdout
            )
            ws_id = created["workspace_id"]
            pane_id = created["pane_id"]
        finally:
            stop_server(proc)

        session_file = state / "session.json"
        auth_file = state / "auth.json"
        assert session_file.is_file(), "expected session.json after workspace create"
        assert auth_file.is_file(), "expected auth.json after initial start"
        valid_session_bytes = session_file.read_bytes()
        valid_auth_bytes = auth_file.read_bytes()
        valid_session_obj = json.loads(valid_session_bytes.decode("utf-8"))
        valid_auth_obj = json.loads(valid_auth_bytes.decode("utf-8"))
        assert valid_session_obj.get("schema_version") == 1, f"unexpected session schema: {valid_session_obj}"
        assert valid_auth_obj.get("schema_version") == 1, f"unexpected auth schema: {valid_auth_obj}"

        # 2. AC2: session.json future schema_version=2, unknown field, and corrupt JSON
        future_session = dict(valid_session_obj, schema_version=2)
        expect_fail_closed(
            state,
            env,
            session_file,
            json.dumps(future_session, separators=(",", ":")).encode("utf-8"),
            "session.json schema_version=2",
        )

        unknown_field_session = dict(valid_session_obj, future_unknown_field=True)
        expect_fail_closed(
            state,
            env,
            session_file,
            json.dumps(unknown_field_session, separators=(",", ":")).encode("utf-8"),
            "session.json unknown field",
        )

        expect_fail_closed(
            state,
            env,
            session_file,
            b"{broken-json",
            "session.json corrupt JSON",
        )

        # Restore valid session.json before testing auth.json
        session_file.write_bytes(valid_session_bytes)
        os.chmod(session_file, 0o600)

        # 3. AC3: auth.json future schema_version=2
        future_auth = dict(valid_auth_obj, schema_version=2)
        expect_fail_closed(
            state,
            env,
            auth_file,
            json.dumps(future_auth, separators=(",", ":")).encode("utf-8"),
            "auth.json schema_version=2",
        )

        # 4. AC4: Restore valid schema_version=1 files and verify clean recovery & UUID preservation
        auth_file.write_bytes(valid_auth_bytes)
        os.chmod(auth_file, 0o600)

        proc, url, _ = start_server(state, env, expect_token=False)
        try:
            session = login_session(url, token)
            cli_env = {**env, "SODA_SESSION": session}
            listed = json.loads(run_cli(["workspace", "list", "--url", url], cli_env).stdout)
            workspaces = listed if isinstance(listed, list) else listed.get("workspaces", [])
            matched = [w for w in workspaces if w.get("id") == ws_id or w.get("workspace_id") == ws_id]
            assert len(matched) == 1, f"expected preserved workspace {ws_id}, got: {listed}"
            state_doc = json.loads(run_cli(["state", "--url", url], cli_env).stdout)
            assert ws_id in json.dumps(state_doc) and pane_id in json.dumps(
                state_doc
            ), f"expected preserved workspace {ws_id} and pane {pane_id} in state: {state_doc}"
        finally:
            stop_server(proc)

        print(
            "ok state schema boundary smoke "
            "(session v2/unknown/corrupt fail-closed+preserved, auth v2 fail-closed+preserved, v1 recovery UUID intact)"
        )


if __name__ == "__main__":
    main()
