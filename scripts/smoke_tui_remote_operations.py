#!/usr/bin/env python3
"""Real OpenSSH + real sodactl + real soda TUI E2E smoke for T9.04.remote.

Verifies:
1. sodactl remote reads (machine list, state --machine, pane info/status --machine),
   unknown machine failure, and unauthenticated exit 3.
2. Real soda normal TUI (outer PTY) switching to remote B via Ctrl+B m, real B PTY
   execution isolated from local A.
3. Remote TUI auxiliary features in the same session: Ctrl+B [ (scrollback) and
   Ctrl+B G (remote Git review), both returning cleanly via Esc.
4. All local-only TUI shortcuts while on remote B display explicit priority notices
   (no silent no-op): Ctrl+B S/F/H/a/b/w/i/O ("unavailable on remote machine") and
   Ctrl+B N ("Workspace management is available in local normal soda"), followed by
   continued live B PTY execution.
5. Returning to Local A via Ctrl+B m restores local schedules (Ctrl+B S) and local A PTY.
6. Ctrl+B q exits 0, preserves B's original pane run_id, and leaves 0 residual SSH/bridge.
"""

from __future__ import annotations

import argparse
import fcntl
import json
import os
from pathlib import Path
import pty
import re
import select
import struct
import subprocess
import sys
import tempfile
import termios
import time
import uuid

REPO_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO_ROOT / "scripts"))
import smoke_machine_ssh as ssh_smoke  # noqa: E402

ANSI_RE = re.compile(r"\x1b\[[0-9;?]*[a-zA-Z]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[()][A-Z0-9]")


def strip_ansi(raw: bytes) -> str:
    return ANSI_RE.sub("", raw.decode("utf-8", "replace"))


class OuterTui:
    def __init__(self, argv: list[str], env: dict[str, str], cwd: Path, cols: int = 120, rows: int = 36) -> None:
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))

        def _attach_ctty() -> None:
            os.setsid()
            fcntl.ioctl(slave, termios.TIOCSCTTY, 0)

        self.proc = subprocess.Popen(
            argv,
            stdin=slave,
            stdout=slave,
            stderr=slave,
            env=env,
            cwd=cwd,
            preexec_fn=_attach_ctty,
        )
        os.close(slave)
        self.buf = bytearray()

    def pump(self, duration: float = 0.2) -> str:
        end = time.monotonic() + duration
        chunk_out = bytearray()
        while time.monotonic() < end:
            remain = max(0.01, end - time.monotonic())
            r, _, _ = select.select([self.master], [], [], min(0.05, remain))
            if not r:
                continue
            try:
                data = os.read(self.master, 65536)
            except OSError:
                break
            if not data:
                break
            self.buf.extend(data)
            chunk_out.extend(data)
        return strip_ansi(bytes(chunk_out))

    def send(self, data: bytes) -> None:
        os.write(self.master, data)

    def wait_raw(self, needle: bytes, timeout: float = 10.0, from_pos: int = 0) -> None:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            self.pump(0.1)
            if needle in self.buf[from_pos:]:
                return
        tail = strip_ansi(bytes(self.buf[from_pos:]))[-600:]
        raise AssertionError(f"timed out waiting for raw {needle!r}; rc={self.proc.poll()}; tail={tail!r}")

    def wait_for(self, needle: str, timeout: float = 10.0, from_pos: int = 0) -> str:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            self.pump(0.1)
            text = strip_ansi(bytes(self.buf[from_pos:]))
            if needle in text:
                return text
        tail = strip_ansi(bytes(self.buf[from_pos:]))[-600:]
        raise AssertionError(f"timed out waiting for {needle!r}; tail={tail!r}")

    def close(self) -> int:
        try:
            rc = self.proc.wait(timeout=8)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            rc = self.proc.wait(timeout=5)
        try:
            os.close(self.master)
        except OSError:
            pass
        return rc


def wait_file(path: Path, expected: str, timeout: float = 10.0) -> None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if path.is_file() and expected in path.read_text(encoding="utf-8", errors="replace"):
            return
        time.sleep(0.1)
    raise AssertionError(f"marker {path} did not receive {expected!r}")


def init_git_repo(repo_dir: Path) -> None:
    repo_dir.mkdir(mode=0o700)
    git_env = {
        "PATH": "/usr/bin:/bin",
        "HOME": str(repo_dir.parent),
        "GIT_AUTHOR_NAME": "Smoke",
        "GIT_AUTHOR_EMAIL": "smoke@example.invalid",
        "GIT_COMMITTER_NAME": "Smoke",
        "GIT_COMMITTER_EMAIL": "smoke@example.invalid",
    }
    subprocess.run(["git", "init", "-b", "main"], cwd=repo_dir, env=git_env, check=True, capture_output=True)
    (repo_dir / "README.md").write_text("remote git fixture\n", encoding="utf-8")
    subprocess.run(["git", "add", "README.md"], cwd=repo_dir, env=git_env, check=True, capture_output=True)
    subprocess.run(["git", "commit", "-m", "init remote fixture"], cwd=repo_dir, env=git_env, check=True, capture_output=True)


def run_cli(cli_bin: str, args: list[str], url: str, session: str | None) -> subprocess.CompletedProcess:
    env = {"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
    if session is not None:
        env["SODA_SESSION"] = session
    return subprocess.run(
        [cli_bin, *args, "--url", url],
        env=env,
        capture_output=True,
        text=True,
        timeout=15,
        check=False,
    )


def main() -> None:
    parser = argparse.ArgumentParser(description="Real OpenSSH + sodactl + soda TUI remote operations E2E smoke (T9.04.remote)")
    parser.add_argument("--soda", default=str(REPO_ROOT / "target" / "release" / "soda"))
    parser.add_argument("--sodactl", default=str(REPO_ROOT / "target" / "release" / "sodactl"))
    args = parser.parse_args()

    os.umask(0o077)
    soda_bin = str(Path(args.soda).resolve(strict=True))
    cli_bin = str(Path(args.sodactl).resolve(strict=True))
    ssh_smoke.binary = soda_bin
    ssh_smoke.cli_binary = cli_bin

    with tempfile.TemporaryDirectory(prefix="soda-tui-remote-ops-") as temporary:
        root = Path(temporary)
        os.chmod(root, 0o700)
        b_repo = root / "b-repo"
        init_git_repo(b_repo)
        a_dir = root / "a-work"
        a_dir.mkdir(mode=0o700)
        env = {"HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "TERM": "xterm-256color"}

        bstate = root / "B"
        bstate.mkdir(mode=0o700)
        with ssh_smoke.server(bstate, env, b_repo) as (_b, burl, btoken):
            code, bh, _ = ssh_smoke.http(burl, "POST", "/api/v1/login", {"token": btoken})
            assert code == 200
            bcookie = bh["set-cookie"].split(";")[0]
            bsession = bcookie.split("=", 1)[1]
            code, _, b_ws = ssh_smoke.http(
                burl, "POST", "/api/v1/workspaces", {"cwd": str(b_repo), "shell": "/bin/sh"}, bcookie
            )
            assert code == 201, (code, b_ws)
            set_proj = run_cli(
                cli_bin,
                ["workspace", "project", "set", "--workspace", b_ws["workspace_id"], "--path", str(b_repo)],
                burl,
                bsession,
            )
            assert set_proj.returncode == 0, (set_proj.returncode, set_proj.stderr)
            b_pane = b_ws["pane_id"]
            code, _, b_status0 = ssh_smoke.http(burl, "GET", f"/api/v1/panes/{b_pane}/status", cookie=bcookie)
            assert code == 200 and b_status0["run_id"]
            b_run0 = b_status0["run_id"]

            instance = json.loads((bstate / "bridge.json").read_text())["server_instance_id"]
            peer = ssh_smoke.Peer(root, bstate, instance)
            try:
                aenv = ssh_smoke.ssh_environment(root, env, peer)
                astate = root / "A"
                ssh_smoke.catalog(astate, bstate)
                with ssh_smoke.server(astate, aenv, a_dir) as (_a, aurl, atoken):
                    ssh_smoke.until(lambda: any(t.roundtrip for t in peer.traces) or peer.errors, 22)
                    assert not peer.errors and peer.traces and peer.traces[0].hello and peer.traces[0].roundtrip

                    code, ah, _ = ssh_smoke.http(aurl, "POST", "/api/v1/login", {"token": atoken})
                    assert code == 200
                    acookie = ah["set-cookie"].split(";")[0]
                    asession = acookie.split("=", 1)[1]
                    code, _, a_ws = ssh_smoke.http(
                        aurl, "POST", "/api/v1/workspaces", {"cwd": str(a_dir), "shell": "/bin/sh"}, acookie
                    )
                    assert code == 201, (code, a_ws)
                    a_pane = a_ws["pane_id"]

                    # 1. sodactl remote CLI reads & boundaries
                    bad_session = asession[:-1] + ("0" if asession[-1] != "0" else "1")
                    unauth = run_cli(cli_bin, ["state"], aurl, bad_session)
                    assert unauth.returncode == 3, (unauth.returncode, unauth.stderr)
                    mlist = run_cli(cli_bin, ["machine", "list"], aurl, asession)
                    assert mlist.returncode == 0, mlist.stderr
                    machines_json = json.loads(mlist.stdout)
                    assert len(machines_json["machines"]) == 1 and machines_json["machines"][0]["status"] == "online", machines_json
                    machine_id = machines_json["machines"][0]["id"]

                    rstate = run_cli(cli_bin, ["state", "--machine", machine_id], aurl, asession)
                    assert rstate.returncode == 0, rstate.stderr
                    assert b_pane in rstate.stdout and a_pane not in rstate.stdout

                    for verb in ("info", "status"):
                        rp = run_cli(cli_bin, ["pane", verb, b_pane, "--machine", machine_id], aurl, asession)
                        assert rp.returncode == 0, rp.stderr
                        rp_json = json.loads(rp.stdout)
                        assert rp_json["pane_id"] == b_pane and rp_json["run_id"] == b_run0, rp_json

                    bad_m = run_cli(cli_bin, ["state", "--machine", str(uuid.uuid4())], aurl, asession)
                    assert bad_m.returncode != 0 and "MachineNotFound" in bad_m.stderr, (bad_m.returncode, bad_m.stderr)

                    # 2. Real soda normal TUI attached to A -> switch to remote B
                    tui_env = dict(aenv)
                    tui_env["SODA_SESSION"] = asession
                    tui = OuterTui([soda_bin, "--state-dir", str(astate)], tui_env, a_dir)
                    try:
                        tui.wait_raw(b"\x1b[?1049h", timeout=15.0)
                        tui.pump(0.5)
                        # Open machine selector (Ctrl+B m) and select remote B (Machine -> Workspace -> Tab -> Pane)
                        pos = len(tui.buf)
                        tui.send(b"\x02m")
                        tui.wait_for("Machine / arrows select", timeout=10.0, from_pos=pos)
                        pos = len(tui.buf)
                        tui.send(b"\x1b[B")  # Down to remote B
                        tui.wait_for("> private native B", timeout=10.0, from_pos=pos)
                        for expected_step in ("Workspace / arrows select", "Tab / arrows select", "Pane / arrows select"):
                            pos = len(tui.buf)
                            tui.send(b"\r")
                            tui.wait_for(expected_step, timeout=10.0, from_pos=pos)
                        tui.send(b"\r")
                        tui.pump(0.8)

                        # Real PTY execution on remote B (relative to B's cwd b_repo; A local dir must stay unpolluted)
                        tui.send(b"echo REMOTE_TUI_B_1 > b_marker_1.txt\n")
                        wait_file(b_repo / "b_marker_1.txt", "REMOTE_TUI_B_1")
                        assert not (a_dir / "b_marker_1.txt").exists(), "b_marker_1 leaked to local A"

                        # 3. Working remote auxiliary features: Ctrl+B [ (scrollback) and Ctrl+B G (remote Git)
                        pos = len(tui.buf)
                        tui.send(b"\x02[")
                        tui.wait_for("COPY ", timeout=8.0, from_pos=pos)
                        tui.send(b"\x1b")
                        tui.pump(0.3)

                        pos = len(tui.buf)
                        tui.send(b"\x02G")
                        tui.wait_for("init remote fixture", timeout=10.0, from_pos=pos)
                        tui.send(b"\x1b")
                        tui.pump(0.4)

                        # 4. All local-only shortcuts on remote B show explicit priority notice (zero silent no-ops)
                        # Interleave distinct notice texts so each keypress triggers a visible status-bar redraw.
                        remote_checks = [
                            ("S", "unavailable on remote machine"),
                            ("a", "Graph unavailable on remote machine"),
                            ("F", "unavailable on remote machine"),
                            ("b", "Work binding unavailable on remote machine"),
                            ("H", "unavailable on remote machine"),
                            ("w", "Local workspace unavailable on remote machine"),
                            ("O", "unavailable on remote machine"),
                            ("i", "Project references unavailable on remote machine"),
                            ("N", "Workspace management is available in local normal soda"),
                        ]
                        notices_verified = []
                        for key, expected_notice in remote_checks:
                            pos = len(tui.buf)
                            tui.send(b"\x02" + key.encode("ascii"))
                            try:
                                tui.wait_for(expected_notice, timeout=6.0, from_pos=pos)
                            except AssertionError as exc:
                                raise AssertionError(f"Ctrl+B {key}: {exc}") from exc
                            notices_verified.append(key)
                            tui.pump(0.15)

                        # Verify live B PTY continues working after all boundary checks
                        tui.send(b"echo REMOTE_TUI_B_2 > b_marker_2.txt\n")
                        wait_file(b_repo / "b_marker_2.txt", "REMOTE_TUI_B_2")
                        assert not (a_dir / "b_marker_2.txt").exists(), "b_marker_2 leaked to local A"

                        # 5. Return to Local A via Ctrl+B m -> local schedules & local A PTY work
                        pos = len(tui.buf)
                        tui.send(b"\x02m")
                        tui.wait_for("Machine / arrows select", timeout=10.0, from_pos=pos)
                        pos = len(tui.buf)
                        tui.send(b"\x1b[A")  # Up to Local (first entry)
                        tui.wait_for("> Local", timeout=10.0, from_pos=pos)
                        pos = len(tui.buf)
                        tui.send(b"\r")
                        tui.wait_for("/ Local /", timeout=10.0, from_pos=pos)
                        tui.pump(0.6)

                        pos = len(tui.buf)
                        tui.send(b"\x02S")
                        sched_text = tui.wait_for("Schedule", timeout=8.0, from_pos=pos)
                        assert "unavailable on remote machine" not in sched_text, sched_text
                        tui.send(b"\x1b")
                        tui.pump(0.4)

                        tui.send(b"echo LOCAL_TUI_A_1 > a_marker_1.txt\n")
                        wait_file(a_dir / "a_marker_1.txt", "LOCAL_TUI_A_1")
                        assert not (b_repo / "a_marker_1.txt").exists(), "a_marker_1 leaked to remote B"

                        # 6. Clean quit via Ctrl+B q -> exit 0 & B original pane run_id preserved
                        tui.send(b"\x02q")
                        rc = tui.close()
                        assert rc == 0, f"expected TUI exit 0 on Ctrl+B q, got {rc}"
                    finally:
                        if tui.proc.poll() is None:
                            tui.proc.kill()
                            tui.close()

                    code, _, b_status1 = ssh_smoke.http(burl, "GET", f"/api/v1/panes/{b_pane}/status", cookie=bcookie)
                    assert code == 200 and b_status1["run_id"] == b_run0, (b_status0, b_status1)
            finally:
                peer.close()
            assert not peer.errors, f"unexpected SSH peer errors: {peer.errors}"

    print(
        json.dumps(
            {
                "ok": True,
                "cli_remote_reads_and_boundaries": True,
                "tui_remote_pty_ok": True,
                "tui_remote_scrollback_and_git_ok": True,
                "tui_remote_local_only_notices": notices_verified,
                "tui_local_return_and_schedules_ok": True,
                "remote_run_id_preserved": True,
            },
            ensure_ascii=False,
        )
    )


if __name__ == "__main__":
    main()
