"""Exercise real pane notification reports and durable ordinary WS decisions."""
from contextlib import ExitStack
from itertools import count
import json
from pathlib import Path
import shlex
import sys
from tempfile import TemporaryDirectory

from smoke_agent_conversation import login
from smoke_agent_extra_detection import output, pane_status, with_socket
from smoke_web_preview_registration import pane
import smoke_machine_ssh as ssh


SESSION = "isolated-notification-session"
START = {"hook_event_name": "SessionStart", "session_id": SESSION, "source": "startup"}
WAITING = {"hook_event_name": "Notification", "session_id": SESSION, "notification_type": "idle_prompt"}


def call(socket):
    sequence = count(1)

    def request(method, params=None, error=None):
        reply = socket.request(next(sequence), "notification_" + method, params)
        if error:
            assert reply.get("error") == {"code": error} and "result" not in reply, reply
            return None
        assert "result" in reply, reply
        return reply["result"]

    return request


def begin_report(cli, directory, terminal, target, include_start, repeat):
    launch = directory / "publish.py"
    marker = directory / "first-report"
    release = directory / "next-report"
    finished = directory / "all-reports"
    finish_paths = (marker, release, finished)
    for marker_file in finish_paths:
        marker_file.unlink(missing_ok=True)
    events = ([START] if include_start else []) + [WAITING]
    launch.write_text(
        "import json, os, subprocess, sys, time\n"
        f"events = {events!r}\n"
        f"paths = {list(map(str, finish_paths))!r}\n"
        "assert not any(name in os.environ for name in ('SODA_SESSION', 'SODA_TOKEN'))\n"
        "def emit(event):\n"
        " subprocess.run([sys.argv[1], 'agent', 'report-hook', '--engine', 'claude'], "
        "input=json.dumps(event).encode(), check=True)\n"
        "for event in events: emit(event)\n"
        "open(paths[0], 'x').close()\n"
        f"if {repeat!r}:\n"
        " expires = time.monotonic() + 8\n"
        " while not os.path.exists(paths[1]):\n"
        "  assert time.monotonic() < expires\n"
        "  time.sleep(0.02)\n"
        " emit(events[-1])\n"
        "open(paths[2], 'x').close()\n"
    )
    launch.chmod(0o600)
    output(terminal, target, shlex.join(["/usr/bin/python3", str(launch), str(cli)]) + "\n")
    ssh.until(marker.exists)
    return release, finished


def browser(stack, url, cookie):
    socket = with_socket(url, cookie)
    stack.callback(socket.socket.close)
    return socket, call(socket)


def event_at(socket, revision):
    for _ in range(32):
        value = socket.event()
        if value.get("event") == "notification_changed" and value["revision"] == revision:
            return value
    raise AssertionError("no matching notification change")


def no_login(url):
    headers = {
        "Origin": url, "Connection": "Upgrade", "Upgrade": "websocket",
        "Sec-WebSocket-Version": "13", "Sec-WebSocket-Key": "MDEyMzQ1Njc4OWFiY2RlZg==",
        "Sec-WebSocket-Protocol": "soda.v1",
    }
    status, _, body = ssh.http(url, "GET", "/api/v1/ws", extra_headers=headers)
    assert status == 401 and body == {"error": {"code": "authentication_required"}}, (status, body)


def main(soda, cli):
    ssh.binary = str(soda)
    with TemporaryDirectory(prefix="soda-native-notification-") as temporary:
        root = Path(temporary)
        home, directory, other = [root / name for name in ("home", "one", "other")]
        for path in (home, directory, other):
            path.mkdir(mode=0o700)
        state = root / "state"
        env = {"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "HOME": str(home), "TMPDIR": str(root)}
        empty = {"revision": "0", "notices": []}
        with ExitStack() as stack:
            server, url, token = stack.enter_context(ssh.server(state, env, directory))
            terminal, target = pane(stack, url, token, directory)
            _, peer = pane(stack, url, token, other)
            cook_a, cook_b = login(url, token), login(url, token)
            no_login(url)
            _, a = browser(stack, url, cook_a)
            b_socket, b = browser(stack, url, cook_b)
            assert a("current", target) == {"notice": None}
            assert a("state", {}) == b("subscribe", {}) == empty
            release, finished = begin_report(cli, directory, terminal, target, True, True)
            notice = a("current", target)["notice"]
            assert notice["kind"] == "waiting" and b("current", target)["notice"] == notice
            identity = notice["notice_id"]
            release.touch()
            ssh.until(finished.exists)
            assert a("current", target)["notice"] == notice
            chosen = dict(target, notice_id=identity, status="deferred")
            a("update", dict(peer, notice_id=identity, status="resolved"), error="notification_not_found")
            assert a("state", {}) == empty
            deferred = a("update", chosen)
            assert deferred["revision"] == "1" and deferred["record"]["status"] == "deferred"
            assert event_at(b_socket, "1")["notices"] == b("state", {})["notices"] == [deferred["record"]]
            resolved = b("update", dict(chosen, status="resolved"))
            assert resolved["revision"] == "2" and resolved["record"]["status"] == "resolved"
            late = a("update", chosen)
            assert late["revision"] == "3" and late["record"]["status"] == "resolved"
            committed = a("state", {})
            assert committed == {"revision": "3", "notices": [late["record"]]}
            assert event_at(b_socket, "3")["notices"] == committed["notices"]
            b_socket.close()
            _, b = browser(stack, url, cook_b)
            assert b("subscribe", {}) == committed
            output(terminal, target, ":\n")
            assert a("current", target) == {"notice": None}
            _, finished = begin_report(cli, directory, terminal, target, False, False)
            ssh.until(finished.exists)
            assert a("current", target)["notice"]["notice_id"] != identity
            assert a("state", {}) == committed
            terminal.socket.close()
            ssh.stop_a(server)

        with ExitStack() as stack:
            server, url, _ = stack.enter_context(ssh.server(state, env, directory))
            cookie = login(url, token)
            terminal, first = browser(stack, url, cookie)
            assert first("state", {}) == committed
            assert json.loads((state / "notifications.json").read_text())["notices"] == committed["notices"]
            first("update", chosen, error="notification_changed")
            current = pane_status(url, cookie, target["pane_id"])
            if current["run_id"] is None:
                code, _, _ = ssh.http(url, "POST", f"/api/v1/panes/{target['pane_id']}/start", cookie=cookie)
                assert code == 200
                current = pane_status(url, cookie, target["pane_id"])
            fresh = dict(target, run_id=current["run_id"])
            assert fresh["run_id"] and fresh["run_id"] != target["run_id"]
            assert first("current", fresh) == {"notice": None}
            _, finished = begin_report(cli, directory, terminal, fresh, True, False)
            ssh.until(finished.exists)
            assert first("current", fresh)["notice"]["notice_id"] != identity
            first("update", dict(fresh, notice_id=identity, status="deferred"), error="notification_not_found")
            assert first("state", {}) == committed
            ssh.stop_a(server)
    print("ok notifications: real PTY reports, two WS sessions, durable decisions, fresh run after restart")


if __name__ == "__main__":
    main(*(Path(path).resolve(strict=True) for path in sys.argv[1:]))
