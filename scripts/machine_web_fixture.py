"""Serve two isolated native processes for a browser test using real OpenSSH."""
import json
import os
from contextlib import ExitStack
from pathlib import Path
import sys
import signal
import tempfile
import uuid

import smoke_machine_ssh as ssh
from native_ws import WebSocket


class RestartablePeer(ssh.Peer):
    def expected_instance(self):
        return json.loads((self.state / 'bridge.json').read_text())['server_instance_id']


def terminate(_signum, _frame):
    raise SystemExit(1)


def set_project(url, cookie, workspace, project):
    live = WebSocket(url, cookie.split('=', 1)[1])
    try:
        headers = {'Soda-Connection-Id': live.connection}
        status, _, catalog = ssh.http(url, 'POST', '/api/v1/apps/catalog',
                                      {'workspace_id': workspace}, cookie, headers)
        assert status == 200
        operation = str(uuid.uuid4())
        status, _, _ = ssh.http(url, 'POST', '/api/v1/apps/change', {
            'operation_id': operation, 'expected_revision': catalog['source_revision'],
            'change': {'kind': 'set_project', 'workspace_id': workspace, 'project_dir': str(project)},
        }, cookie, headers)
        assert status == 202

        def applied():
            status, _, receipt = ssh.http(url, 'POST', '/api/v1/apps/operation',
                                          {'operation_id': operation}, cookie, headers)
            assert status == 200 and receipt['status'] not in ('rejected', 'uncertain')
            return receipt['status'] == 'succeeded'

        ssh.until(applied)
    finally:
        live.close()


def main():
    signal.signal(signal.SIGTERM, terminate)
    ssh.binary = str(Path(sys.argv[1]).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix='soda-machine-web-') as temporary:
        root = Path(temporary)
        os.chmod(root, 0o700)
        project = root / 'local-project'
        project.mkdir()
        draft = project / 'draft.txt'
        draft.write_text('private local original\n')
        receipt_file = project / 'receipt.txt'
        receipt_file.write_text('private receipt original\n')
        remote_project = root / 'remote-project'
        remote_project.mkdir()
        (remote_project / '.git').mkdir()
        (remote_project / 'draft.txt').write_text('shared-name file from B\nremote comparison text\n')
        skill = remote_project / '.agents/skills/remote-bridge'
        skill.mkdir(parents=True)
        (skill / 'SKILL.md').write_text(
            '---\nname: remote-bridge\ndescription: scoped B skill\n---\nContent from server B.\n')
        other = root / 'other'
        other.mkdir()
        env = {'HOME': str(root), 'TMPDIR': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
        bstate = root / 'B'
        with ExitStack() as b_session:
            _b, burl, token = b_session.enter_context(ssh.server(bstate, env, root))
            status, headers, _ = ssh.http(burl, 'POST', '/api/v1/login', {'token': token})
            assert status == 200
            cookie = headers['set-cookie'].split(';')[0]
            status, _, created = ssh.http(burl, 'POST', '/api/v1/workspaces',
                                          {'cwd': str(root), 'shell': '/bin/sh'}, cookie)
            assert status == 201
            pane = created['pane_id']
            workspace = created['workspace_id']
            set_project(burl, cookie, workspace, remote_project)
            status, _, second = ssh.http(burl, 'POST', '/api/v1/workspaces',
                                         {'cwd': str(other), 'shell': '/bin/sh'}, cookie)
            assert status == 201
            instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
            peer = RestartablePeer(root, bstate, instance)
            try:
                astate = root / 'A'
                saved = ssh.catalog(astate, bstate)
                machine = json.loads(saved)['machines'][0]['id']
                duplicate = json.loads((bstate / 'session.json').read_text())
                snapshot = duplicate['snapshot']
                local = next(entry for entry in snapshot['workspaces'] if entry['id'] == workspace)
                local['label'] = 'local duplicate UUID fixture'
                local['project_dir'] = str(project)
                sibling = next(entry for entry in snapshot['workspaces'] if entry['id'] != workspace)
                sibling['label'] = 'local sibling fixture'
                snapshot['focus'] = {'workspace_id': workspace, 'tab_id': local['active_tab_id'], 'pane_id': pane}
                local_session = astate / 'session.json'
                local_session.write_text(json.dumps(duplicate))
                os.chmod(local_session, 0o600)

                with ssh.server(astate, ssh.ssh_environment(root, env, peer), root) as (a, url, login_token):
                    ssh.until(lambda: any(trace.roundtrip for trace in peer.traces) or peer.errors, 24)
                    assert not peer.errors and peer.executions == 1
                    print(json.dumps({'url': url, 'token': login_token, 'pane': pane,
                                      'machine': machine, 'workspace': workspace, 'stateDir': str(bstate),
                                      'remoteProject': str(remote_project), 'localProject': str(project), 'otherPane': second['pane_id'],
                                      'otherWorkspace': second['workspace_id']}), flush=True)
                    for line in sys.stdin:
                        command = line.strip()
                        if command == 'disconnect':
                            count = len(peer.traces)
                            peer.transports[-1].close()
                            ssh.until(lambda: len(peer.traces) > count and peer.traces[-1].hello or peer.errors, 15)
                            assert not peer.errors
                        elif command == 'restart-peer':
                            count = len(peer.traces)
                            b_session.close()
                            state_file = bstate / 'session.json'
                            native = json.loads(state_file.read_text())
                            snapshot = native['snapshot']
                            snapshot['workspaces'] = [entry for entry in snapshot['workspaces']
                                                      if entry['id'] != workspace]
                            if snapshot['focus'] and snapshot['focus']['workspace_id'] == workspace:
                                snapshot['focus'] = None
                            protected = next(w for w in native['snapshot']['workspaces'] if w['id'] == second['workspace_id'])
                            protected['tabs'][0]['views'].append({
                                'id': str(uuid.uuid4()), 'extension_key': 'user:fixture-uninstalled',
                                'view_id': 'fixture', 'target': 'tab', 'pane_id': second['pane_id'], 'placement': 'right',
                            })
                            state_file.write_text(json.dumps(native))
                            b_session.enter_context(ssh.server(bstate, env, root))
                            assert peer.expected_instance() != instance
                            ssh.until(lambda: len(peer.traces) > count and peer.traces[-1].hello or peer.errors, 20)
                            assert not peer.errors
                        elif command == 'stop':
                            break
                        else:
                            raise AssertionError('private browser fixture command')
                    ssh.stop_a(a)
                    assert draft.read_text() == 'private local original\n'
                    assert receipt_file.read_text() == 'private receipt intentionally saved'
                    assert (remote_project / 'draft.txt').read_text() == 'shared-name file from B\nremote comparison text\n'
                ssh.until(lambda: peer.done == peer.executions or peer.errors)
                assert not peer.errors
            finally:
                peer.close()


if __name__ == '__main__':
    main()
