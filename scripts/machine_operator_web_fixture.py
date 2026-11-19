"""Serve an isolated A and B populated by the actual Rust and Node SDKs."""

import json
from pathlib import Path
import signal
import sys
import tempfile

import smoke_machine_operator as operator
import smoke_machine_ssh as ssh


def interrupted(_signum, _frame):
    raise SystemExit(1)


def main():
    signal.signal(signal.SIGTERM, interrupted)
    ssh.binary, rust, node = (str(Path(path).resolve(strict=True)) for path in sys.argv[1:])
    with tempfile.TemporaryDirectory(prefix='soda-machine-operator-web-') as directory:
        root = Path(directory)
        env = {'HOME': str(root), 'TMPDIR': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
        project = root / 'remote-project'
        project.mkdir(mode=0o700)
        (project / 'task.md').write_text('接続先からの最初の指示', encoding='utf-8')
        bstate = root / 'B'
        workspace, paths, _ = operator.seed(bstate, env, root, project, rust, node)

        with ssh.server(bstate, env, root) as (b, _, _):
            ssh.until(lambda: all(path.is_file() for path in paths.values()))
            selected = json.loads(paths['rust'].read_text())[0]['request_id']
            instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
            peer = ssh.Peer(root, bstate, instance)
            try:
                astate = root / 'A'
                catalogue = ssh.catalog(astate, bstate)
                machine = json.loads(catalogue)['machines'][0]['id']
                aenv = ssh.ssh_environment(root, env, peer)
                operator.install_engine(root)
                with ssh.server(astate, aenv, root) as (a, url, token):
                    ssh.until(lambda: any(trace.roundtrip for trace in peer.traces) or peer.errors, 22)
                    assert not peer.errors
                    marker = astate / 'machine-work' / instance / workspace / 'engine-starts'
                    print(json.dumps({'url': url, 'token': token, 'machine': machine,
                                      'workspace': workspace, 'request': selected, 'marker': str(marker),
                                      'root': str(root)}), flush=True)
                    for line in sys.stdin:
                        if line.strip() != 'disconnect':
                            raise AssertionError('private operator browser fixture command')
                        count = len(peer.traces)
                        peer.transports[-1].close()
                        ssh.until(lambda: len(peer.traces) > count and peer.traces[-1].roundtrip or peer.errors, 20)
                        assert not peer.errors
                    ssh.stop_a(a)
                ssh.until(lambda: peer.done == peer.executions or peer.errors)
                assert not peer.errors
            finally:
                peer.close()
            b.send_signal(signal.SIGTERM)
            assert b.wait(timeout=15) == 0 and b.stderr.read() == b''


if __name__ == '__main__':
    main()
