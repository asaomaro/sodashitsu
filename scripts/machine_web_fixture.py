"""Serve two isolated native processes for a browser test using real OpenSSH."""
import json
import os
from pathlib import Path
import sys
import signal
import tempfile

import smoke_machine_ssh as ssh


def terminate(_signum, _frame):
    raise SystemExit(1)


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
        other = root / 'other'
        other.mkdir()
        env = {'HOME': str(root), 'TMPDIR': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
        bstate = root / 'B'
        with ssh.server(bstate, env, root) as (_b, burl, token):
            status, headers, _ = ssh.http(burl, 'POST', '/api/v1/login', {'token': token})
            assert status == 200
            cookie = headers['set-cookie'].split(';')[0]
            status, _, created = ssh.http(burl, 'POST', '/api/v1/workspaces',
                                          {'cwd': str(root), 'shell': '/bin/sh'}, cookie)
            assert status == 201
            pane = created['pane_id']
            workspace = created['workspace_id']
            status, _, _ = ssh.http(burl, 'POST', '/api/v1/workspaces',
                                    {'cwd': str(other), 'shell': '/bin/sh'}, cookie)
            assert status == 201
            instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
            peer = ssh.Peer(root, bstate, instance)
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
                                      'machine': machine, 'workspace': workspace, 'stateDir': str(bstate)}), flush=True)
                    for line in sys.stdin:
                        command = line.strip()
                        if command == 'disconnect':
                            count = len(peer.traces)
                            peer.transports[-1].close()
                            ssh.until(lambda: len(peer.traces) > count and peer.traces[-1].hello or peer.errors, 15)
                            assert not peer.errors
                        elif command == 'stop':
                            break
                        else:
                            raise AssertionError('private browser fixture command')
                    ssh.stop_a(a)
                    assert draft.read_text() == 'private local original\n'
                    assert receipt_file.read_text() == 'private receipt intentionally saved'
                ssh.until(lambda: peer.done == peer.executions or peer.errors)
                assert not peer.errors
            finally:
                peer.close()


if __name__ == '__main__':
    main()
