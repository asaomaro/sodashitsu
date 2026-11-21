"""Verify current preview candidates without connecting to either local app."""
from contextlib import ExitStack
import itertools
import json
import os
from pathlib import Path
import select
import shlex
import signal
import socket
import sys
from tempfile import TemporaryDirectory
from time import monotonic

from machine_question_fixture import workspace
from smoke_agent_conversation import closed_without_reply, login, open_scope
from smoke_agent_extra_detection import with_socket
from smoke_agent_history import instrumented_backend, observe_retired_scope
import smoke_machine_ssh as ssh


def pane(stack, url, token, project):
    terminal, pane_id, run_id, workspace_id = workspace(stack, url, token, project)
    return terminal, {"pane_id": pane_id, "run_id": run_id, "workspace_id": workspace_id}


def cli_in_pane(cli, terminal, target, project):
    sequence = itertools.count(1)

    def call(*args, status=0, defer=False):
        script = project / f"preview-{next(sequence)}.sh"
        out, err, done, pid = (script.with_suffix(ext) for ext in (".out", ".err", ".done", ".pid"))
        command = shlex.join([str(cli), "preview", *args])
        safe_out, safe_err, safe_done, safe_pid = (shlex.quote(str(path)) for path in (out, err, done, pid))
        run = f"{command} > {safe_out} 2> {safe_err}"
        if defer:
            run += f" &\nchild=$!\nprintf '%s\\n' \"$child\" > {safe_pid}\nwait \"$child\""
        script.write_text(f"#!/bin/sh\n{run}\nprintf '%s\\n' $? > {safe_done}\n", encoding="utf-8")
        script.chmod(0o700)
        data = f"./{script.name}\n".encode()
        assert terminal.input(target["pane_id"], target["run_id"], data)["accepted_bytes"] == len(data)
        def finish(status=0, timeout=5):
            ssh.until(lambda: done.exists() and done.stat().st_size > 0, timeout)
            assert int(done.read_text()) == status, (args, err.read_text())
            stdout = out.read_text()
            if status == 0:
                return json.loads(stdout)
            assert not stdout, (args, stdout)
            return err.read_text()

        def cancel():
            assert not done.exists(), "pane CLI already exited"
            ssh.until(lambda: pid.exists() and pid.stat().st_size > 0, 2)
            os.kill(int(pid.read_text()), signal.SIGTERM)

        return (finish, cancel, done.exists) if defer else finish(status)

    return call


def result(sock, number, method, target):
    reply = sock.request(number, method, target)
    assert "result" in reply, reply
    return reply["result"]


def denied(sock, number, method, target, code):
    reply = sock.request(number, method, target)
    assert reply.get("error") == {"code": code} and "result" not in reply, reply


def selection(target, app):
    return dict(target, id=app["id"], expected_generation=app["generation"])


def loopback(stack):
    listener = stack.enter_context(socket.socket())
    listener.bind(("127.0.0.1", 0))
    listener.listen()
    return listener, listener.getsockname()[1]


def reconnect_after_cut(root, stage, url, cookie, instance, peer, current, scope, target, port, bcli):
    (root / ("arm-" + stage)).touch()
    ssh.until(lambda: (root / ("armed-" + stage)).exists())
    request = {"id": 70, "method": "preview_register", "params": dict(target, name=stage, port=port)}
    started = monotonic()
    current.send(1, json.dumps(request).encode())
    ssh.until(lambda: (root / ("ready-" + stage)).exists(), 3)
    try:
        names = [app["name"] for app in bcli("list")["apps"]]
        assert names.count(stage) == (1 if stage == "after" else 0), names
        peer.transports[-1].close()
        closed_without_reply(current, request["id"])
        ssh.until(lambda: (root / ("ended-" + stage)).exists(), 3)
        assert monotonic() - started < 4, "the physical link must end before the response deadline"
    finally:
        (root / ("release-" + stage)).touch()
    connected, fresh = open_scope(url, cookie, instance, scope["connection_id"])
    assert fresh["connection_id"] != scope["connection_id"]
    observe_retired_scope(url, cookie, scope)
    return connected, fresh


def restart_server(stack, process, state, env, project, token, previous, prior_app):
    ssh.stop_a(process)
    restarted, url, _ = stack.enter_context(ssh.server(state, env, project))
    cookie = login(url, token)
    pane_id = previous["pane_id"]
    status, _, data = ssh.http(url, "GET", f"/api/v1/panes/{pane_id}/status", cookie=cookie)
    assert status == 200, data
    if data["run_id"] is None:
        status, _, data = ssh.http(url, "POST", f"/api/v1/panes/{pane_id}/start", cookie=cookie)
        assert status == 200, data
        status, _, data = ssh.http(url, "GET", f"/api/v1/panes/{pane_id}/status", cookie=cookie)
        assert status == 200, data
    assert data["run_id"] and data["run_id"] != previous["run_id"], data
    current = dict(previous, run_id=data["run_id"])
    sock = with_socket(url, cookie)
    stack.callback(sock.socket.close)
    denied(sock, 80, "preview_list", previous, "preview_changed")
    assert result(sock, 81, "preview_list", current) == {"apps": []}
    denied(sock, 82, "preview_stop", selection(current, prior_app), "preview_not_found")
    app = result(sock, 83, "preview_register", dict(current, name="Web", port=prior_app["port"]))["app"]
    assert app["id"] != prior_app["id"]
    ssh.stop_a(restarted)


def main(soda, cli, test_backend):
    ssh.binary = str(soda)
    with TemporaryDirectory(prefix="soda-native-preview-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        home_a, home_b, work_a, work_b = (root / name for name in ("home-A", "home-B", "work-A", "work-B"))
        for directory in (home_a, home_b, work_a, work_b):
            directory.mkdir(mode=0o700)
        common = {"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "TMPDIR": str(root)}
        astate, bstate = root / "A", root / "B"
        a_listener, a_port = loopback(stack)
        b_listener, b_port = loopback(stack)
        alt_a_listener, alt_a_port = loopback(stack)
        alt_b_listener, alt_b_port = loopback(stack)
        _, burl, btoken = stack.enter_context(instrumented_backend(
            test_backend, root, dict(common, HOME=str(home_b)), work_b, "preview",
        ))
        bterm, bt = pane(stack, burl, btoken, work_b)
        bcli = cli_in_pane(cli, bterm, bt, work_b)
        bapp = bcli("register", "--name", "Web", "--port", str(b_port))["app"]
        instance = json.loads((bstate / "bridge.json").read_text())["server_instance_id"]
        peer = ssh.Peer(root, bstate, instance)
        stack.callback(peer.close)
        ssh.catalog(astate, bstate)
        aenv = ssh.ssh_environment(root, dict(common, HOME=str(home_a)), peer)
        process, url, token = stack.enter_context(ssh.server(astate, aenv, work_a))
        aterm, at = pane(stack, url, token, work_a)
        acli = cli_in_pane(cli, aterm, at, work_a)
        cookie = login(url, token)
        local = with_socket(url, cookie)
        stack.callback(local.socket.close)
        assert acli("list") == {"apps": []}
        original = acli("register", "--name", "Web", "--port", str(a_port))["app"]
        assert "preview_name_exists" in acli("register", "--name", "Web", "--port", str(a_port), status=1)
        updated_a = acli("register", "--name", "Web", "--port", str(alt_a_port), "--replace")["app"]
        assert updated_a["id"] == original["id"] and updated_a["generation"] != original["generation"]
        assert updated_a["port"] == alt_a_port and updated_a["state"] == "registered"
        stopped = acli("stop", original["id"])["app"]
        assert stopped["state"] == "stopped" and stopped["generation"] != updated_a["generation"]
        assert acli("remove", stopped["id"]) == {"id": original["id"], "removed": True}
        aapp = acli("register", "--name", "Web", "--port", str(a_port))["app"]
        assert aapp["id"] != original["id"] and aapp["port"] != bapp["port"]
        assert result(local, 30, "preview_list", at) == {"apps": [aapp]}
        denied(local, 31, "preview_list", bt, "preview_not_found")

        current, scope = open_scope(url, cookie, instance)
        stack.callback(current.socket.close)
        assert result(current, 40, "preview_list", bt) == {"apps": [bapp]}
        denied(current, 41, "preview_list", at, "preview_not_found")
        update = dict(bt, name="Web", port=alt_b_port, replace=True)
        replaced = result(current, 42, "preview_register", update)["app"]
        assert replaced["id"] == bapp["id"] and replaced["generation"] != bapp["generation"]
        assert replaced["port"] == alt_b_port and replaced["state"] == "registered"
        denied(current, 43, "preview_stop", selection(bt, bapp), "preview_changed")
        stopped = result(current, 44, "preview_stop", selection(bt, replaced))["app"]
        assert stopped["state"] == "stopped" and stopped["generation"] != replaced["generation"]
        assert bcli("list") == {"apps": [stopped]} and acli("list") == {"apps": [aapp]}

        for stage, count in (("before", 1), ("after", 2)):
            current, scope = reconnect_after_cut(root, stage, url, cookie, instance,
                                                 peer, current, scope, bt, b_port, bcli)
            stack.callback(current.socket.close)
            apps = result(current, 75, "preview_list", bt)["apps"]
            assert len(apps) == count and apps[0] == stopped, apps
            if stage == "after":
                assert apps[1]["name"] == stage and apps[1]["port"] == b_port, apps
            assert bcli("list") == {"apps": apps}
        modified = result(current, 76, "preview_register",
                          dict(bt, name="Web", port=b_port, replace=True))["app"]
        assert modified["id"] == stopped["id"] and modified["generation"] != stopped["generation"]
        assert modified["state"] == "registered" and modified["port"] == b_port
        assert bcli("list") == {"apps": [modified, apps[1]]}
        assert acli("list") == {"apps": [aapp]}
        assert select.select([a_listener, b_listener, alt_a_listener, alt_b_listener], [], [], 0)[0] == [], "registration reached a loopback app"
        assert peer.executions >= 3 and not peer.errors, peer.errors
        print("ok preview OpenSSH: separate A/B candidates, no app connection, both physical cut phases", flush=True)

        restart_server(stack, process, astate, aenv, work_a, token, at, aapp)
        ssh.until(lambda: peer.done == peer.executions or peer.errors)
        assert not peer.errors, peer.errors
        print("ok preview restart: previous run and candidate refused, fresh registration accepted", flush=True)


if __name__ == "__main__":
    main(*(Path(path).resolve(strict=True) for path in sys.argv[1:]))
