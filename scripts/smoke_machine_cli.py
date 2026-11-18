#!/usr/bin/env python3
"""Exercise process-level native CLI failure boundaries against a loopback HTTP fixture."""
import http.server
import json
import os
from pathlib import Path
import subprocess
import sys
import threading
import uuid


def ident():
    return str(uuid.uuid4())


def smoke(binary):
    runtime, revision, machine, operation, generation, peer, connection, scope = (
        ident() for _ in range(8)
    )
    session = 'A' * 43
    catalog = {'runtime_id': runtime, 'revision': revision, 'machines': [{
        'id': machine, 'label': 'isolated', 'target': 'isolated',
        'remote_state_dir': '/fixture', 'enabled': True,
        'profile_generation': generation, 'status': 'online',
        'peer_instance_id': peer, 'connection_id': connection,
        'error': None, 'last_response_ms': None,
    }]}
    current_scope = {'scope_id': scope, 'runtime_id': runtime, 'machine_id': machine,
                     'profile_generation': generation, 'peer_instance_id': peer,
                     'connection_id': connection, 'capabilities': ['workspace-v1', 'terminal-v1']}
    receipt = {'runtime_id': runtime, 'operation_id': operation, 'machine_id': machine,
               'status': 'accepted', 'error': None, 'save_effect': 'none',
               'cleanup_incomplete': False, 'cancel_allowed': True}
    seen = []
    failures = []
    scenario = ''

    class HTTP(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_args):
            pass

        def reply(self, status, body, headers=(), content_type='application/json'):
            data = json.dumps(body).encode()
            self.send_response(status)
            self.send_header('Content-Type', content_type)
            self.send_header('Content-Length', str(len(data)))
            for key, value in headers:
                self.send_header(key, value)
            self.end_headers()
            self.wfile.write(data)

        def do_GET(self):
            seen.append(('GET', self.path))
            try:
                assert self.headers['Cookie'] == 'soda_rust_session=' + session
                if scenario == 'incomplete_pane' and self.path == f'/api/v1/machine-channels/{scope}/api/v1/panes/{machine}/status':
                    assert self.headers['Soda-Machine-Connection-Id'] == connection
                    self.reply(200, {'pane_id': machine})
                    return
                assert self.path == '/api/v1/machines'
                if scenario == 'redirect':
                    self.reply(307, {}, [('Location', '/redirected')])
                elif scenario == 'unknown_machine':
                    self.reply(200, dict(catalog, machines=[]))
                else:
                    self.reply(200, catalog)
            except AssertionError as error:
                failures.append(str(error))
                self.reply(500, {})

        def do_POST(self):
            seen.append(('POST', self.path))
            try:
                assert self.headers['Cookie'] == 'soda_rust_session=' + session
                assert self.headers['Content-Type'] == 'application/json'
                size = int(self.headers['Content-Length'])
                assert 0 < size <= 8192
                body = json.loads(self.rfile.read(size))
                if scenario in {'wrong_scope', 'incomplete_pane'}:
                    assert self.path == '/api/v1/machines/open'
                    assert body == {'machine_id': machine, 'expected_generation': generation}
                    self.reply(200, dict(current_scope, peer_instance_id=ident())
                               if scenario == 'wrong_scope' else current_scope)
                    return
                if scenario == 'cancel':
                    assert self.path == '/api/v1/machines/cancel'
                    assert body == {'runtime_id': runtime, 'operation_id': operation}
                    self.reply(200, receipt)
                    return

                assert self.path == '/api/v1/machines/change'
                assert body['runtime_id'] == runtime
                assert uuid.UUID(body['operation_id'])
                if scenario != 'generated':
                    assert body['operation_id'] == operation
                assert body['expected_revision'] == revision
                assert body['change'] == {'kind': 'rename', 'machine_id': machine, 'label': 'updated'}
                if scenario == 'lost_response':
                    self.close_connection = True
                elif scenario == 'wrong_receipt':
                    self.reply(202, dict(receipt, operation_id=ident()))
                elif scenario == 'conflict':
                    self.reply(409, {'error': {'code': 'machine_changed'}})
                elif scenario == 'malformed_conflict':
                    self.reply(409, {'error': {'code': 'machine_changed'}, 'unexpected': True})
                elif scenario == 'wrong_content_type':
                    self.reply(409, {'error': {'code': 'machine_changed'}}, content_type='text/plain')
                else:
                    self.reply(202, dict(receipt, operation_id=body['operation_id']))
            except AssertionError as error:
                failures.append(str(error))
                self.reply(500, {})

    with http.server.ThreadingHTTPServer(('127.0.0.1', 0), HTTP) as server:
        url = f'http://127.0.0.1:{server.server_port}'
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()

        def run_case(case, args, expected, requests, *, ambiguous=False):
            nonlocal scenario
            del seen[:]
            scenario = case
            result = subprocess.run(
                [binary, *args, '--url', url],
                env=dict(os.environ, SODA_SESSION=session),
                capture_output=True, text=True, timeout=13, check=False,
            )
            assert not failures and seen == requests, (case, seen, failures)
            if expected is None:
                assert result.returncode == 0 and not result.stderr
                value = json.loads(result.stdout)
                if case == 'generated':
                    assert str(uuid.UUID(value['operation_id'])) == value['operation_id']
                else:
                    assert value == receipt
                return
            assert result.returncode != 0 and not result.stdout, (case, expected, result.returncode)
            error = json.loads(result.stderr)
            assert error['error']['name'] == expected, (case, error)
            if ambiguous:
                assert error['runtime_id'] == runtime and error['operation_id'] == operation
            else:
                assert 'runtime_id' not in error and 'operation_id' not in error
            assert session not in result.stderr

        try:
            get = [('GET', '/api/v1/machines')]
            post = [('POST', '/api/v1/machines/change')]
            change = ['machine', 'rename', machine, '--label', 'updated']
            reference = ['--runtime-id', runtime, '--operation-id', operation]
            pinned = change + reference + ['--expected-revision', revision]
            run_case('generated', change, None, get + post)
            run_case('accepted', pinned, None, post)
            run_case('lost_response', pinned, 'MachineOutcomeUnknown', post, ambiguous=True)
            run_case('wrong_receipt', pinned, 'MachineOutcomeUnknown', post, ambiguous=True)
            run_case('conflict', pinned, 'MachineChanged', post)
            run_case('malformed_conflict', pinned, 'MachineOutcomeUnknown', post, ambiguous=True)
            run_case('wrong_content_type', pinned, 'MachineOutcomeUnknown', post, ambiguous=True)
            run_case('cancel', ['machine', 'cancel', *reference], None, [('POST', '/api/v1/machines/cancel')])
            run_case('unbound_operation', change + ['--operation-id', operation], 'InputError', [])
            read = ['state', '--machine', machine]
            opened = get + [('POST', '/api/v1/machines/open')]
            run_case('wrong_scope', read, 'MachineChanged', opened)
            run_case('incomplete_pane', ['pane', 'status', machine, '--machine', machine], 'NetworkError',
                     opened + [('GET', f'/api/v1/machine-channels/{scope}/api/v1/panes/{machine}/status')])
            run_case('unknown_machine', read, 'MachineNotFound', get)
            run_case('invalid_machine', ['state', '--machine', machine[:8]], 'InputError', [])
            run_case('redirect', ['machine', 'list'], 'NetworkError', get)
        finally:
            server.shutdown()
            worker.join(timeout=2)
            assert not worker.is_alive()
    print(json.dumps({'cli_receipt_boundaries': 9, 'cli_remote_scope_and_input_boundaries': 4,
                      'cli_redirect_denied': True, 'cli_no_post_replay': True}))


if __name__ == '__main__':
    smoke(str(Path(sys.argv[1]).resolve()))
