#!/usr/bin/env python3
"""Formal audit & smoke for T12.01.no-initial-migration: zero Node initial migration or legacy compat paths."""
import json
import os
import select
import stat
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIN_DIR = Path(os.environ.get("SODA_TEST_FIXED_BIN_DIR") or (ROOT / "target/release"))
SODA = BIN_DIR / "soda"
SODACTL = BIN_DIR / "sodactl"


def is_test_rs(path: Path) -> bool:
    parts = set(path.parts)
    name = path.name
    return "tests" in parts or name == "tests.rs" or name.endswith("_tests.rs")


def audit_source_tree():
    # 1. Zero Node initial migration symbols in all non-test Rust source files under crates/
    forbidden_symbols = (
        "migrate_from_node",
        "initial_migration",
        "legacy_state",
        "import_legacy",
    )
    checked_rs = 0
    for rs_file in (ROOT / "crates").rglob("*.rs"):
        if is_test_rs(rs_file):
            continue
        checked_rs += 1
        text = rs_file.read_text(encoding="utf-8", errors="ignore")
        for sym in forbidden_symbols:
            assert sym not in text, f"forbidden Node migration symbol {sym!r} found in {rs_file.relative_to(ROOT)}"
    assert checked_rs > 50, f"unexpectedly small non-test Rust file count: {checked_rs}"

    # 2. Zero serde(alias in domain, persist, and server/auth
    for rel in ("crates/domain/src", "crates/persist/src", "crates/server/src/auth"):
        base = ROOT / rel
        assert base.is_dir(), f"missing expected directory {rel}"
        for rs_file in base.rglob("*.rs"):
            if is_test_rs(rs_file):
                continue
            text = rs_file.read_text(encoding="utf-8", errors="ignore")
            assert "serde(alias" not in text, f"forbidden serde(alias found in {rs_file.relative_to(ROOT)}"

    # 3. User/policy docs must not advertise legacy Node paths or compat commands
    doc_forbidden = (
        "/api/login",
        "/api/session",
        "/api/login-settings",
        "sodactl compat",
        "migrate_from_node",
    )
    for rel in ("docs/migration/policy.md", "docs/sodactl.md", "docs/web.md", "docs/tui.md"):
        doc_path = ROOT / rel
        assert doc_path.is_file(), f"missing doc {rel}"
        text = doc_path.read_text(encoding="utf-8")
        for token in doc_forbidden:
            assert token not in text, f"forbidden legacy reference {token!r} found in {rel}"

    policy_text = (ROOT / "docs/migration/policy.md").read_text(encoding="utf-8")
    assert "引継ぎ" in policy_text or "引き継ぎ" in policy_text or "移行" in policy_text, (
        "docs/migration/policy.md missing no-initial-migration policy statement"
    )
    return checked_rs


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
        raise AssertionError(f"soda serve startup incomplete (url={url}, token={'set' if token else 'missing'})")
    return proc, url, token


def stop_server(proc):
    proc.terminate()
    try:
        proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=5)


def assert_http_404(url: str, path: str, method: str = "GET", body: bytes | None = None):
    req = urllib.request.Request(f"{url}{path}", data=body, method=method)
    if body is not None:
        req.add_header("Content-Type", "application/json")
    try:
        with urllib.request.urlopen(req, timeout=5) as resp:
            raise AssertionError(f"expected HTTP 404 for {method} {path}, got {resp.status}")
    except urllib.error.HTTPError as exc:
        assert exc.code == 404, f"expected HTTP 404 for {method} {path}, got {exc.code}"


def expect_legacy_state_rejected(state_dir: Path, filename: str, payload: bytes, env: dict):
    target = state_dir / filename
    target.write_bytes(payload)
    os.chmod(target, 0o600)
    proc = subprocess.run(
        [str(SODA), "serve", "--state-dir", str(state_dir), "--listen", "127.0.0.1:0"],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=15,
    )
    assert proc.returncode != 0, (
        f"expected fail-closed non-zero exit for unversioned legacy {filename}, got 0: "
        f"stdout={proc.stdout} stderr={proc.stderr}"
    )
    assert target.is_file(), f"legacy {filename} disappeared"
    assert target.read_bytes() == payload, f"legacy {filename} was modified or migrated"
    mode = stat.S_IMODE(target.stat().st_mode)
    assert mode == 0o600, f"legacy {filename} mode changed to {oct(mode)}"


def main():
    assert SODA.is_file() and SODACTL.is_file(), f"missing release binaries in {BIN_DIR}"
    os.umask(0o077)

    # AC1 (static source & docs audit)
    checked_rs = audit_source_tree()

    with tempfile.TemporaryDirectory(prefix="soda-no-migration-") as td:
        root = Path(td)
        os.chmod(root, 0o700)
        home = root / "home"
        state_live = root / "state_live"
        state_legacy_session = root / "state_legacy_session"
        state_legacy_auth = root / "state_legacy_auth"
        for d in (home, state_live, state_legacy_session, state_legacy_auth):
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

        # AC1 (embedded /assets/app.js) & AC2 (legacy HTTP/WS 404)
        proc, url, _ = start_server(state_live, env)
        try:
            with urllib.request.urlopen(f"{url}/assets/app.js", timeout=10) as resp:
                assert resp.status == 200
                app_js = resp.read().decode("utf-8", errors="replace")
            for legacy_path in ('"/api/login"', '"/api/session"', '"/api/login-settings"'):
                assert legacy_path not in app_js, f"legacy path {legacy_path} found in embedded /assets/app.js"

            assert_http_404(url, "/api/login", method="POST", body=b'{"token":"test"}')
            assert_http_404(url, "/api/session", method="GET")
            assert_http_404(url, "/api/login-settings", method="GET")
            assert_http_404(url, "/ws", method="GET")
        finally:
            stop_server(proc)

        # AC2 (legacy CLI compat subcommand rejected with exit 2 / InputError)
        compat = subprocess.run(
            [str(SODACTL), "compat", "frame-inspect", "--hex", ""],
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            timeout=15,
        )
        assert compat.returncode == 2, f"expected exit 2 for sodactl compat, got {compat.returncode}"
        assert compat.stdout == "", f"expected empty stdout for sodactl compat, got {compat.stdout!r}"
        err_obj = json.loads(compat.stderr.strip())
        assert err_obj.get("error", {}).get("name") == "InputError", f"expected InputError, got {err_obj}"

        # AC3 (independent fresh state dirs for unversioned legacy session.json & auth.json)
        expect_legacy_state_rejected(
            state_legacy_session,
            "session.json",
            b'{"workspaces":[{"id":"ws-1","name":"legacy"}]}',
            env,
        )
        expect_legacy_state_rejected(
            state_legacy_auth,
            "auth.json",
            b'{"token":"legacy-secret"}',
            env,
        )

        print(
            f"ok no initial migration audit ({checked_rs} non-test .rs, 4 docs, embedded app.js, "
            "4 legacy routes=404, sodactl compat=2, unversioned session/auth fail-closed+preserved)"
        )


if __name__ == "__main__":
    main()
