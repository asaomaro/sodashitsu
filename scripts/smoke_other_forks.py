#!/usr/bin/env python3
"""Formal E2E smoke for T8.18.other-forks:
1. Local Copilot & Muse forks (same-dir + worktree + first_notice: true -> ready + notice sent).
2. Real OpenSSH A<->B remote fork via real Chromium adopted Vue (AgentForkDialog -> ready),
   plus unauth 401 and local-only agent_usage_accounts rejection on remote WS.
"""
from __future__ import annotations

import argparse
import http.client
import json
import os
import stat
import subprocess
import sys
import tempfile
import time
import urllib.parse
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
import smoke_machine_ssh as ssh_smoke  # noqa: E402
from native_ws import WebSocket  # noqa: E402


def wait_until(pred, timeout: float = 25.0, desc: str = "condition", interval: float = 0.45):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        try:
            val = pred()
            if val:
                return val
            last = val
        except Exception as exc:  # noqa: BLE001
            last = exc
        time.sleep(interval)
    raise AssertionError(f"timed out waiting for {desc}; last={last!r}")


def write_fake_clis(bin_dir: Path, sodactl: str, log_dir: Path) -> None:
    copilot_rpc = bin_dir / "copilot_rpc.py"
    copilot_rpc.write_text(
        """#!/usr/bin/python3
import json, sys, uuid

def read_msg():
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            sys.exit(0)
        if line == b"\\r\\n":
            break
        name, value = line.decode("utf-8").split(":", 1)
        headers[name.lower().strip()] = value.strip()
    return json.loads(sys.stdin.buffer.read(int(headers["content-length"])))

def send_msg(row):
    body = json.dumps(row, ensure_ascii=False).encode("utf-8")
    wire = f"Content-Length: {len(body)}\\r\\n\\r\\n".encode("ascii") + body
    sys.stdout.buffer.write(wire)
    sys.stdout.buffer.flush()

first = read_msg()
assert first["method"] == "connect"
send_msg({"jsonrpc": "2.0", "id": first["id"], "result": {"ok": True, "protocolVersion": 1, "version": "1.0"}})
fork = read_msg()
assert fork["method"] == "sessions.fork"
new_id = str(uuid.uuid4())
send_msg({"jsonrpc": "2.0", "id": fork["id"], "result": {"sessionId": new_id}})
resume = read_msg()
assert resume["params"]["sessionId"] == new_id
wd = resume["params"]["workingDirectory"]
send_msg({"jsonrpc": "2.0", "id": resume["id"], "result": {"sessionId": new_id}})
set_wd = read_msg()
assert set_wd["method"] == "session.metadata.setWorkingDirectory"
send_msg({"jsonrpc": "2.0", "id": set_wd["id"], "result": {"workingDirectory": wd}})
""",
        encoding="utf-8",
    )

    muse_rpc = bin_dir / "muse_rpc.py"
    muse_rpc.write_text(
        """#!/usr/bin/python3
import json, sys, time

init = json.loads(sys.stdin.readline())
assert init["id"] == 1
print(json.dumps({"jsonrpc": "2.0", "id": 1, "result": {}}), flush=True)
inited = json.loads(sys.stdin.readline())
assert inited["method"] == "initialized"
req = json.loads(sys.stdin.readline())
assert req["id"] == 2 and req["method"] == "session/fork"
params = req["params"]
tail = f"{int(time.time() * 1_000_000) & 0xffffffffffff:012x}"
new_id = f"01991c52-9c00-7000-8000-{tail}"
print(
    json.dumps(
        {
            "jsonrpc": "2.0",
            "id": 2,
            "result": {
                "session": {
                    "sessionId": new_id,
                    "forkedFrom": {
                        "sessionId": params["sessionId"],
                        "commandId": params["commandId"],
                    },
                }
            },
        }
    ),
    flush=True,
)
""",
        encoding="utf-8",
    )

    c_src = bin_dir / "fake_agent.c"
    c_src.write_text(
        r"""
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <termios.h>
#include <unistd.h>
#include <sys/wait.h>

static void run_hook(const char *sodactl, const char *engine, const char *payload) {
    int fds[2];
    if (pipe(fds) != 0) _exit(1);
    pid_t pid = fork();
    if (pid == 0) {
        close(fds[1]);
        dup2(fds[0], STDIN_FILENO);
        close(fds[0]);
        execl(sodactl, "sodactl", "agent", "report-hook", "--engine", engine, (char *)NULL);
        _exit(127);
    }
    close(fds[0]);
    ssize_t n = write(fds[1], payload, strlen(payload));
    (void)n;
    close(fds[1]);
    int st = 0;
    waitpid(pid, &st, 0);
}

int main(int argc, char **argv) {
    const char *is_muse = AGENT_IS_MUSE;
    if (strcmp(is_muse, "1") == 0) {
        if (argc > 1 && strcmp(argv[1], "serve") == 0) {
            execl("/usr/bin/python3", "python3", MUSE_RPC_PY, (char *)NULL);
            return 127;
        }
    } else {
        for (int i = 1; i < argc; i++) {
            if (strcmp(argv[i], "--headless") == 0) {
                execl("/usr/bin/python3", "python3", COPILOT_RPC_PY, (char *)NULL);
                return 127;
            }
        }
    }

    const char *sid = getenv(strcmp(is_muse, "1") == 0 ? "FAKE_MUSE_SESSION" : "FAKE_COPILOT_SESSION");
    if (strcmp(is_muse, "1") == 0) {
        if (argc > 2 && strcmp(argv[1], "resume") == 0) sid = argv[2];
    } else {
        for (int i = 1; i + 1 < argc; i++) {
            if (strcmp(argv[i], "--resume") == 0) sid = argv[i + 1];
        }
    }
    if (!sid) sid = "";

    char payload[512];
    if (strcmp(is_muse, "1") == 0) {
        snprintf(payload, sizeof(payload),
                 "{\"hook_event_name\":\"SessionStart\",\"session_id\":\"%s\",\"source\":\"startup\"}", sid);
        run_hook(SODACTL_BIN, "muse", payload);
        fputs("\x1b[2J"
              "\x1b[21;1H────────────────"
              "\x1b[22;1H❯ "
              "\x1b[23;1H────────────────"
              "\x1b[24;1Hecho · ~/project · Read only"
              "\x1b[22;3H", stdout);
    } else {
        snprintf(payload, sizeof(payload), "{\"sessionId\":\"%s\"}", sid);
        run_hook(SODACTL_BIN, "copilot", payload);
        fputs("\x1b[2J"
              "\x1b[21;1H────────────────"
              "\x1b[22;1H❯ "
              "\x1b[23;1H────────────────"
              "\x1b[24;1HInteractive · Manual Approval · / commands     gpt-4.1"
              "\x1b[22;3H", stdout);
    }
    fflush(stdout);

    struct termios orig, raw;
    if (tcgetattr(STDIN_FILENO, &orig) == 0) {
        raw = orig;
        raw.c_lflag &= ~(ICANON | ECHO);
        raw.c_cc[VMIN] = 1;
        raw.c_cc[VTIME] = 0;
        tcsetattr(STDIN_FILENO, TCSANOW, &raw);
    }

    char log_path[512];
    snprintf(log_path, sizeof(log_path), "%s/%s-%s.log", LOG_DIR,
             strcmp(is_muse, "1") == 0 ? "muse" : "copilot", sid);
    int filled = 0;
    char buf[4096];
    ssize_t n;
    while ((n = read(STDIN_FILENO, buf, sizeof(buf))) > 0) {
        FILE *fp = fopen(log_path, "a");
        if (fp) {
            fwrite(buf, 1, (size_t)n, fp);
            fclose(fp);
        }
        int has_enter = 0;
        for (ssize_t i = 0; i < n; i++) {
            if (buf[i] == '\r' || buf[i] == '\n') has_enter = 1;
        }
        if (!filled && !has_enter) {
            filled = 1;
            if (strcmp(is_muse, "1") == 0) {
                fputs("\x1b[2J"
                      "\x1b[20;1H────────────────"
                      "\x1b[21;1H❯ body"
                      "\x1b[22;1H  continuation"
                      "\x1b[23;1H────────────────"
                      "\x1b[24;1Hecho · ~/project · Read only"
                      "\x1b[22;9H", stdout);
            } else {
                fputs("\x1b[2J"
                      "\x1b[20;1H────────────────"
                      "\x1b[21;1H❯ body"
                      "\x1b[22;1H  continuation"
                      "\x1b[23;1H────────────────"
                      "\x1b[24;1HInteractive · Manual Approval · @ files · # is gpt-4.1"
                      "\x1b[22;9H", stdout);
            }
            fflush(stdout);
        }
    }
    return 0;
}
""",
        encoding="utf-8",
    )

    for name, is_muse in (("copilot", "0"), ("muse", "1")):
        out = bin_dir / name
        subprocess.run(
            [
                "cc",
                "-O2",
                f'-DAGENT_IS_MUSE="{is_muse}"',
                f'-DSODACTL_BIN="{sodactl}"',
                f'-DCOPILOT_RPC_PY="{copilot_rpc}"',
                f'-DMUSE_RPC_PY="{muse_rpc}"',
                f'-DLOG_DIR="{log_dir}"',
                str(c_src),
                "-o",
                str(out),
            ],
            check=True,
        )
        out.chmod(stat.S_IRWXU | stat.S_IRGRP | stat.S_IXGRP | stat.S_IROTH | stat.S_IXOTH)


def init_git_repo(repo: Path) -> None:
    repo.mkdir(parents=True, exist_ok=True)
    subprocess.run(["git", "init", "-b", "main"], cwd=str(repo), check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    subprocess.run(["git", "config", "user.name", "Smoke"], cwd=str(repo), check=True)
    subprocess.run(["git", "config", "user.email", "smoke@example.invalid"], cwd=str(repo), check=True)
    (repo / "README.md").write_text("smoke\n", encoding="utf-8")
    subprocess.run(["git", "add", "README.md"], cwd=str(repo), check=True)
    subprocess.run(["git", "commit", "-m", "init"], cwd=str(repo), check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def open_mgmt_ws(url: str, session: str, path: str = "/api/v1/ws") -> WebSocket:
    return WebSocket(url, session, path=path)


def send_pane_input(url: str, session: str, pane_id: str, run_id: str, text: str) -> None:
    ws = WebSocket(url, session)
    try:
        payload = text.encode("utf-8")
        res = ws.input(pane_id, run_id, payload)
        assert res["accepted_bytes"] == len(payload), res
        time.sleep(0.25)
    finally:
        ws.close()


def create_pane_in_repo(url: str, cookie: str, repo: Path) -> tuple[str, str, str]:
    status, _, created = ssh_smoke.http(
        url,
        "POST",
        "/api/v1/workspaces",
        {"cwd": str(repo), "shell": "/bin/sh"},
        cookie,
    )
    assert status == 201, (status, created)
    ws_id = created["workspace_id"]
    pane_id = created["pane_id"]
    code, _, pst = ssh_smoke.http(url, "GET", f"/api/v1/panes/{pane_id}/status", cookie=cookie)
    assert code == 200, (code, pst)
    return ws_id, pane_id, pst["run_id"]


def wait_fork_ready(ws: WebSocket, req_id: list[int], op_id: str, child: dict, wait_notice: bool) -> dict:
    def poll_status():
        req_id[0] += 1
        r = ws.request(req_id[0], "agent_fork_status", {"operation_id": op_id, **child})
        res = r.get("result") or {}
        st = res.get("status")
        if st == "failed":
            raise AssertionError(f"fork failed: {res}")
        return res if st == "ready" else None

    status_res = wait_until(poll_status, 35.0, f"fork ready ({op_id})")
    notice_res = None
    if wait_notice:
        def poll_notice():
            req_id[0] += 1
            r = ws.request(req_id[0], "agent_fork_notice_status", {"operation_id": op_id, **child})
            res = r.get("result") or {}
            st = res.get("status")
            if st in ("skipped", "partial", "outcome_unknown"):
                raise AssertionError(f"fork notice did not send cleanly: {res}")
            return res if st == "sent" else None

        notice_res = wait_until(poll_notice, 35.0, f"fork notice sent ({op_id})")
    return {"status": status_res, "notice": notice_res}


def verify_local_engine_forks(
    url: str,
    cookie: str,
    session: str,
    repo: Path,
    engine: str,
    env_var: str,
    parent_session: str,
    branch_name: str,
    log_dir: Path,
) -> dict:
    ws_id, pane_id, run_id = create_pane_in_repo(url, cookie, repo)
    send_pane_input(url, session, pane_id, run_id, f"export {env_var}={parent_session}; {engine}\n")
    target = {"workspace_id": ws_id, "pane_id": pane_id, "run_id": run_id}
    ws = open_mgmt_ws(url, session)
    req_id = [100]
    try:
        last_reply = [None]

        def preview_available():
            req_id[0] += 1
            r = ws.request(req_id[0], "agent_fork_preview", target)
            last_reply[0] = r
            res = r.get("result") or {}
            return res if res.get("status") == "available" and res.get("engine") == engine else None

        try:
            prev = wait_until(preview_available, 20.0, f"{engine} fork preview available")
        except AssertionError as exc:
            raise AssertionError(f"{exc}; last_reply={last_reply[0]!r}") from exc
        req_id[0] += 1
        same_launch = ws.request(
            req_id[0],
            "agent_fork_start",
            {**target, "preview_id": prev["preview_id"]},
        )["result"]
        assert same_launch.get("status") == "launched", same_launch
        same_done = wait_fork_ready(ws, req_id, same_launch["operation_id"], same_launch["child"], wait_notice=False)

        req_id[0] += 1
        wt_prev = ws.request(
            req_id[0],
            "agent_fork_worktree_preview",
            {**target, "branch": branch_name},
        )["result"]
        assert wt_prev.get("status") == "available", wt_prev
        assert wt_prev.get("first_notice_available") is True, wt_prev
        checkout = wt_prev["git"]
        assert checkout and not checkout["branch_exists"] and not checkout["target_occupied"], wt_prev

        req_id[0] += 1
        wt_launch = ws.request(
            req_id[0],
            "agent_fork_worktree_start",
            {
                **target,
                "preview_id": wt_prev["preview_id"],
                "branch": branch_name,
                "checkout_revision": checkout["checkout_revision"],
                "first_notice": True,
            },
        )["result"]
        assert wt_launch.get("status") == "checkout_created", wt_launch
        assert wt_launch["fork"].get("status") == "launched", wt_launch
        wt_done = wait_fork_ready(
            ws,
            req_id,
            wt_launch["operation_id"],
            wt_launch["fork"]["child"],
            wait_notice=True,
        )

        # Verify the child PTY (excluding the parent session) actually received the first-notice text
        def notice_logged():
            for p in log_dir.glob(f"{engine}-*.log"):
                if p.stem == f"{engine}-{parent_session}":
                    continue
                txt = p.read_text(encoding="utf-8", errors="replace")
                if "このセッションは、fork されました" in txt:
                    return True
            return False

        wait_until(notice_logged, 10.0, f"{engine} child received first-notice text")
        return {
            "engine": engine,
            "same_status": same_done["status"]["status"],
            "worktree_status": wt_done["status"]["status"],
            "worktree_notice": wt_done["notice"]["status"],
            "worktree_path": wt_launch["worktree_path"],
        }
    finally:
        ws.close()


def run_browser_remote_fork(aurl: str, atoken: str, remote_label: str) -> dict:
    script = r"""
import { chromium } from '@playwright/test';

const url = process.env.SODA_URL;
const token = process.env.SODA_TOKEN;
const remoteLabel = process.env.REMOTE_LABEL;

const browser = await chromium.launch({ headless: true });
const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
const page = await context.newPage();
const pageErrors = [];
page.on('pageerror', err => pageErrors.push(String(err)));

await page.goto(url, { waitUntil: 'domcontentloaded' });
const tokenInput = page.locator('input[type="password"], input[name="token"]').first();
await tokenInput.waitFor({ state: 'visible', timeout: 15000 });
await tokenInput.fill(token);
await page.locator('button[type="submit"]').first().click();
await page.locator('.xterm-screen').first().waitFor({ state: 'visible', timeout: 15000 });

// Switch machine to remote B (adopted Vue machine switcher menu)
const machineBtn = page.locator('button[aria-label*="マシン"], button[aria-label*="機器"], button:has-text("ローカル"), button:has-text("Local")').first();
await machineBtn.waitFor({ state: 'visible', timeout: 15000 });
await machineBtn.click();
const remoteItem = page.locator(`[role="menuitem"]:has-text("${remoteLabel}"), [role="option"]:has-text("${remoteLabel}"), button:has-text("${remoteLabel}")`).first();
await remoteItem.waitFor({ state: 'visible', timeout: 15000 });
await remoteItem.click();

// Wait for remote pane's fork header button to become visible
const forkBtn = page.locator('button[title*="fork" i], button[aria-label*="fork" i]').first();
await forkBtn.waitFor({ state: 'visible', timeout: 20000 });
await forkBtn.click();

const dialog = page.locator('dialog.fork-dialog[open]');
await dialog.waitFor({ state: 'visible', timeout: 10000 });

// Wait until confirm submit button is enabled (preview loaded and Available over SSH)
const submitBtn = dialog.locator('button[type="submit"]');
await submitBtn.waitFor({ state: 'visible', timeout: 15000 });
await page.waitForFunction(
  () => {
    const btn = document.querySelector('dialog.fork-dialog[open] button[type="submit"]');
    return btn && !btn.disabled;
  },
  null,
  { timeout: 20000 }
);
await submitBtn.click();

// Wait for forked child on remote B to reach stage="ready"
const readyStage = dialog.locator('[data-fork-stage="ready"]');
await readyStage.waitFor({ state: 'visible', timeout: 35000 });
const stageText = await readyStage.innerText();

await browser.close();
console.log(JSON.stringify({ remoteForkReady: true, stageText, pageErrors }));
if (pageErrors.length !== 0) {
  process.exit(1);
}
"""
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": os.environ.get("HOME", "/root"),
        "NODE_PATH": str(ROOT / "web/node_modules"),
        "SODA_URL": aurl,
        "SODA_TOKEN": atoken,
        "REMOTE_LABEL": remote_label,
    }
    proc = subprocess.run(
        ["node", "--input-type=module", "-e", script],
        cwd=str(ROOT / "web"),
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=120,
    )
    if proc.returncode != 0:
        raise AssertionError(
            f"browser remote fork failed ({proc.returncode}): stdout={proc.stdout} stderr={proc.stderr}"
        )
    return json.loads(proc.stdout.strip().splitlines()[-1])


def main() -> None:
    parser = argparse.ArgumentParser(description="E2E smoke for T8.18.other-forks")
    parser.add_argument("--soda", default=str(ROOT / "target/release/soda"))
    parser.add_argument("--sodactl", default=str(ROOT / "target/release/sodactl"))
    args = parser.parse_args()

    os.umask(0o077)
    soda_bin = str(Path(args.soda).resolve(strict=True))
    cli_bin = str(Path(args.sodactl).resolve(strict=True))
    ssh_smoke.binary = soda_bin
    ssh_smoke.cli_binary = cli_bin

    with tempfile.TemporaryDirectory(prefix="soda-other-forks-") as td:
        root = Path(td)
        os.chmod(root, 0o700)
        bin_dir = root / "agent-bin"
        log_dir = root / "logs"
        bin_dir.mkdir(mode=0o755)
        log_dir.mkdir(mode=0o700)
        write_fake_clis(bin_dir, cli_bin, log_dir)

        repo_copilot = root / "repo-copilot"
        repo_muse = root / "repo-muse"
        repo_remote = root / "repo-remote"
        init_git_repo(repo_copilot)
        init_git_repo(repo_muse)
        init_git_repo(repo_remote)

        env = {
            "HOME": str(root),
            "TMPDIR": str(root),
            "PATH": f"{bin_dir}:/usr/bin:/bin",
            "LANG": "C.UTF-8",
            "TERM": "xterm-256color",
        }

        bstate = root / "B"
        bstate.mkdir(mode=0o700)
        with ssh_smoke.server(bstate, env, repo_remote) as (_b, burl, btoken):
            # Check unauthenticated GET on B returns 401
            code_unauth, _, _ = ssh_smoke.http(burl, "GET", "/api/v1/state")
            assert code_unauth == 401, code_unauth

            code, bh, _ = ssh_smoke.http(burl, "POST", "/api/v1/login", {"token": btoken})
            assert code == 200
            bcookie = bh["set-cookie"].split(";")[0]
            bsession = bcookie.split("=", 1)[1]
            code, _, b_ws = ssh_smoke.http(
                burl, "POST", "/api/v1/workspaces", {"cwd": str(repo_remote), "shell": "/bin/sh"}, bcookie
            )
            assert code == 201, (code, b_ws)
            b_ws_id = b_ws["workspace_id"]
            b_pane_id = b_ws["pane_id"]
            code, _, b_pst = ssh_smoke.http(burl, "GET", f"/api/v1/panes/{b_pane_id}/status", cookie=bcookie)
            assert code == 200, (code, b_pst)
            b_run_id = b_pst["run_id"]
            b_instance = json.loads((bstate / "bridge.json").read_text())["server_instance_id"]

            peer = ssh_smoke.Peer(root, bstate, b_instance)
            try:
                aenv = ssh_smoke.ssh_environment(root, env, peer)
                aenv["PATH"] = f"{bin_dir}:{aenv['PATH']}"
                astate = root / "A"
                catalog_raw = json.loads(ssh_smoke.catalog(astate, bstate))
                b_machine_id = catalog_raw["machines"][0]["id"]
                b_label = catalog_raw["machines"][0]["label"]

                with ssh_smoke.server(astate, aenv, repo_copilot) as (_a, aurl, atoken):
                    ssh_smoke.until(lambda: any(t.roundtrip for t in peer.traces) or peer.errors, 22)
                    assert not peer.errors and peer.traces and peer.traces[0].hello and peer.traces[0].roundtrip

                    code, ah, _ = ssh_smoke.http(aurl, "POST", "/api/v1/login", {"token": atoken})
                    assert code == 200
                    acookie = ah["set-cookie"].split(";")[0]
                    asession = acookie.split("=", 1)[1]
                    code, _, a_ws = ssh_smoke.http(
                        aurl, "POST", "/api/v1/workspaces", {"cwd": str(repo_copilot), "shell": "/bin/sh"}, acookie
                    )
                    assert code == 201, (code, a_ws)
                    a_ws_id = a_ws["workspace_id"]

                    # Part 1: Local Copilot & Muse forks (same-dir + worktree + first_notice)
                    copilot_res = verify_local_engine_forks(
                        aurl,
                        acookie,
                        asession,
                        repo_copilot,
                        "copilot",
                        "FAKE_COPILOT_SESSION",
                        "11111111-1111-4111-8111-111111111111",
                        "smoke-copilot-wt",
                        log_dir,
                    )
                    muse_res = verify_local_engine_forks(
                        aurl,
                        acookie,
                        asession,
                        repo_muse,
                        "muse",
                        "FAKE_MUSE_SESSION",
                        "01991c52-9c00-7000-8000-000000000001",
                        "smoke-muse-wt",
                        log_dir,
                    )

                    # Part 2: Verify local-only agent_usage_accounts is rejected on remote B WS
                    aboot = json.loads((astate / "bridge.json").read_text())["server_instance_id"]
                    ac_mgmt, _, scope, _, conn_id = ssh_smoke.check_management(aurl, atoken, aboot, b_instance)
                    mgmt_session = ac_mgmt.split("=", 1)[1]
                    rws_path = f"/api/v1/machine-channels/{scope}/ws/{conn_id}"

                    rws = open_mgmt_ws(aurl, mgmt_session, rws_path)
                    try:
                        usage_err = rws.request(501, "agent_usage_accounts", {})
                        assert usage_err.get("error", {}).get("code") == "authentication_required", usage_err
                    finally:
                        rws.close()

                    # Launch fake copilot inside B's PTY
                    send_pane_input(
                        burl,
                        bsession,
                        b_pane_id,
                        b_run_id,
                        "export FAKE_COPILOT_SESSION=33333333-3333-4333-8333-333333333333; copilot\n",
                    )

                    # Wait until remote agent_fork_preview on B reports available over SSH
                    rws = open_mgmt_ws(aurl, mgmt_session, rws_path)
                    try:
                        seq = [600]

                        def remote_preview_ready():
                            seq[0] += 1
                            r = rws.request(
                                seq[0],
                                "agent_fork_preview",
                                {"workspace_id": b_ws_id, "pane_id": b_pane_id, "run_id": b_run_id},
                            )
                            res = r.get("result") or {}
                            return res if res.get("status") == "available" and res.get("engine") == "copilot" else None

                        wait_until(remote_preview_ready, 20.0, "remote B copilot preview available over SSH")
                    finally:
                        rws.close()

                    code, _, b_state_pre_fork = ssh_smoke.http(burl, "GET", "/api/v1/state", cookie=bcookie)
                    assert code == 200
                    b_snap_pre = b_state_pre_fork.get("snapshot") or b_state_pre_fork
                    b_panes_before = sum(
                        len(tab["panes"])
                        for ws in b_snap_pre["workspaces"]
                        for tab in ws["tabs"]
                    )

                    # Real Chromium adopted Vue selects B, opens AgentForkDialog, forks, reaches ready
                    vue_res = run_browser_remote_fork(aurl, atoken, b_label)

                    code, _, b_state_after = ssh_smoke.http(burl, "GET", "/api/v1/state", cookie=bcookie)
                    assert code == 200
                    b_snap_after = b_state_after.get("snapshot") or b_state_after
                    b_panes_after = sum(
                        len(tab["panes"])
                        for ws in b_snap_after["workspaces"]
                        for tab in ws["tabs"]
                    )
                    assert b_panes_after == b_panes_before + 1, (b_panes_before, b_panes_after)
            finally:
                peer.close()

        print(
            json.dumps(
                {
                    "ok": True,
                    "unauth_401": True,
                    "remote_usage_rejected": True,
                    "local_copilot": copilot_res,
                    "local_muse": muse_res,
                    "remote_vue_fork": vue_res,
                    "remote_panes_before_after": [b_panes_before, b_panes_after],
                },
                ensure_ascii=False,
            )
        )


if __name__ == "__main__":
    main()
