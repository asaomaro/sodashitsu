#!/usr/bin/env python3
"""Private real-server start: real shell quoting and emulated shell interruption guard."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile
import uuid

from smoke_agent_graph_links import wait_for
from smoke_operator_requests import call, login, server, setup_screen

CLI = Path(sys.argv[2]).resolve(strict=True)
CHILDREN = []


def start_cli(url, cookie, pane, *argv):
    env = {'PATH': os.defpath, 'LANG': 'C.UTF-8', 'SODA_SESSION': cookie.split('=', 1)[1]}
    child = subprocess.Popen([str(CLI), 'agent', 'start', pane, '--engine', 'codex',
                              '--url', url, '--timeout', '12000', '--', *argv],
                             env=env, stdin=subprocess.DEVNULL,
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    CHILDREN.append(child)
    return child


def result(child, code):
    out, err = child.communicate(timeout=18)
    diagnostic = (child.returncode, out, err)
    assert child.returncode == code and not err and len(out.splitlines()) == 1, diagnostic
    return json.loads(out)


def alive(child, label):
    if child.poll() is not None:
        out, err = child.communicate()
        raise AssertionError((label, child.returncode, out, err))
    return True


def create(url, cookie, root, shell):
    created = call(url, '/api/v1/workspaces', {'cwd': str(root), 'shell': str(shell)},
                   cookie=cookie, expected=201)[1]
    pane = created['pane_id']
    run = call(url, f'/api/v1/panes/{pane}/status', cookie=cookie)[1]['run_id']
    assert run
    return created['workspace_id'], pane, run


def fixture(root):
    private_bin = root / 'bin'
    private_bin.mkdir(mode=0o700)
    runtime = root / 'runtime'
    runtime.mkdir(mode=0o700)
    interpreter = runtime / 'codex'
    shutil.copyfile('/usr/bin/python3', interpreter)
    interpreter.chmod(0o700)
    program = root / 'agent.py'
    program.write_text('''import json, os, sys, time\nfrom pathlib import Path\np = Path(os.environ["START_ARGV_LOG"])\nwith p.open("a") as f:\n    f.write(json.dumps(sys.argv[1:]) + "\\n")\n    f.flush()\nos.write(1, "\\x1b[2J\\x1b[22;1H› \\x1b[23;1H  ? for shortcuts\\x1b[22;3H".encode())\nwhile True: time.sleep(1)\n''')
    launcher = private_bin / 'codex'
    launcher.write_text('#!/bin/sh\nexec ' + shlex.join([str(interpreter), str(program)]) + ' "$@"\n')
    launcher.chmod(0o700)
    receiver = runtime / 'bash'
    shutil.copyfile('/usr/bin/python3', receiver)
    receiver.chmod(0o700)
    raw = root / 'receiver.py'
    raw.write_text('''import os, tty\nfrom pathlib import Path\ntty.setraw(0)\np = Path(os.environ["START_RAW_BYTES"])\nwith p.open("wb", buffering=0) as f:\n    while True:\n        b = os.read(0, 4096)\n        if not b: break\n        f.write(b)\n''')
    shell = root / 'guard-shell'
    shell.write_text('#!/bin/sh\nexec ' + shlex.join([str(receiver), str(raw)]) + '\n')
    shell.chmod(0o700)
    return private_bin, shell


def exercise(root):
    private_bin, guard_shell = fixture(root)
    argv_log = root / 'argv.jsonl'
    raw_bytes = root / 'raw-bytes'
    project = root / 'project'
    project.mkdir(mode=0o700)
    child_env = {'TMPDIR': str(root), 'START_ARGV_LOG': str(argv_log),
                 'START_RAW_BYTES': str(raw_bytes), 'XDG_CONFIG_HOME': str(root / 'config'),
                 'XDG_DATA_HOME': str(root / 'data'), 'XDG_CACHE_HOME': str(root / 'cache')}
    with server(root, search_path=str(private_bin) + ':' + os.defpath,
                child_test_environment=child_env) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        ws = setup_screen(stack, url, cookie)
        workspace, pane, run = create(url, cookie, project, '/bin/bash')
        # Echoed command text cannot contain the literal marker; seeing it proves
        # the actual shell has processed the setup command and is accepting input.
        setup = b"printf '\\123\\117\\104\\101\\137\\122\\105\\101\\104\\131\\n'\r"
        assert ws.input(pane, run, setup)['accepted_bytes'] == len(setup)
        def screen_ready():
            info = call(url, f'/api/v1/panes/{pane}', cookie=cookie)[1]
            return 'SODA_READY' in '\n'.join(info['terminal']['screen'])
        wait_for(screen_ready)
        dirty = ('touch ' + shlex.quote(str(root / 'dirty-command'))).encode()
        assert ws.input(pane, run, dirty)['accepted_bytes'] == len(dirty)
        argv = ['', "a'b $HOME", 'semi;colon', 'two words', '日本語']
        child = start_cli(url, cookie, pane, *argv)
        started = result(child, 0)
        assert started['target'] == dict(workspace_id=workspace, pane_id=pane, run_id=run), started
        assert started['engine'] == 'codex', started
        assert started['interrupt']['write'] == {'outcome': 'written', 'bytes': 1}, started
        assert started['command']['write']['outcome'] == 'written', started
        assert started['command']['write']['bytes'] == started['command']['expected_bytes'], started
        observation = started['readiness']['observation']
        assert started['readiness']['status'] == 'ready', started
        assert observation['run_id'] == run and observation['agent']['kind'] == 'codex', started
        assert observation['agent']['state'] == 'idle', started
        agent_id = observation['agent']['id']
        assert str(uuid.UUID(agent_id)) == agent_id
        def same_agent():
            status, value, _ = call(url, '/api/v1/agents/observe',
                                    dict(workspace_id=workspace, pane_id=pane, run_id=run),
                                    cookie=cookie, expected=None)
            if status == 429:
                return False
            assert status == 200, (status, value)
            assert value['status'] == 'observed' and value['agent']['id'] == agent_id, value
            return True
        wait_for(same_agent)
        assert [json.loads(line) for line in argv_log.read_text().splitlines()] == [argv]
        assert not (root / 'dirty-command').exists()
        # Starting again while the fake agent owns the foreground must never
        # send either phase or invoke the executable a second time.
        busy = result(start_cli(url, cookie, pane, *argv), 1)
        assert busy['interrupt']['write']['outcome'] == 'unwritten', busy
        assert busy['command']['write']['outcome'] == 'unwritten', busy
        assert busy['readiness']['status'] == 'not_started', busy
        assert [json.loads(line) for line in argv_log.read_text().splitlines()] == [argv]

        # For this guard only, a raw receiver has an executable named bash, so
        # it satisfies the same owned-root foreground check and records Ctrl+C
        # physically. This does not test shell line editing (the case above does).
        _, guarded, guarded_run = create(url, cookie, project, guard_shell)
        wait_for(raw_bytes.exists)
        pending = start_cli(url, cookie, guarded, 'must-not-start')
        def interrupt_received():
            alive(pending, 'guard CLI exited before interrupt was observed')
            return b'\x03' in raw_bytes.read_bytes()
        wait_for(interrupt_received)
        manual = b'MANUAL'
        assert ws.input(guarded, guarded_run, manual)['accepted_bytes'] == len(manual)
        guarded_result = result(pending, 1)
        assert guarded_result['interrupt'] == {'expected_bytes': 1, 'write': {'outcome': 'written', 'bytes': 1}}, guarded_result
        assert guarded_result['command'] == {'expected_bytes': None, 'write': {'outcome': 'unwritten'}}, guarded_result
        assert guarded_result['readiness']['status'] == 'not_started', guarded_result
        wait_for(lambda: manual in raw_bytes.read_bytes())
        assert raw_bytes.read_bytes() == b'\x03' + manual, raw_bytes.read_bytes()
        assert [json.loads(line) for line in argv_log.read_text().splitlines()] == [argv]
        print('ok agent start: real shell argv/line edit/ready, busy refusal; raw emulated shell interrupt/manual guard')


if __name__ == '__main__':
    assert len(sys.argv) == 3, 'pass absolute paths to soda and sodactl'
    try:
        with tempfile.TemporaryDirectory(prefix='soda-agent-start-') as temporary:
            exercise(Path(temporary))
    finally:
        for child in CHILDREN:
            if child.poll() is None:
                child.kill()
            child.communicate(timeout=5)
