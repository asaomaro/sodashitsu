#!/usr/bin/env python3
"""Real Windows 11 CLI & TUI management operations, permission isolation, and session revocation smoke (T9.04.windows).

Verifies on real Windows 11 (`sodactl.exe` + `soda-tui.exe`):
1. Permission isolation & input boundaries (AC1):
   - Unknown subcommand -> exit 2 (empty stdout, single-line JSON stderr)
   - Unset SODA_SESSION (`state`, `workspace list`) -> exit 2 (empty stdout, single-line JSON stderr)
   - Non-loopback HTTP (`state --url http://example.invalid:3000`) -> exit 2
   - Invalid 43-char SODA_SESSION across 9 management commands -> exit 3 (empty stdout, single-line JSON stderr)
2. Authenticated management operations & TUI cooperation (AC2):
   - `login` -> 43-char session (exit 0)
   - 8 read management commands (exit 0, single-line JSON)
   - `workspace create` + `graph show --json` & `/api/v1/panes/<id>/status` run_id verification
   - UTF-8 `workspace organize` full CRUD (`group-create`, `group-rename`, `set-membership`,
     `collapse-group`, `expand-group`, `list`, `group-delete --confirm`)
   - `soda-tui.exe` attach -> initial paint -> `Ctrl+B q` clean detach (exit 0) -> same `run_id` preserved
3. Clean termination & session revocation (AC3):
   - `logout` -> exit 0, single-line JSON
   - Post-logout `session`, `workspace list`, `ext list`, `machine list` -> all exit 3
"""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

from smoke_windows_cli import assert_single_line_json, run_win_sodactl, start_soda, stop_soda
from smoke_windows_desktop_webview import http_json, run_cmd_echo, sha256_file, wslpath
from smoke_windows_tui import wait_for_condition, win_env


def assert_win_failure(exe_wsl: Path, args: list[str], secret_env: dict[str, str] | None, expected_rc: int, label: str):
    r = run_win_sodactl(exe_wsl, args, secret_env)
    assert r.returncode == expected_rc, (
        f"{label}: expected exit {expected_rc}, got {r.returncode}; stdout={r.stdout!r} stderr={r.stderr!r}"
    )
    assert r.stdout == "", f"{label}: expected empty stdout on failure, got {r.stdout!r}"
    err_obj = assert_single_line_json(r.stderr, f"{label} stderr")
    assert isinstance(err_obj, dict) and err_obj, f"{label}: expected non-empty JSON error object, got {err_obj!r}"
    return err_obj


def assert_win_success(exe_wsl: Path, args: list[str], secret_env: dict[str, str] | None, label: str):
    r = run_win_sodactl(exe_wsl, args, secret_env)
    assert r.returncode == 0, (
        f"{label}: expected exit 0, got {r.returncode}; stdout={r.stdout!r} stderr={r.stderr!r}"
    )
    return assert_single_line_json(r.stdout, f"{label} stdout")


def find_pane_in_graph(graph_obj: dict, pane_id: str) -> dict | None:
    for ws in graph_obj.get("workspaces", []):
        for tab in ws.get("tabs", []):
            for pane in tab.get("panes", []):
                if pane.get("pane_id") == pane_id or pane.get("id") == pane_id:
                    return pane
    return None


def main() -> None:
    parser = argparse.ArgumentParser(description="Real Windows 11 CLI & TUI management smoke test (T9.04.windows)")
    parser.add_argument("--soda", default=str(REPO_ROOT / "target" / "release" / "soda"))
    parser.add_argument("--sodactl-exe", default="", help="Path to Windows sodactl.exe (WSL path)")
    parser.add_argument("--tui-exe", default="", help="Path to Windows soda-tui.exe (WSL path)")
    args = parser.parse_args()

    os.umask(0o077)
    win_temp_win = run_cmd_echo("TEMP")
    win_temp_wsl = Path(wslpath(win_temp_win, to_windows=False))
    release_dir = win_temp_wsl / "soda-win-target" / "release"

    sodactl_exe = (Path(args.sodactl_exe) if args.sodactl_exe else (release_dir / "sodactl.exe")).resolve(strict=True)
    tui_exe = (Path(args.tui_exe) if args.tui_exe else (release_dir / "soda-tui.exe")).resolve(strict=True)

    for exe in (sodactl_exe, tui_exe):
        hdr = exe.read_bytes()[:2]
        assert hdr == b"MZ", f"expected PE MZ header for {exe}, got {hdr!r}"
    sodactl_sha = sha256_file(sodactl_exe)
    tui_sha = sha256_file(tui_exe)

    soda_bin = Path(args.soda).resolve(strict=True)

    soda_proc = None
    tui_proc = None
    try:
        with tempfile.TemporaryDirectory(prefix="soda-win-mgmt-smoke-") as tmp:
            root = Path(tmp)
            os.chmod(root, 0o700)
            state_dir = root / "state"
            home_dir = root / "home"
            work_dir = root / "work"
            for d in (state_dir, home_dir, work_dir):
                d.mkdir(mode=0o700)

            soda_proc, url, token = start_soda(soda_bin, state_dir, home_dir)

            # 1. Permission isolation & input boundaries (AC1)
            assert_win_failure(sodactl_exe, ["no-such-subcommand"], None, 2, "unknown subcommand")
            assert_win_failure(sodactl_exe, ["state", "--url", url], None, 2, "unset session state")
            assert_win_failure(sodactl_exe, ["workspace", "list", "--url", url], None, 2, "unset session workspace list")
            assert_win_failure(
                sodactl_exe,
                ["state", "--url", "http://example.invalid:3000"],
                {"SODA_SESSION": "A" * 43},
                2,
                "non-loopback HTTP",
            )

            bad_sess = {"SODA_SESSION": "A" * 43}
            unauth_commands = [
                ("state", ["state", "--url", url]),
                ("workspace list", ["workspace", "list", "--url", url]),
                ("workspace organize list", ["workspace", "organize", "list", "--url", url]),
                ("workspace organize group-create", ["workspace", "organize", "group-create", "--label", "x", "--url", url]),
                ("ext list", ["ext", "list", "--url", url]),
                ("machine list", ["machine", "list", "--url", url]),
                ("agent list", ["agent", "list", "--url", url]),
                ("agent integrations --json", ["agent", "integrations", "--json", "--url", url]),
                ("graph show --json", ["graph", "show", "--json", "--url", url]),
            ]
            for label, cmd in unauth_commands:
                assert_win_failure(sodactl_exe, cmd, bad_sess, 3, f"unauth {label}")

            # 2. Authenticated management operations & TUI cooperation (AC2)
            r_login = run_win_sodactl(sodactl_exe, ["login", "--url", url], {"SODA_TOKEN": token})
            assert r_login.returncode == 0 and not r_login.stderr.strip(), r_login
            session = r_login.stdout.strip()
            assert len(session) == 43, session
            authed = {"SODA_SESSION": session}

            read_commands = [
                ("state", ["state", "--url", url]),
                ("workspace list", ["workspace", "list", "--url", url]),
                ("workspace organize list", ["workspace", "organize", "list", "--url", url]),
                ("ext list", ["ext", "list", "--url", url]),
                ("machine list", ["machine", "list", "--url", url]),
                ("agent list", ["agent", "list", "--url", url]),
                ("agent integrations --json", ["agent", "integrations", "--json", "--url", url]),
                ("graph show --json", ["graph", "show", "--json", "--url", url]),
            ]
            for label, cmd in read_commands:
                out = assert_win_success(sodactl_exe, cmd, authed, f"authed {label}")
                assert isinstance(out, (dict, list)), f"{label}: unexpected JSON {out!r}"

            ws_obj = assert_win_success(
                sodactl_exe,
                ["workspace", "create", "--cwd", str(work_dir), "--shell", "/bin/bash", "--url", url],
                authed,
                "workspace create",
            )
            ws_id = ws_obj["workspace_id"]
            pane_id = ws_obj["pane_id"]

            code_st, st_before, _ = http_json(
                f"{url}/api/v1/panes/{pane_id}/status",
                headers={"Cookie": f"soda_rust_session={session}"},
            )
            assert code_st == 200 and st_before.get("status") == "running" and st_before.get("run_id"), st_before
            initial_run_id = st_before["run_id"]

            graph_before = assert_win_success(sodactl_exe, ["graph", "show", "--json", "--url", url], authed, "graph before tui")
            pane_in_graph = find_pane_in_graph(graph_before, pane_id)
            assert pane_in_graph is not None, f"pane {pane_id} missing from graph show: {graph_before}"

            # UTF-8 workspace organize CRUD lifecycle
            grp_created = assert_win_success(
                sodactl_exe,
                ["workspace", "organize", "group-create", "--label", "Windows管理グループ", "--url", url],
                authed,
                "organize group-create",
            )
            group_id = grp_created["target_id"]
            assert_win_success(
                sodactl_exe,
                ["workspace", "organize", "group-rename", "--group", group_id, "--label", "Windows本番管理", "--url", url],
                authed,
                "organize group-rename",
            )
            assert_win_success(
                sodactl_exe,
                ["workspace", "organize", "set-membership", "--workspace", ws_id, "--expect-group", "none", "--group", group_id, "--url", url],
                authed,
                "organize set-membership",
            )
            assert_win_success(
                sodactl_exe,
                ["workspace", "organize", "collapse-group", "--group", group_id, "--url", url],
                authed,
                "organize collapse-group",
            )
            assert_win_success(
                sodactl_exe,
                ["workspace", "organize", "expand-group", "--group", group_id, "--url", url],
                authed,
                "organize expand-group",
            )
            org_listed = assert_win_success(
                sodactl_exe,
                ["workspace", "organize", "list", "--url", url],
                authed,
                "organize list",
            )
            groups = org_listed.get("groups", [])
            matched_groups = [g for g in groups if g.get("group_id") == group_id]
            assert len(matched_groups) == 1 and matched_groups[0].get("label") == "Windows本番管理", org_listed
            assert any(
                w.get("workspace_id") == ws_id and w.get("group_id") == group_id
                for w in org_listed.get("workspaces", [])
            ), org_listed

            assert_win_success(
                sodactl_exe,
                [
                    "workspace",
                    "organize",
                    "group-delete",
                    "--group",
                    group_id,
                    "--confirm",
                    group_id,
                    "--expect-label",
                    "Windows本番管理",
                    "--expect-members",
                    ws_id,
                    "--url",
                    url,
                ],
                authed,
                "organize group-delete",
            )
            org_after = assert_win_success(
                sodactl_exe,
                ["workspace", "organize", "list", "--url", url],
                authed,
                "organize list after delete",
            )
            assert all(g.get("group_id") != group_id for g in org_after.get("groups", [])), org_after

            # TUI cooperation: attach Windows soda-tui.exe, observe paint, clean Ctrl+B q detach, verify run_id preserved
            tui_proc = subprocess.Popen(
                [str(tui_exe), "--url", url, "--pane", pane_id, "--cols", "120", "--rows", "36"],
                env=win_env(authed),
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
            )
            assert tui_proc.stdin and tui_proc.stdout and tui_proc.stderr
            out_lock = threading.Lock()
            out_buf = bytearray()
            err_buf = bytearray()

            def drain(stream, target: bytearray) -> None:
                fd = stream.fileno()
                while True:
                    chunk = os.read(fd, 4096)
                    if not chunk:
                        break
                    with out_lock:
                        target.extend(chunk)

            t_out = threading.Thread(target=drain, args=(tui_proc.stdout, out_buf), daemon=True)
            t_err = threading.Thread(target=drain, args=(tui_proc.stderr, err_buf), daemon=True)
            t_out.start()
            t_err.start()

            def out_len() -> int:
                with out_lock:
                    return len(out_buf)

            def err_bytes() -> bytes:
                with out_lock:
                    return bytes(err_buf)

            try:
                wait_for_condition(
                    lambda: out_len() > 0,
                    15.0,
                    "soda-tui.exe produced no paint",
                )
            except AssertionError as exc:
                raise AssertionError(f"{exc}; rc={tui_proc.poll()}, err={err_bytes()!r}") from exc
            tui_proc.stdin.write(b"\x02q")
            tui_proc.stdin.flush()
            detach_rc = tui_proc.wait(timeout=15)
            t_out.join(timeout=2.0)
            t_err.join(timeout=2.0)
            assert detach_rc == 0, f"expected exit 0 on soda-tui.exe detach, got {detach_rc}; err={bytes(err_buf)!r}"

            code_st2, st_after, _ = http_json(
                f"{url}/api/v1/panes/{pane_id}/status",
                headers={"Cookie": f"soda_rust_session={session}"},
            )
            assert code_st2 == 200 and st_after.get("status") == "running" and st_after.get("run_id") == initial_run_id, st_after
            graph_after = assert_win_success(sodactl_exe, ["graph", "show", "--json", "--url", url], authed, "graph after tui")
            assert find_pane_in_graph(graph_after, pane_id) is not None, graph_after

            # 3. Clean termination & session revocation (AC3)
            logout_obj = assert_win_success(sodactl_exe, ["logout", "--url", url], authed, "logout")
            assert logout_obj.get("authenticated") is False, logout_obj

            for label, cmd in (
                ("post-logout session", ["session", "--url", url]),
                ("post-logout workspace list", ["workspace", "list", "--url", url]),
                ("post-logout ext list", ["ext", "list", "--url", url]),
                ("post-logout machine list", ["machine", "list", "--url", url]),
            ):
                assert_win_failure(sodactl_exe, cmd, authed, 3, label)

            summary = {
                "ok": True,
                "sodactl_exe": str(sodactl_exe),
                "sodactl_sha256": sodactl_sha,
                "tui_exe": str(tui_exe),
                "tui_sha256": tui_sha,
                "unauth_commands_rejected_exit3": len(unauth_commands),
                "read_commands_ok": len(read_commands),
                "organize_utf8_crud_ok": True,
                "tui_detach_rc": detach_rc,
                "run_id_preserved": st_after["run_id"] == initial_run_id,
                "post_logout_revoked_exit3": 4,
            }
            print(json.dumps(summary, ensure_ascii=False, indent=2))
    finally:
        if tui_proc is not None and tui_proc.poll() is None:
            tui_proc.kill()
            tui_proc.wait(timeout=5)
        if soda_proc is not None:
            stop_soda(soda_proc)


if __name__ == "__main__":
    main()
