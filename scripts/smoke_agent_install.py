"""Install completed receipts on the selected B server through real OpenSSH."""
import json
from pathlib import Path
import sys

from smoke_agent_conversation import closed_without_reply, open_scope
from smoke_agent_export import SESSION, report
from smoke_agent_history import configure_project, observe_retired_scope
from smoke_agent_import import (
    observe_archive, read_receipt, session_pair, start_and_copy, stop_servers,
)
import smoke_machine_ssh as ssh


INSTALL = 'work_import_install'


def receive(pair, cli, engine, index):
    target, data, source = report(
        pair.aterm, pair.home_a, pair.project_a, cli, pair.apane, pair.arun,
        pair.awork, 'A', engine=engine,
    )
    original = source.read_bytes()
    assert set(history(pair.home_a, engine)) == {source}
    receipt = start_and_copy(
        pair.aterm, pair.remote, target, data, pair.bwork, pair.project_b, 80 + index * 10,
    )
    observe_archive(pair.remote, receipt, pair.project_a, pair.project_b, data, engine)
    params = {
        'workspace_id': pair.bwork, 'expected_folder': str(pair.project_b),
        'receipt_id': receipt['id'], 'meta': receipt['meta'],
    }
    return params, receipt, data, source, original


def history(home, engine):
    locations = ('.claude/projects',) if engine == 'claude' else (
        '.codex/sessions', '.codex/archived_sessions',
    )
    return [path for location in locations for path in (home / location).rglob(f'*{SESSION}.jsonl')]


def read_history(pair, socket, engine, request_id, expected):
    reply = socket.request(request_id, 'agent_sessions', {'kind': engine})
    assert 'result' in reply, reply
    sessions = reply['result']['sessions']
    assert len(sessions) == int(expected), reply
    paths = history(pair.home_b, engine)
    assert len(paths) == int(expected), paths
    if expected:
        assert sessions[0]['cwd'] == str(pair.project_b), sessions
        assert sessions[0]['session_id'] == SESSION, sessions
        return paths[0]


def check_original(pair, engine, receipt, data, source, original):
    assert set(history(pair.home_a, engine)) == {source}
    assert source.read_bytes() == original
    assert not (pair.project_a / '.soda/agent-memory').exists()
    assert (pair.project_b / receipt['directory'] / 'transcript.jsonl').read_bytes() == data


def normal(cli):
    with session_pair() as pair:
        for index, engine in enumerate(('claude', 'codex')):
            params, receipt, data, source, original = receive(pair, cli, engine, index)
            assert not history(pair.home_b, engine)
            response = pair.remote.request(130, INSTALL, params)
            assert 'result' in response, response
            result = response['result']
            assert result['status'] == 'installed' and result['directory'] == receipt['directory']
            native = read_history(pair, pair.remote, engine, 131, True)
            assert result['native_path'] == str(native)
            rows = [json.loads(line) for line in data.splitlines()]
            if engine == 'claude':
                rows[0]['cwd'] = str(pair.project_b)
                assert result['resume_argv'][:3] == ['claude', '--resume', SESSION]
            else:
                rows[0]['payload']['cwd'] = str(pair.project_b)
                assert result['resume_argv'][:5] == [
                    'codex', 'resume', SESSION, '-C', str(pair.project_b),
                ]
            assert [json.loads(line) for line in native.read_bytes().splitlines()] == rows
            prompt = result['resume_argv'][-1]
            assert str(pair.project_b / receipt['directory'] / 'SODASHITSU-HANDOFF.md') in prompt
            assert pair.remote.request(132, INSTALL, params).get('result') == {
                'directory': receipt['directory'], 'status': 'existing',
                'native_path': None, 'resume_argv': None,
            }
            check_original(pair, engine, receipt, data, source, original)
            read_receipt(pair.url, pair.cookie, pair.scope, pair.bwork, receipt)
        stop_servers(pair, None)
        print('ok isolated OpenSSH: Claude and Codex installed only on B; A and B receipt bytes unchanged')


def interrupted(cli, backend, case):
    with session_pair(backend, 'install') as pair:
        engine = 'claude'
        params, receipt, data, source, original = receive(pair, cli, engine, 0)
        placed = case == 'disconnect-after'
        changing = case == 'change-project'
        (pair.root / 'install-case').write_text(case)
        (pair.root / 'arm').touch()
        ssh.until(lambda: (pair.root / 'armed').is_file())
        pending = 230
        pair.remote.send(1, json.dumps({'id': pending, 'method': INSTALL, 'params': params}).encode())
        ssh.until(lambda: (pair.root / 'validated').is_file(), 5)
        assert len(history(pair.home_b, engine)) == int(placed)
        try:
            if changing:
                alternate = pair.root / 'new-project-B'
                alternate.mkdir(mode=0o700)
                configure_project(pair.burl, pair.btoken, pair.bwork, alternate)
            else:
                pair.peer.transports[-1].close()
                closed_without_reply(pair.remote, pending)
                ssh.until(lambda: (pair.root / 'physical-ended').is_file(), 5)
        finally:
            (pair.root / 'release').touch()
        ssh.until(lambda: (pair.root / 'settled').is_file(), 5)
        if changing:
            reply = pair.remote.event()
            while reply.get('id') != pending:
                reply = pair.remote.event()
            assert reply.get('error') == {'code': 'agent_changed'}, reply
            assert not (alternate / '.soda').exists()
            configure_project(pair.burl, pair.btoken, pair.bwork, pair.project_b)
            read_history(pair, pair.remote, engine, 232, False)
            read_receipt(pair.url, pair.cookie, pair.scope, pair.bwork, receipt)
        else:
            renewed, scope = open_scope(
                pair.url, pair.cookie, pair.instance, pair.scope['connection_id'],
            )
            try:
                assert scope['connection_id'] != pair.scope['connection_id']
                observe_retired_scope(pair.url, pair.cookie, pair.scope)
                read_history(pair, renewed, engine, 232, placed)
                read_receipt(pair.url, pair.cookie, scope, pair.bwork, receipt)
            finally:
                renewed.socket.close()
        check_original(pair, engine, receipt, data, source, original)
        stop_servers(pair, backend)
        print(f'ok isolated OpenSSH: {case}; selected B settles with {int(placed)} history and intact receipt')


if __name__ == '__main__':
    ssh.binary = str(Path(sys.argv[1]).resolve(strict=True))
    cli = Path(sys.argv[2]).resolve(strict=True)
    backend = str(Path(sys.argv[3]).resolve(strict=True))
    normal(cli)
    for case in ('disconnect-before', 'change-project', 'disconnect-after'):
        interrupted(cli, backend, case)
