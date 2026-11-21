"""Observe additional foreground agents through isolated PTYs and real OpenSSH."""
from contextlib import closing
import json
from pathlib import Path
import shlex
import shutil
import sys
import time
import uuid

from native_ws import WebSocket
from smoke_agent_conversation import login, open_scope
from smoke_agent_history import observe_retired_scope
from smoke_agent_import import session_pair, stop_servers
import smoke_machine_ssh as ssh


READY = 'PRIVATE_OBSERVATION_FIXTURE_READY'
SCREENS = {
    'bob': ('⠇ 処理中… (Enter to steer)', '────────────', '❯ 入力', '────────────'),
    'copilot': ('◎ Working esc edit prompt',),
    'agy': ('Do you trust the contents of this project?', 'Yes, I trust this folder', 'No, exit'),
    'muse': ('❯',),
    'cursor': ('ctrl+c to stop',),
}
STATE = {'bob': 'working', 'copilot': 'working', 'agy': 'blocked',
         'muse': 'idle', 'grok': 'working', 'cursor': 'working'}


def pane_status(url, cookie, pane):
    status, _, reply = ssh.http(url, 'GET', f'/api/v1/panes/{pane}/status', cookie=cookie)
    assert status == 200, (status, reply)
    return reply


def boot(url, cookie, root, name, argv, mask=None):
    directory = root / name
    directory.mkdir(mode=0o700)
    shell = directory / 'shell'
    args = shlex.join(map(str, argv))
    command = f'exec -a {shlex.quote(mask)} {args}' if mask else f'exec {args}'
    shell.write_text('#!/bin/bash\n/usr/bin/stty -echo -icanon\n' + command + '\n')
    shell.chmod(0o700)
    status, _, created = ssh.http(url, 'POST', '/api/v1/workspaces', {
        'cwd': str(directory), 'shell': str(shell),
    }, cookie)
    assert status == 201, (status, created)
    pane = pane_status(url, cookie, created['pane_id'])
    assert pane['run_id']
    return {'workspace_id': created['workspace_id'], 'pane_id': created['pane_id'],
            'run_id': pane['run_id']}


def start_named(url, cookie, root, kind):
    program = root / kind
    shutil.copyfile('/bin/cat', program)
    program.chmod(0o700)
    return boot(url, cookie, root, 'project-' + kind, [program])


def observe(url, cookie, target, scope=None):
    endpoint = '/api/v1/agents/observe'
    headers = None
    if scope:
        endpoint = f"/api/v1/machine-channels/{scope['scope_id']}" + endpoint
        headers = {'soda-machine-connection-id': scope['connection_id']}
    status, _, reply = ssh.http(url, 'POST', endpoint, target, cookie, headers)
    return status, reply


def check_observation(value, target):
    assert set(value) == {'version', 'workspace_id', 'pane_id', 'run_id', 'observed_at',
                          'expires_at', 'status', 'agent'}
    assert value['version'] == 1
    assert {key: value[key] for key in target} == target
    assert 0 < value['observed_at'] < value['expires_at'] < 2**53
    assert value['expires_at'] - value['observed_at'] == 5000
    if value['agent'] is not None:
        agent = value['agent']
        assert set(agent) == {'id', 'kind', 'state', 'evidence'}
        assert agent['id'] == str(uuid.UUID(agent['id']))
        assert agent['id'] not in target.values()
    raw = json.dumps(value, ensure_ascii=False)
    assert READY not in raw and 'Action Required' not in raw and '処理中' not in raw


def wait_for(url, cookie, target, kind, expected, scope=None):
    deadline = time.monotonic() + 7
    while True:
        status, value = observe(url, cookie, target, scope)
        if status == 200:
            check_observation(value, target)
            agent = value['agent']
            if kind is None and value['status'] == 'unrecognized':
                assert agent is None
                return None
            if agent and agent['kind'] == kind and agent['state'] == expected:
                assert value['status'] == 'observed'
                assert agent['evidence'] == ('none' if expected == 'unknown' else 'screen_' + expected)
                return agent['id']
        else:
            assert status == 429, (status, value)
        assert time.monotonic() < deadline, (kind, expected, status, value)
        time.sleep(.26)


def with_socket(url, cookie):
    return WebSocket(url, cookie.split('=', 1)[1])


def output(socket, target, text):
    data = text.encode()
    result = socket.input(target['pane_id'], target['run_id'], data)
    assert result['accepted_bytes'] == len(data), result


def terminal_view(url, cookie, target):
    pane = target['pane_id']
    status, _, info = ssh.http(url, 'GET', f'/api/v1/panes/{pane}', cookie=cookie)
    assert status == 200 and info['terminal'] is not None, (status, info)
    return info['terminal']


def screen(socket, target, kind):
    if kind == 'grok':
        output(socket, target, '\x1b[1;1H\x1b]9;4;1;-1\x07')
        return
    rows = ''.join(f'\x1b[999;1H\x1b[{offset}A{line}'
                   for offset, line in zip(range(10, 0, -1), SCREENS[kind]))
    output(socket, target, '\x1b[2J' + rows + '\x1b[999;1H')


def restart(url, cookie, socket, target):
    route = f"/api/v1/panes/{target['pane_id']}"
    status, _, stopped = ssh.http(url, 'POST', route + '/stop', cookie=cookie, extra_headers={
        'soda-connection-id': socket.connection, 'soda-run-id': target['run_id'],
    })
    assert status == 200, (status, stopped)
    status, _, started = ssh.http(url, 'POST', route + '/start', cookie=cookie)
    assert status == 200, (status, started)
    run = pane_status(url, cookie, target['pane_id'])['run_id']
    assert run and run != target['run_id']
    return dict(target, run_id=run)


def local(pair):
    root = pair.project_a
    socket = with_socket(pair.url, pair.cookie)
    try:
        for kind, state in STATE.items():
            target = start_named(pair.url, pair.cookie, root, kind)
            identity = wait_for(pair.url, pair.cookie, target, kind, 'unknown')
            screen(socket, target, kind)
            assert wait_for(pair.url, pair.cookie, target, kind, state) == identity
            if kind == 'grok':
                assert terminal_view(pair.url, pair.cookie, target)['rows'] > 24
                marker = 'PRIVATE_WRAP_END'
                output(socket, target, '\x1b[999;1H\x1b[8A' + 'x' * 300 + marker + '\x1b[999;1H')
                ssh.until(lambda: any(marker in row for row in terminal_view(
                    pair.url, pair.cookie, target)['screen']), 4)
                assert wait_for(pair.url, pair.cookie, target, kind, state) == identity
            if kind == 'muse':
                fresh = restart(pair.url, pair.cookie, socket, target)
                assert observe(pair.url, pair.cookie, target) == (409, {'error': {'code': 'agent_changed'}})
                new_identity = wait_for(pair.url, pair.cookie, fresh, kind, 'unknown')
                assert new_identity != identity
                screen(socket, fresh, kind)
                assert wait_for(pair.url, pair.cookie, fresh, kind, state) == new_identity
    finally:
        socket.socket.close()
    print('ok additional observation: six native PTYs, current screen states and new Muse run')


def actual_node(pair):
    root = pair.project_a
    node_path = shutil.which('node')
    assert node_path is not None, 'the Bob and Cursor wrapper fixtures require Node.js'
    node = Path(node_path).resolve(strict=True)
    content = f"process.stdout.write('{READY}'); setInterval(() => {{}}, 1000);"
    bob = root / 'bin/bob'
    bob.parent.mkdir(mode=0o700)
    bob.write_text(content)
    cursor = root / 'cursor-agent/versions/v-test/index.js'
    cursor.parent.mkdir(mode=0o700, parents=True)
    cursor.write_text(content)
    bundle = cursor.with_name('node')
    shutil.copy2(node, bundle)
    irrelevant = root / 'unrelated.js'
    irrelevant.write_text(content)
    for index, (argv, kind, mask) in enumerate([
        ([node, bob, '--model', 'fixture'], 'bob', None),
        ([bundle, cursor], 'cursor', None),
        ([bundle, '--use-system-ca', cursor], 'cursor', str(root / 'bin/cursor-agent')),
        ([node, irrelevant, bob], None, None),
        ([node, '--eval', content, bob], None, None),
        ([node, cursor], None, 'cursor-agent'),
    ]):
        target = boot(pair.url, pair.cookie, root, f'node-case-{index}', argv, mask)

        ssh.until(lambda: any(READY in row for row in terminal_view(
            pair.url, pair.cookie, target)['screen']), 6)
        wait_for(pair.url, pair.cookie, target, kind, 'unknown')
    print('ok additional observation: real Node wrappers and unrelated arguments')


def remote(pair):
    cookie = login(pair.burl, pair.btoken)
    socket = with_socket(pair.burl, cookie)
    try:
        targets = {}
        for kind in ('copilot', 'grok'):
            target = start_named(pair.burl, cookie, pair.project_b, kind)
            targets[kind] = target
            wait_for(pair.url, pair.cookie, target, kind, 'unknown', pair.scope)
            screen(socket, target, kind)
            wait_for(pair.url, pair.cookie, target, kind, 'working', pair.scope)
        pair.peer.transports[-1].close()
        renewed, scope = open_scope(pair.url, pair.cookie, pair.instance, pair.scope['connection_id'])
        with closing(renewed.socket):
            observe_retired_scope(pair.url, pair.cookie, pair.scope)
            for kind, target in targets.items():
                status, reply = observe(pair.url, pair.cookie, target, pair.scope)
                assert status in (401, 404, 409) and 'agent' not in reply, (status, reply)
                wait_for(pair.url, pair.cookie, target, kind, 'working', scope)
    finally:
        socket.socket.close()
    print('ok additional observation: real OpenSSH Copilot and Grok, retired scope refused')


if __name__ == '__main__':
    if len(sys.argv) != 2:
        raise SystemExit('usage: smoke_agent_extra_detection.py PATH_TO_SODA')
    ssh.binary = str(Path(sys.argv[1]).resolve(strict=True))
    with session_pair() as pair:
        local(pair)
        actual_node(pair)
        remote(pair)
        stop_servers(pair, None)
