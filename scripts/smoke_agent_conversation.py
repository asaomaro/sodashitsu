"""Deliver native conversation pages through an isolated real OpenSSH link."""
from contextlib import ExitStack, suppress
import json
from pathlib import Path
import shlex
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import uuid

from machine_question_fixture import workspace
from native_ws import WebSocket
import smoke_machine_ssh as ssh


METHOD = 'agent_conversation'
SESSION = 'isolated-test-conversation'
TEXT_A = 'ISOLATED_CONVERSATION_ONLY_A'
TEXT_B = 'ISOLATED_CONVERSATION_ONLY_B'


def login(url, token):
    status, headers, _ = ssh.http(url, 'POST', '/api/v1/login', {'token': token})
    assert status == 200
    return headers['set-cookie'].split(';', 1)[0]


def write_report(home, cwd, cli, own_text, session=SESSION):
    record_dir = home / '.claude/projects/private-fixture'
    record_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
    text = {'sessionId': session, 'message': {'role': 'user', 'content': own_text}}
    (record_dir / (session + '.jsonl')).write_text(json.dumps(text) + '\n')
    event = cwd / 'session-event.json'
    event.write_text(json.dumps({'hook_event_name': 'SessionStart', 'session_id': session, 'source': 'startup'}))
    runner = cwd / (str(uuid.uuid4()) + '.sh')
    runner.write_text(
        '#!/bin/sh\n'
        f'/bin/cat {shlex.quote(str(event))} | {shlex.quote(str(cli))} agent report-hook --engine claude\n'
    )
    runner.chmod(0o700)
    return runner


def report(socket, home, cwd, cli, own_text, pane, run, project):
    run_script = write_report(home, cwd, cli, own_text)
    command = ('./' + run_script.name + '\n').encode()
    assert socket.input(pane, run, command)['accepted_bytes'] == len(command)
    target = {'workspace_id': project, 'pane_id': pane, 'run_id': run, 'kind': 'claude', 'session_id': SESSION}
    for message_id in range(20, 32):
        received = socket.request(message_id, METHOD, target)
        if 'result' in received:
            observe(received, own_text)
            return target
        assert received.get('error') == {'code': 'agent_not_found'}
        time.sleep(.15)
    raise AssertionError('actual pane session report did not appear')


def observe(reply, expected):
    assert 'result' in reply, reply.get('error')
    page = reply['result']
    assert page['kind'] == 'claude' and page['session_id'] == SESSION
    assert [item['text'] for item in page['messages']] == [expected]
    assert page['next'] is None and page['end']['offset'] > 0
    assert len(page['end']['revision']) == 64


def open_scope(url, cookie, instance, previous=None):
    row = None

    def online():
        nonlocal row
        status, _, result = ssh.http(url, 'GET', '/api/v1/machines', cookie=cookie)
        assert status == 200
        row = result['machines'][0]
        return row['status'] == 'online' and row['connection_id'] != previous

    ssh.until(online, 20)
    status, _, opened = ssh.http(url, 'POST', '/api/v1/machines/open', {
        'machine_id': row['id'], 'expected_generation': row['profile_generation'],
    }, cookie)
    assert status == 200 and opened['peer_instance_id'] == instance
    assert opened['connection_id'] == row['connection_id']
    path = f"/api/v1/machine-channels/{opened['scope_id']}/ws/{opened['connection_id']}"
    return WebSocket(url, cookie.split('=', 1)[1], path=path), opened


def closed_without_reply(socket, missing_id):
    try:
        while True:
            opcode, raw = socket.frame()
            if opcode == 8:
                break
            assert opcode == 1 and json.loads(raw).get('id') != missing_id
    except ConnectionResetError:
        pass
    except AssertionError as error:
        assert str(error) == 'unexpected websocket EOF'
    finally:
        socket.socket.close()


def summary_fixture(root):
    root.mkdir(mode=0o700)
    source = Path(__file__).resolve().parents[1] / "crates/server/src/runtime/agent_summary/executor/fixture.py"
    program = root / "claude"
    shutil.copyfile(source, program)
    program.chmod(0o700)
    (root / "mode").write_text("normal")
    return root / "invocations"


def observe_summary(remote, target, evidence, state):
    cached = remote.request(61, "agent_summary_cached", target)
    assert cached.get("result") == {"summary": None}, cached
    settings = {"kind": "claude", "model": "fixture-model", "effort": "medium"}
    summary = remote.request(62, "agent_summary", dict(target, settings=settings))
    result = summary.get("result")
    assert result is not None, summary
    assert result["text"] == "要約結果" and result["kind"] == "claude", result
    assert result["source_session_id"] == SESSION and result["model"] == "fixture-model", result
    assert uuid.UUID(result["session_id"]), result
    cached = remote.request(63, "agent_summary_cached", target)
    assert cached.get("result") == {"summary": result}, cached
    rows = [json.loads(line) for line in evidence.read_text().splitlines()]
    assert len(rows) == 1, rows
    assert TEXT_B in rows[0]["prompt"] and TEXT_A not in rows[0]["prompt"]
    assert rows[0]["args"][rows[0]["args"].index("--session-id") + 1] == result["session_id"]

    registry = state / "summary-session-registry.json"
    registry.write_text('{"schema_version":2,"sessions":[]}\n')
    retired = remote.request(64, "agent_summary_cached", target)
    assert retired.get("result") == {"summary": dict(result, session_id=None)}, retired


def run_summary_browser(root, url, cookie, machine, target_a, target_b, spare, fixtures, peer, bterm,
                        home_b, work_b, cli):
    cut = root / "browser-cut"
    transitions = {
        name: {"path": str(root / ("browser-" + name)), "session": "replacement-" + name + "-only-b"}
        for name in ("cached", "reconnect", "active")
    }
    stopped = threading.Event()
    errors = []

    def browser_signals():
        pending_cut = True
        reported = set()
        try:
            while not stopped.wait(.02):
                if pending_cut and cut.exists():
                    pending_cut = False
                    peer.transports[-1].close()
                for name, transition in transitions.items():
                    if name in reported or not Path(transition["path"]).exists():
                        continue
                    reported.add(name)
                    if name == "reconnect":
                        peer.transports[-1].close()
                    script = write_report(home_b, work_b, cli, "CURRENT_B_REPLACEMENT", transition["session"])
                    command = ("./" + script.name + "\n").encode()
                    accepted = bterm.input(target_b["pane_id"], target_b["run_id"], command)
                    assert accepted["accepted_bytes"] == len(command)
        except BaseException as exc:
            errors.append(exc)

    properties = {
        "url": url, "cookie": cookie, "machine": machine, "session": SESSION,
        "transitions": transitions, "textA": TEXT_A, "textB": TEXT_B,
        "a": str(fixtures[0]), "b": str(fixtures[1]),
        "aTarget": target_a, "bTarget": target_b, "spare": spare,
        "cut": str(cut),
        "bRecords": str(home_b / ".claude" / "projects" / "private-fixture"),
    }
    test = Path(__file__).resolve().parents[1] / "web/tests/conversation-summary-browser.mjs"
    runner = threading.Thread(target=browser_signals, daemon=True)
    runner.start()
    try:
        cache = os.environ.get("PLAYWRIGHT_BROWSERS_PATH", str(Path.home() / ".cache/ms-playwright"))
        result = subprocess.run(
            ["/usr/bin/node", str(test)], input=json.dumps(properties), text=True,
            env={"HOME": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8",
                 "PLAYWRIGHT_BROWSERS_PATH": cache, "TMPDIR": str(root)},
            capture_output=True, timeout=120,
        )
        assert not errors, errors
        assert result.returncode == 0, result.stderr
        print(result.stdout.strip())
    finally:
        stopped.set()
        runner.join(5)
        assert not runner.is_alive()


def main():
    ssh.binary = str(Path(sys.argv[1]).resolve(strict=True))
    cli = Path(sys.argv[2]).resolve(strict=True)
    summary = "--summary-runner" in sys.argv[3:]
    summary_vue = "--summary-vue" in sys.argv[3:]
    with tempfile.TemporaryDirectory(prefix='soda-native-conversation-') as temp, ExitStack() as stack:
        root = Path(temp)
        root.chmod(0o700)
        home_a, home_b, work_a, work_b = [root / name for name in ('home-A', 'home-B', 'work-A', 'work-B')]
        for path in (home_a, home_b, work_a, work_b):
            path.mkdir(mode=0o700)
        env = {'TMPDIR': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
        bstate = root / 'B'
        if summary_vue:
            vue_fixtures = root / "vue-fixtures"
            vue_fixtures.mkdir(mode=0o700)
        b_env = dict(env, HOME=str(home_b))
        if summary or summary_vue:
            evidence = summary_fixture(vue_fixtures / "B" if summary_vue else root / "summary-bin")
            if summary_vue:
                (evidence.parent / "mode").write_text("numbered-origin")
            b_env["PATH"] = f"{evidence.parent}:{env['PATH']}"
        b, burl, btoken = stack.enter_context(ssh.server(bstate, b_env, work_b))
        bterm, bpane, brun, bwork = workspace(stack, burl, btoken, work_b)
        btarget = report(bterm, home_b, work_b, cli, TEXT_B, bpane, brun, bwork)
        instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
        peer = ssh.Peer(root, bstate, instance)
        stack.callback(peer.close)
        astate = root / 'A'
        machine = json.loads(ssh.catalog(astate, bstate))["machines"][0]["id"]
        aenv = ssh.ssh_environment(root, dict(env, HOME=str(home_a)), peer)
        if summary_vue:
            a_evidence = summary_fixture(vue_fixtures / "A")
            (a_evidence.parent / "mode").write_text("numbered-origin")
            aenv["PATH"] = f"{a_evidence.parent}:{aenv['PATH']}"
        a, aurl, atoken = stack.enter_context(ssh.server(astate, aenv, work_a))
        aterm, apane, arun, awork = workspace(stack, aurl, atoken, work_a)
        atarget = report(aterm, home_a, work_a, cli, TEXT_A, apane, arun, awork)
        cookie = login(aurl, atoken)
        remote, scope = open_scope(aurl, cookie, instance)
        stack.callback(remote.socket.close)
        observe(remote.request(51, METHOD, btarget), TEXT_B)
        observe(aterm.request(52, METHOD, atarget), TEXT_A)
        assert aterm.request(53, METHOD, btarget).get('error') == {'code': 'agent_not_found'}
        assert remote.request(54, METHOD, atarget).get('error') == {'code': 'agent_not_found'}
        if summary_vue:
            spare_dir = root / "spare"
            spare_dir.mkdir(mode=0o700)
            _, spare, _, _ = workspace(stack, aurl, atoken, spare_dir)
            run_summary_browser(root, aurl, cookie, machine, atarget, btarget, spare,
                                (a_evidence.parent, evidence.parent), peer, bterm, home_b, work_b, cli)
            assert not peer.errors, peer.errors
            return
        if summary:
            observe_summary(remote, btarget, evidence, bstate)
            print('ok OpenSSH summary: generated and cached only the selected B conversation')

        caught = threading.Event()
        release = threading.Event()
        stop_id = 55

        def observe_forward(direction, kind, _channel, payload):
            if direction == 'b' and kind == 11 and TEXT_B.encode() in payload and not caught.is_set():
                caught.set()
                assert release.wait(8), 'stopped reply did not leave the isolated fixture'

        peer.frame_hook = observe_forward
        try:
            remote.send(1, json.dumps({'id': stop_id, 'method': METHOD, 'params': btarget}).encode())
            assert caught.wait(8), 'B prepared a response before the SSH disconnect'
            peer.transports[-1].close()
        finally:
            release.set()
            peer.frame_hook = None
        closed_without_reply(remote, stop_id)
        fresh, generation = open_scope(aurl, cookie, instance, scope['connection_id'])
        stack.callback(fresh.socket.close)
        assert generation['connection_id'] != scope['connection_id']
        observe(fresh.request(56, METHOD, btarget), TEXT_B)
        observe(bterm.request(57, METHOD, btarget), TEXT_B)
        assert not peer.errors and peer.executions >= 2
        ssh.stop_a(a)
        ssh.until(lambda: peer.done == peer.executions or peer.errors)
        assert not peer.errors
        ssh.stop_a(b)
        print('ok isolated OpenSSH: A and B records, stale scope closed before body, fresh B context')


if __name__ == '__main__':
    main()
