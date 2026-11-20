"""Verify the isolated A/OpenSSH/B route with both live extension SDKs."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
from threading import Barrier
import uuid

from native_bridge_fixture import Bridge
from native_ws import WebSocket
import smoke_machine_ssh as ssh

PUBLIC = '/api/v1/work/machine-extension-operator-requests'
PRIVATE = '/api/v1/internal/work/extension-operator-requests'
LAUNCH = '/api/v1/work/machine-operator-launch'
SDK_DIR = Path(__file__).resolve().parents[1] / 'packages/extension-sdk'


def login(url, token):
    status, headers, _ = ssh.http(url, 'POST', '/api/v1/login', {'token': token})
    assert status == 200
    return headers['set-cookie'].split(';', 1)[0]


def status_paths(root):
    return {kind: (root / f'{kind}-status.request', root / f'{kind}-status.json') for kind in ('rust', 'node')}


def seed(state, env, root, project, rust, node, observe=False, claude=False):
    state.mkdir(mode=0o700)
    receipts = {kind: root / f'{kind}-receipts.json' for kind in ('rust', 'node')}
    entries = [
        {'id': kind, 'allow': ['agent-start'], 'execution': execution,
         'main_view': {'title': kind, 'display': 'main', 'requires_project': True}}
        for kind, execution in [
            ('rust', {'kind': 'native', 'program': rust,
                      'args': ['user:rust', 'task.md', str(receipts['rust'])]}),
            ('node', {'kind': 'javascript', 'node': node,
                      'script': str(SDK_DIR / 'examples/operator-request.mjs'),
                      'args': ['user:node', 'task.md', str(receipts['node'])]}),
        ]
    ]
    if observe:
        for entry in entries:
            entry['execution']['args'].extend(str(path) for path in status_paths(root)[entry['id']])
    if claude:
        for entry in entries:
            entry['execution']['args'].append('--claude')
    config = state / 'extensions.json'
    config.write_text(json.dumps({'schema_version': 1, 'extensions': entries}))
    config.chmod(0o600)

    with ssh.server(state, env, root) as (server, url, token):
        cookie = login(url, token)
        status, _, created = ssh.http(url, 'POST', '/api/v1/workspaces',
                                      {'cwd': str(project), 'shell': '/bin/cat'}, cookie)
        assert status == 201
        workspace = created['workspace_id']
        screen = WebSocket(url, cookie.split('=', 1)[1])
        try:
            headers = {'Soda-Connection-Id': screen.connection}

            def app(route, body, expected=200):
                status, _, reply = ssh.http(url, 'POST', f'/api/v1/apps/{route}', body, cookie, headers)
                assert status == expected, (route, status)
                return reply

            def change(change):
                revision = app('catalog', {'workspace_id': workspace})['source_revision']
                operation = str(uuid.uuid4())
                app('change', {'operation_id': operation, 'expected_revision': revision,
                               'change': change}, 202)

                def succeeded():
                    result = app('operation', {'operation_id': operation})
                    assert result['status'] not in ('rejected', 'uncertain')
                    return result['status'] == 'succeeded' and result['effect'] == 'applied'

                ssh.until(succeeded)

            change({'kind': 'set_project', 'workspace_id': workspace, 'project_dir': str(project)})
            ssh.until(lambda: len(app('catalog', {'workspace_id': workspace})['candidates']) == 2)
            kinds = ['rust', 'node', 'rust', 'node', 'rust']
            if observe:
                kinds.extend(['node', 'rust', 'node'])
            for kind in kinds:
                catalogue = app('catalog', {'workspace_id': workspace})
                selection = next(entry['selection'] for entry in catalogue['candidates']
                                 if entry['selection']['extension_key'] == f'user:{kind}')
                change({'kind': 'create', 'workspace_id': workspace, 'selection': selection})
        finally:
            screen.socket.close()
        server.send_signal(signal.SIGTERM)
        assert server.wait(timeout=15) == 0 and server.stderr.read() == b''
    for path in receipts.values():
        path.unlink(missing_ok=True)
    if observe:
        for paths in status_paths(root).values():
            for path in paths:
                path.unlink(missing_ok=True)
    return workspace, receipts, token


@contextmanager
def raw_link(peer, env, root):
    with subprocess.Popen(
        ['/usr/bin/ssh', '-F', str(peer.config), '-T', '-o', 'BatchMode=yes', 'fixture', 'soda', 'bridge'],
        cwd=root, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        bufsize=0,
    ) as process:
        try:
            yield Bridge(process, peer.state)
            process.stdin.close()
            result = process.wait(timeout=12)
            diagnostic = process.stderr.read()
            assert result == 0 and diagnostic in (
                b'', b'Connection to 127.0.0.1 closed by remote host.\r\n',
            ), 'isolated OpenSSH link did not close cleanly'
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=5)


def private(bridge, realm, payload, status):
    reply = bridge.http(realm, PRIVATE, 'POST', payload, kind='operator-requests',
                        max_reply=416 * 1024 + 2048)
    headers, divider, body = reply.partition(b'\r\n\r\n')
    assert divider and headers.split(b' ', 2)[1] == str(status).encode()
    assert b'cache-control: no-store' in headers.lower() and b'set-cookie' not in headers.lower()
    return json.loads(body)


def install_engine(root, observe_input=False):
    engine = root / 'bin' / 'codex'
    command = ['/usr/bin/tee', '-a', 'engine-inputs'] if observe_input else ['/bin/cat']
    engine.write_text('''#!/usr/bin/python3
import hashlib, json, os, sys
with open('engine-starts', 'a') as marker:
    marker.write(json.dumps({'argv': len(sys.argv) - 1,
                             'instruction': hashlib.sha256(sys.argv[-1].split('\\n\\n', 1)[1].encode()).hexdigest(),
                             'terminal': os.isatty(0) and os.isatty(1),
                             'pane': os.environ['SODA_PANE_ID'],
                             'run': os.environ['SODA_PANE_RUN_ID']}) + '\\n')
''' + f'os.execv({command[0]!r}, {command!r})\n')
    engine.chmod(0o700)
    return engine


def launch_rows(url, cookie, selection, rows, missing, marker, instruction, state, engine, trace, queued):
    expected = hashlib.sha256(instruction.encode()).hexdigest()
    screen = WebSocket(url, cookie.split('=', 1)[1])
    other = WebSocket(url, cookie.split('=', 1)[1])
    headers = {'Soda-Connection-Id': screen.connection}

    def post(body, code, grant=headers):
        status, _, reply = ssh.http(url, 'POST', LAUNCH, body, cookie, grant)
        assert status == code, (status, reply)
        return reply

    def launched(result):
        assert result['state'] not in ('failed', 'unknown'), result
        return result['state'] == 'launched'

    def starts():
        try:
            return [json.loads(line) for line in marker.read_text().splitlines()]
        except (FileNotFoundError, json.JSONDecodeError):
            return []

    locations = []
    try:
        for index, row in enumerate(rows):
            payload = dict(selection, action='launch', request_id=row['request_id'], operation_id=str(uuid.uuid4()))
            post(dict(payload, connection_id=str(uuid.uuid4())), 409)
            opened = trace.operator_channels_opened
            barrier = Barrier(2)
            approvals = [payload, dict(payload, operation_id=str(uuid.uuid4()))]

            def approve(candidate):
                barrier.wait(timeout=5)
                code, _, result = ssh.http(url, 'POST', LAUNCH, candidate, cookie, headers)
                return code, result, candidate

            with ThreadPoolExecutor(max_workers=2) as workers:
                results = sorted(workers.map(approve, approvals), key=lambda item: item[0])
            assert [entry[0] for entry in results] == [202, 409], results
            _, accepted, payload = results[0]
            assert accepted['state'] == 'accepted'
            status = {'action': 'status', 'operation_id': payload['operation_id']}
            post(status, 404, {'Soda-Connection-Id': other.connection})
            ssh.until(lambda: launched(post(status, 200)))
            receipt = post(status, 200)
            ssh.until(lambda: trace.operator_channels_opened >= opened + 3)
            assert trace.operator_channels_opened == opened + 3, 'one B Claim, one B Check and one B Finish'
            assert set(receipt) == {'state', 'request_id', 'operation_id', 'location'}
            assert post(payload, 202) == receipt
            location = receipt['location']
            assert location['workspace_id'] != selection['workspace_id']
            locations.append(location)
            pane = f"/api/v1/panes/{location['pane_id']}"
            code, _, running = ssh.http(url, 'GET', pane + '/status', cookie=cookie)
            assert code == 200 and running['run_id'] == location['run_id']
            ssh.until(lambda: len(starts()) >= len(locations))
            assert starts()[-1] == {'argv': 5, 'instruction': expected, 'terminal': True,
                                   'pane': location['pane_id'], 'run': location['run_id']}
            assert queued(index, row)['state'] == 'queued'
            assert trace.operator_channels_opened == opened + 3
            assert (marker.parent / 'engine-inputs').stat().st_size == 0
            assert ssh.http(url, 'POST', pane + '/stop', cookie=cookie, extra_headers={
                **headers, 'Soda-Run-Id': location['run_id'],
            })[0] == 200
        assert len(starts()) == len(rows)
        assert marker.parent.stat().st_mode & 0o777 == 0o700
        saved = (state / 'session.json').read_text()
        assert all(row['request_id'] not in saved for row in rows)
        assert '最初の指示' not in saved and str(marker.parent) in saved
        engine.unlink()
        for row in missing:
            unavailable = dict(selection, action='launch', request_id=row['request_id'],
                               operation_id=str(uuid.uuid4()))
            query = {'action': 'status', 'operation_id': unavailable['operation_id']}
            opened = trace.operator_channels_opened
            post(unavailable, 202)
            failure = {}

            def failed():
                failure.update(post(query, 200))
                assert failure['state'] not in ('launched', 'unknown'), failure
                return failure['state'] == 'failed'

            ssh.until(failed)
            assert failure == {'operation_id': query['operation_id'], 'request_id': row['request_id'],
                               'state': 'failed', 'failure': 'engine_unavailable'}
            assert post(unavailable, 202) == failure
            post(dict(unavailable, operation_id=str(uuid.uuid4())), 409)
            ssh.until(lambda: trace.operator_channels_opened >= opened + 2)
            assert trace.operator_channels_opened == opened + 2, 'one B Claim and one B Finish'
        assert (state / 'session.json').read_text() == saved and len(starts()) == len(rows)
        screen.close()
        ssh.until(lambda: ssh.http(url, 'POST', LAUNCH, status, cookie, headers)[0] == 401)
        return locations, status
    finally:
        screen.socket.close()
        other.close()


def check_restored(url, cookie, locations, status, marker):
    screen = WebSocket(url, cookie.split('=', 1)[1])
    try:
        headers = {'Soda-Connection-Id': screen.connection}
        assert ssh.http(url, 'POST', LAUNCH, status, cookie, headers)[0] == 404
        for location in locations:
            pane = f"/api/v1/panes/{location['pane_id']}"
            code, _, restored = ssh.http(url, 'GET', pane + '/status', cookie=cookie)
            assert code == 200 and restored['run_id'] is None
            assert ssh.http(url, 'POST', pane + '/start', cookie=cookie)[0] == 200
            code, _, running = ssh.http(url, 'GET', pane + '/status', cookie=cookie)
            assert code == 200 and running['run_id'] != location['run_id']
            assert os.path.samefile(f"/proc/{running['pid']}/exe", '/bin/sh')
            assert ssh.http(url, 'POST', pane + '/stop', cookie=cookie, extra_headers={
                **headers, 'Soda-Run-Id': running['run_id'],
            })[0] == 200
        assert len(marker.read_text().splitlines()) == len(locations)
    finally:
        screen.close()


def extension_query(root, kind, command=''):
    trigger, output = status_paths(root)[kind]
    output.unlink(missing_ok=True)
    temporary = trigger.with_name(trigger.name + '.pending')
    with temporary.open('x') as handle:
        handle.write(command)
    temporary.replace(trigger)
    ssh.until(output.is_file)
    return json.loads(output.read_text())


def check_extension_results(root, candidates, missing):
    def statuses(kind, request_id=None):
        return {row['request_id']: row for row in extension_query(root, kind, request_id or '')}

    def terminal():
        for kind, launched, unavailable in zip(('rust', 'node'), candidates, missing, strict=True):
            rows = statuses(kind)
            if (rows[launched['request_id']] != dict(launched, state='launched')
                    or rows[unavailable['request_id']] != dict(unavailable, state='failed', failure='engine_unavailable')):
                return False
        return True

    ssh.until(terminal, 15)
    for kind, foreign in zip(('rust', 'node'), reversed(candidates), strict=True):
        request_id = foreign['request_id']
        assert statuses(kind, request_id) == {request_id: {'request_id': request_id, 'error': 'task_not_found'}}


def check_prompt(root, kind, project, row, different_app):
    request_id = row['request_id']
    ssh.until(lambda: extension_query(root, kind, request_id)[0].get('state') == 'launched')
    task_file = f'{kind}-more.md'
    path = project / task_file
    path.write_text(f'{kind} additional instruction', encoding='utf-8')
    command = {key: row[key] for key in ('pane_id', 'instance_id', 'request_id')}

    def send(action, fields):
        values = extension_query(root, kind, json.dumps(dict(fields, action=action)))
        assert len(values) == 1
        return values[0]

    wrong = dict(command, task_file=task_file,
                 pane_id=different_app['pane_id'], instance_id=different_app['instance_id'])
    assert send('prompt', wrong) == {'error': 'task_not_found'}
    selected = dict(command, task_file=task_file)
    receipt = send('prompt', selected)
    assert uuid.UUID(receipt['instruction_id']).int != 0
    assert receipt == {'request_id': request_id, 'instruction_id': receipt['instruction_id'],
                       'task_file': task_file, 'state': 'queued'}
    path.unlink()
    assert send('prompt', selected) == receipt
    assert send('prompt_status', dict(command, instruction_id=receipt['instruction_id'])) == receipt
    return receipt


def prepare_raw_prompt(bridge, realm, workspace, root, project, row, contents, claimed=None):
    kind = row['extension']
    target = {key: row[key] for key in ('pane_id', 'instance_id', 'request_id')}
    origin = {'workspace_id': workspace, 'request_id': row['request_id']}
    if claimed is None:
        claimed = private(bridge, realm, dict(origin, action='claim'), 200)
    location = {key: str(uuid.uuid4()) for key in ('workspace_id', 'tab_id', 'pane_id', 'run_id')}
    finish = dict(origin, action='finish', claim=claimed['claim'],
                  result={'state': 'launched', 'location': location})
    assert private(bridge, realm, finish, 200) == dict(origin, action='finish')
    path = f"{row['request_id']}-followup.md"
    (project / path).write_text(contents, encoding='utf-8')
    receipt, = extension_query(root, kind, json.dumps(dict(target, action='prompt', task_file=path)))
    assert receipt['state'] == 'queued'
    (project / path).write_text('edited after the snapshot', encoding='utf-8')

    def status():
        query = dict(target, action='prompt_status', instruction_id=receipt['instruction_id'])
        result, = extension_query(root, kind, json.dumps(query))
        return result

    take = dict(origin, action='take_prompt', claim=claimed['claim'], run_id=location['run_id'])
    acknowledgement = {key: take[key] for key in ('action', 'workspace_id', 'request_id', 'run_id')}
    return take, acknowledgement, receipt, status


def prompt_result(take, receipt, outcome):
    request = dict(take, action='finish_prompt', instruction_id=receipt['instruction_id'], result=outcome)
    acknowledgement = {key: request[key] for key in ('action', 'workspace_id', 'request_id', 'run_id', 'instruction_id')}
    return request, acknowledgement


def check_operator(aurl, atoken, astate, peer, workspace, receipt_groups, project, instruction, env, root, engine):
    boot = json.loads((astate / 'bridge.json').read_text())['server_instance_id']
    owner, stranger, scope, _, connection = ssh.check_management(aurl, atoken, boot, peer.instance)
    selection = {'scope_id': scope, 'connection_id': connection, 'workspace_id': workspace}
    status, _, first = ssh.http(aurl, 'POST', PUBLIC, selection, owner)
    assert status == 200 and len(first['requests']) == 4 and first['next_after_request_id']
    status, _, last = ssh.http(aurl, 'POST', PUBLIC,
                               dict(selection, after_request_id=first['next_after_request_id']), owner)
    assert status == 200 and len(last['requests']) == 4 and last['next_after_request_id'] is None
    rows = first['requests'] + last['requests']
    assert rows == sorted((row for group in receipt_groups for row in group), key=lambda row: row['request_id'])
    expected_fields = {'request_id', 'workspace_id', 'pane_id', 'instance_id', 'kind',
                       'task_file', 'extension', 'state', 'failure'}
    assert all(set(row) == expected_fields and row['state'] == 'pending' for row in rows)
    assert ssh.http(aurl, 'POST', PUBLIC, selection, stranger)[0] == 401
    assert ssh.http(aurl, 'POST', PUBLIC, dict(selection, connection_id=str(uuid.uuid4())), owner)[0] == 409
    assert ssh.http(aurl, 'POST', PUBLIC, dict(selection, action='claim'), owner)[0] == 400
    regular = f'/api/v1/machine-channels/{scope}{PRIVATE}'
    assert ssh.http(aurl, 'POST', regular, {'action': 'list', 'workspace_id': workspace},
                    owner, {'Soda-Machine-Connection-Id': connection})[0] == 404
    assert ssh.http(aurl, 'POST', f'/api/v1/machine-channels/{scope}{LAUNCH}',
                    {'action': 'status', 'operation_id': str(uuid.uuid4())}, owner,
                    {'Soda-Machine-Connection-Id': connection})[0] == 404

    (project / 'task.md').write_text('edited after both extensions prepared', encoding='utf-8')
    candidates = [group[0] for group in receipt_groups]
    missing = [group[1] for group in receipt_groups]
    marker = astate / 'machine-work' / peer.instance / workspace / 'engine-starts'

    def queued(index, row):
        return check_prompt(root, ('rust', 'node')[index], project, row, missing[index])

    locations, last_status = launch_rows(aurl, owner, selection, candidates, missing, marker,
                                         instruction, astate, engine, peer.traces[0], queued)
    check_extension_results(root, candidates, missing)
    rows = [row for row in rows if row not in candidates and row not in missing]
    rust_row = next(row for row in rows if row['extension'] == 'rust')
    node_row = next(row for row in rows if row['extension'] == 'node')
    lost_row, retired_row = [row for row in rows if row not in (rust_row, node_row)]
    request = {'action': 'claim', 'workspace_id': workspace, 'request_id': rust_row['request_id']}
    with raw_link(peer, env, root) as first_link:
        realm = first_link.realm()
        owner_realm = realm['realm_id']
        claimed = private(first_link, owner_realm, request, 200)
        assert set(claimed) == {'action', 'request', 'instruction', 'claim'}
        assert claimed['request'] == rust_row and claimed['instruction'] == instruction
        assert len(claimed['claim']) == 64
        private(first_link, owner_realm, request, 409)
        check = dict(request, action='check', claim=claimed['claim'])
        checked = private(first_link, owner_realm, check, 200)
        assert checked == {key: check[key] for key in ('action', 'workspace_id', 'request_id')}
        take, reply, receipt, status = prepare_raw_prompt(
            first_link, owner_realm, workspace, root, project, rust_row, instruction, claimed)
        result, settled = prompt_result(take, receipt, 'sent')
        finish = dict(check, action='finish', result={'state': 'unknown'})
        with raw_link(peer, env, root) as another:
            other_realm = another.realm()['realm_id']
            private(another, other_realm, check, 404)
            private(another, other_realm, finish, 404)
            private(another, other_realm, take, 404)
            private(another, other_realm, result, 404)
        private(first_link, owner_realm, finish, 409)
        private(first_link, owner_realm, result, 409)
        private(first_link, owner_realm, dict(take, run_id=str(uuid.uuid4())), 404)
        ordinary = first_link.http(owner_realm, PRIVATE, 'POST', take, kind='http')
        assert ordinary.split(b' ', 2)[1] == b'404'
        assert private(first_link, owner_realm, take, 200) == dict(
            reply, instruction={'instruction_id': receipt['instruction_id'], 'text': instruction})
        assert private(first_link, owner_realm, take, 200) == dict(reply, instruction=None)
        assert status() == dict(receipt, state='delivering')
        ordinary = first_link.http(owner_realm, PRIVATE, 'POST', result, kind='http')
        assert ordinary.split(b' ', 2)[1] == b'404'
        private(first_link, owner_realm, dict(result, instruction_id=str(uuid.uuid4())), 404)
        assert private(first_link, owner_realm, result, 200) == settled
        private(first_link, owner_realm, dict(result, result='unknown'), 409)
        assert status() == dict(receipt, state='sent')

        with raw_link(peer, env, root) as result_link:
            result_session = result_link.realm()
            result_realm = result_session['realm_id']
            node_take, node_reply, node_receipt, node_status = prepare_raw_prompt(
                result_link, result_realm, workspace, root, project, node_row, 'verify the result without reading the reply')
            assert private(result_link, result_realm, node_take, 200) == dict(node_reply, instruction={
                'instruction_id': node_receipt['instruction_id'], 'text': 'verify the result without reading the reply'})
            node_result, _ = prompt_result(node_take, node_receipt, 'failed')
            result_link.begin_http(result_realm, PRIVATE, 'POST', node_result, kind='operator-requests')
            ssh.until(lambda: node_status() == dict(node_receipt, state='failed'))
        assert node_status() == dict(node_receipt, state='failed')

        lost_take, _, lost_receipt, lost_status = prepare_raw_prompt(
            first_link, owner_realm, workspace, root, project, lost_row, 'drop the acknowledgement')
        first_link.begin_http(owner_realm, PRIVATE, 'POST', lost_take, kind='operator-requests')
        ssh.until(lambda: lost_status() == dict(lost_receipt, state='delivering'))
    ssh.until(lambda: peer.done >= 3 or peer.errors)
    assert not peer.errors
    assert status() == dict(receipt, state='sent')
    assert lost_status() == dict(lost_receipt, state='unknown')

    with raw_link(peer, env, root) as replacement:
        request_id = uuid.uuid4()
        replacement.control(6, replacement.nonce, {
            'request_id': str(request_id), 'realm_id': owner_realm, 'resume_token': realm['resume_token'],
        })
        resumed = replacement.response(5, request_id)
        assert resumed['realm_id'] == owner_realm
        private(replacement, owner_realm, check, 404)
        private(replacement, owner_realm, finish, 404)
        private(replacement, owner_realm, lost_take, 404)
        private(replacement, owner_realm, result, 404)
        resume_result = uuid.uuid4()
        replacement.control(6, replacement.nonce, {
            'request_id': str(resume_result), 'realm_id': result_realm, 'resume_token': result_session['resume_token'],
        })
        assert replacement.response(5, resume_result)['realm_id'] == result_realm
        private(replacement, result_realm, node_result, 404)
        private(replacement, owner_realm, request, 409)
        retired, _, retired_receipt, retired_status = prepare_raw_prompt(
            replacement, owner_realm, workspace, root, project, retired_row, 'must not cross a project')
        project.rename(root / 'retired-project')
        project.mkdir(mode=0o700)
        private(replacement, owner_realm, retired, 409)
        assert retired_receipt['state'] == 'queued' and retired_status() == {'error': 'task_not_found'}
    assert ssh.http(aurl, 'POST', PUBLIC, selection, owner)[2]['requests'] == []
    return owner, locations, last_status, marker


def main():
    ssh.binary, rust, node = (str(Path(item).resolve(strict=True)) for item in sys.argv[1:])
    with tempfile.TemporaryDirectory(prefix='soda-ssh-operator-') as temporary:
        root = Path(temporary)
        env = {'HOME': str(root), 'TMPDIR': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
        project = root / 'project'
        project.mkdir(mode=0o700)
        instruction = '最初の指示\n' + '\x01' * (64 * 1024 - len('最初の指示\n'.encode()))
        (project / 'task.md').write_text(instruction, encoding='utf-8')
        bstate = root / 'B'
        workspace, paths, _ = seed(bstate, env, root, project, rust, node, observe=True)
        with ssh.server(bstate, env, root) as (b, _, _):
            ssh.until(lambda: all(path.is_file() for path in paths.values()))
            rust_rows = json.loads(paths['rust'].read_text())
            node_rows = json.loads(paths['node'].read_text())
            assert len(rust_rows) == 4 and len(node_rows) == 4
            instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
            peer = ssh.Peer(root, bstate, instance)
            try:
                aenv = ssh.ssh_environment(root, env, peer)
                aenv['PATH'] = str(root / 'bin')
                engine = install_engine(root, observe_input=True)
                astate = root / 'A'
                ssh.catalog(astate, bstate)
                with ssh.server(astate, aenv, root) as (a, aurl, atoken):
                    ssh.until(lambda: peer.traces and peer.traces[0].roundtrip or peer.errors, 22)
                    assert not peer.errors
                    restored = check_operator(aurl, atoken, astate, peer, workspace, (rust_rows, node_rows),
                                              project, instruction, env, root, engine)
                    ssh.stop_a(a, connected=True)
                with ssh.server(astate, aenv, root) as (a, aurl, token):
                    assert token is None
                    ssh.until(lambda: len(peer.traces) == 6 and peer.traces[-1].roundtrip or peer.errors, 22)
                    assert not peer.errors
                    check_restored(aurl, *restored)
                    ssh.stop_a(a, connected=True)
                ssh.until(lambda: peer.done == peer.executions or peer.errors)
                assert not peer.errors and peer.executions == 6
            finally:
                peer.close()
            b.send_signal(signal.SIGTERM)
            assert b.wait(timeout=15) == 0 and b.stderr.read() == b''
    print(json.dumps({'scope': 'actual A/System OpenSSH/native B and live Rust/Node SDKs',
                      'pages': [4, 4], 'prepared_instruction_bytes': len(instruction.encode()),
                      'ssh_links': 6, 'verified_actor_resume_refusal': True,
                      'operator_pty_launches': 2, 'restored_shells': 2,
                      'overlapping_approvals': 2, 'known_engine_unavailable': True,
                      'sdk_activation_results': ['rust:launched', 'node:launched',
                                                 'rust:engine_unavailable', 'node:engine_unavailable'],
                      'foreign_extensions_denied': 2,
                      'finish_denied': ['different_actor', 'duplicate', 'resumed_realm'],
                      'queued_instructions': ['rust', 'node'], 'additional_pty_input_bytes': 0,
                      'prompt_handoffs': 3, 'prompt_repeated_reply_has_no_body': True,
                      'prompt_reply_lost_before_read': True, 'prompt_wrong_actor_run_or_channel_denied': True,
                      'prompt_completions': ['rust:sent', 'node:failed', 'disconnected:unknown'],
                      'prompt_completion_reply_lost_before_read': True,
                      'public_http_has_no_private_data': True, 'project_replacement_invalidates': True}))


if __name__ == '__main__':
    main()
