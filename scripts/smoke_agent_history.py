"""Exercise session listing and owned resume across an isolated OpenSSH link."""
from contextlib import ExitStack
import json
from pathlib import Path
import sys
import tempfile
import threading
import uuid

from machine_question_fixture import workspace
from native_ws import WebSocket
from smoke_agent_conversation import closed_without_reply, login, open_scope
import smoke_machine_ssh as ssh


SESSION = 'native-history-same-id'


def setup(root, label):
    home = root / f'home-{label}'
    base = root / f'base-{label}'
    prior = root / f'prior-{label}'
    project = root / f'project-{label}'
    bin_dir = home / 'bin'
    records = home / '.claude/projects/isolated'
    for path in (bin_dir, records, base, prior, project):
        path.mkdir(mode=0o700, parents=True)
    (records / (SESSION + '.jsonl')).write_text(json.dumps({
        'sessionId': SESSION, 'cwd': str(prior),
        'message': {'role': 'user', 'content': f'ISOLATED_HISTORY_{label}'},
    }) + '\n')
    engine = bin_dir / 'claude'
    engine.write_text(r"""#!/usr/bin/python3
import json
import os
from pathlib import Path
import sys

value = {'cwd': os.getcwd(), 'args': sys.argv[1:],
         'pane': os.environ['SODA_PANE_ID'], 'run': os.environ['SODA_PANE_RUN_ID']}
with Path('resume-receipt.jsonl').open('a') as output:
    output.write(json.dumps(value) + '\n')
os.execv('/bin/cat', ['cat'])
""")
    engine.chmod(0o700)
    env = {'HOME': str(home), 'PATH': f'{bin_dir}:/usr/bin:/bin',
           'TMPDIR': str(root), 'LANG': 'C.UTF-8'}
    return base, prior, project, env


def configure_project(url, token, workspace_id, project):
    cookie = login(url, token)
    socket = WebSocket(url, cookie.split('=', 1)[1])
    try:
        headers = {'soda-connection-id': socket.connection}

        def app(route, body, expected=200):
            status, _, result = ssh.http(url, 'POST', f'/api/v1/apps/{route}', body, cookie, headers)
            assert status == expected, (route, status, result)
            return result

        catalogue = app('catalog', {'workspace_id': workspace_id})
        operation = str(uuid.uuid4())
        app('change', {
            'operation_id': operation, 'expected_revision': catalogue['source_revision'],
            'change': {'kind': 'set_project', 'workspace_id': workspace_id, 'project_dir': str(project)},
        }, 202)

        def applied():
            result = app('operation', {'operation_id': operation})
            assert result['status'] not in ('rejected', 'uncertain'), result
            return result['status'] == 'succeeded' and result['effect'] == 'applied'

        ssh.until(applied)
    finally:
        socket.close()


def observed_list(socket, id_, label, prior):
    result = socket.request(id_, 'agent_sessions', {'kind': 'claude', 'query': 'isolated_history'})
    assert 'result' in result, result.get('error')
    sessions = result['result']['sessions']
    assert len(sessions) == 1, sessions
    assert sessions[0]['title'] == f'ISOLATED_HISTORY_{label}'
    assert sessions[0]['cwd'] == str(prior)
    assert sessions[0]['session_id'] == SESSION


def target(workspace_id, pane, run):
    return {'workspace_id': workspace_id, 'pane_id': pane, 'run_id': run,
            'kind': 'claude', 'session_id': SESSION}


def observe_retired_scope(url, cookie, scope):
    path = f"/api/v1/machine-channels/{scope['scope_id']}/ws/{scope['connection_id']}"
    headers = {
        'Connection': 'Upgrade', 'Upgrade': 'websocket',
        'Origin': url, 'Sec-WebSocket-Version': '13',
        'Sec-WebSocket-Key': 'MDEyMzQ1Njc4OWFiY2RlZg==',
        'Sec-WebSocket-Protocol': 'soda.v1',
    }
    status, _, response = ssh.http(url, 'GET', path, cookie=cookie, extra_headers=headers)
    assert status in (401, 404, 409), (status, response)
    assert 'result' not in response


def observed_resume(socket, id_, params, work):
    reply = socket.request(id_, 'agent_resume', params)
    assert 'result' in reply, reply.get('error')
    resumed = reply['result']
    assert resumed['workspace_id'] == params['workspace_id']
    assert resumed['pane_id'] != params['pane_id'] and resumed['run_id'] != params['run_id']
    marker = work / 'resume-receipt.jsonl'
    ssh.until(lambda: marker.exists() and marker.read_text().endswith('\n'))
    actual = [json.loads(line) for line in marker.read_text().splitlines()]
    assert actual == [{'cwd': str(work), 'args': ['--resume', SESSION],
                       'pane': resumed['pane_id'], 'run': resumed['run_id']}]


def main():
    ssh.binary = str(Path(sys.argv[1]).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix='soda-native-history-') as temp, ExitStack() as stack:
        root = Path(temp)
        base_a, prior_a, project_a, env_a = setup(root, 'A')
        base_b, prior_b, project_b, env_b = setup(root, 'B')
        bstate = root / 'B'
        b, burl, btoken = stack.enter_context(ssh.server(bstate, env_b, base_b))
        bterm, bpane, brun, bwork = workspace(stack, burl, btoken, base_b)
        configure_project(burl, btoken, bwork, project_b)
        btarget = target(bwork, bpane, brun)
        instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
        peer = ssh.Peer(root, bstate, instance)
        stack.callback(peer.close)
        astate = root / 'A'
        ssh.catalog(astate, bstate)
        aenv = ssh.ssh_environment(root, env_a, peer)
        aenv['PATH'] = f"{root / 'bin'}:{env_a['PATH']}"
        a, url, token = stack.enter_context(ssh.server(astate, aenv, base_a))
        alocal, apane, arun, awork = workspace(stack, url, token, base_a)
        configure_project(url, token, awork, project_a)
        atarget = target(awork, apane, arun)
        cookie = login(url, token)
        remote, scope = open_scope(url, cookie, instance)
        stack.callback(remote.socket.close)
        observed_list(alocal, 40, 'A', prior_a)
        observed_list(remote, 41, 'B', prior_b)
        assert alocal.request(42, 'agent_resume', btarget).get('error') == {'code': 'agent_not_found'}
        assert remote.request(43, 'agent_resume', atarget).get('error') == {'code': 'agent_not_found'}
        observed_resume(alocal, 44, atarget, project_a)
        observed_resume(remote, 45, btarget, project_b)
        assert all(not (path / 'resume-receipt.jsonl').exists()
                   for path in (base_a, prior_a, base_b, prior_b))

        caught = threading.Event()
        release = threading.Event()
        pending = 46

        def hold(direction, kind, _channel, payload):
            if direction == 'b' and kind == 11 and b'ISOLATED_HISTORY_B' in payload and not caught.is_set():
                caught.set()
                assert release.wait(8), 'isolated history reply was not released'

        peer.frame_hook = hold
        try:
            remote.send(1, json.dumps({'id': pending, 'method': 'agent_sessions'}).encode())
            assert caught.wait(8), 'B prepared the real history page'
            peer.transports[-1].close()
        finally:
            release.set()
            peer.frame_hook = None
        closed_without_reply(remote, pending)

        next_socket, latest = open_scope(url, cookie, instance, scope['connection_id'])
        stack.callback(next_socket.socket.close)
        assert latest['connection_id'] != scope['connection_id']
        observe_retired_scope(url, cookie, scope)
        observed_list(next_socket, 47, 'B', prior_b)
        observed_list(bterm, 48, 'B', prior_b)
        assert len((project_b / 'resume-receipt.jsonl').read_text().splitlines()) == 1
        assert not peer.errors and peer.executions >= 2
        ssh.stop_a(a)
        ssh.until(lambda: peer.done == peer.executions or peer.errors)
        assert not peer.errors
        ssh.stop_a(b)
        print('ok isolated OpenSSH: distinct history, actual A/B PTY argv, retired listing, current B list')


if __name__ == '__main__':
    main()
