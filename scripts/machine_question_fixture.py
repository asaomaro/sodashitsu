"""Serve two isolated Sodashitsu processes and real PTYs for the question browser smoke."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import signal
import shlex
import select
import socket
import sys
import tempfile
import threading
import uuid

from native_ws import WebSocket
import smoke_machine_ssh as ssh


class TerminalSocket:
    def __init__(self, download_marker=None):
        self.lock = threading.Lock()
        self.current = None
        self.closed = threading.Event()
        self.download_marker = download_marker
        self.download_count = 0
        if download_marker is not None:
            download_marker.write_text('0')

    def observe(self, direction, kind, channel, payload):
        with self.lock:
            if direction == 'a' and kind == 9 and json.loads(payload)['kind'] == 'ws':
                self.current = channel
                self.closed.clear()
            elif direction == 'a' and kind == 9 and json.loads(payload)['kind'] == 'terminal-file-download':
                self.download_count += 1
                if self.download_marker is not None:
                    temporary = self.download_marker.with_suffix('.new')
                    temporary.write_text(str(self.download_count))
                    temporary.replace(self.download_marker)
            elif direction == 'b' and kind == 15 and channel == self.current:
                self.closed.set()


def terminate(_signal, _frame):
    raise SystemExit(1)


def workspace(stack, url, token, directory):
    status, headers, _ = ssh.http(url, 'POST', '/api/v1/login', {'token': token})
    assert status == 200
    cookie = headers['set-cookie'].split(';', 1)[0]
    status, _, created = ssh.http(url, 'POST', '/api/v1/workspaces', {
        'cwd': str(directory), 'shell': '/bin/sh',
    }, cookie)
    assert status == 201
    pane = created['pane_id']
    status, _, current = ssh.http(url, 'GET', f'/api/v1/panes/{pane}/status', cookie=cookie)
    assert status == 200 and current['run_id']
    socket = WebSocket(url, cookie.split('=', 1)[1])
    stack.callback(socket.socket.close)
    return socket, pane, current['run_id'], created['workspace_id']


def main():
    signal.signal(signal.SIGTERM, terminate)
    ssh.binary = str(Path(sys.argv[1]).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix='soda-machine-question-') as temporary, ExitStack() as stack:
        root = Path(temporary)
        os.chmod(root, 0o700)
        directories = {target: root / f'pty-{target}' for target in ('A', 'B')}
        for directory in directories.values():
            directory.mkdir(mode=0o700)
        env = {'HOME': str(root), 'TMPDIR': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
        bstate = root / 'B'
        helper_backend = sys.argv[2] if len(sys.argv) > 2 else None
        monitored = {}
        if helper_backend:
            from smoke_agent_history import instrumented_backend
            (root / 'helper-fixture').touch()
            if len(sys.argv) > 3:
                mode = sys.argv[3]
                assert mode in ('preparations', 'offers')
                (root / f'{mode}-fixture').touch()
            for target in ('A', 'B'):
                listener = stack.enter_context(socket.socket())
                listener.bind(('127.0.0.1', 0))
                listener.listen()
                monitored[target] = listener
            b, burl, btoken = stack.enter_context(instrumented_backend(
                Path(helper_backend).resolve(strict=True), root, env, directories['B'], 'preview',
            ))
        else:
            b, burl, btoken = stack.enter_context(ssh.server(bstate, env, directories['B']))
        bterminal, bpane, brun, bworkspace = workspace(stack, burl, btoken, directories['B'])
        instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
        peer = ssh.Peer(root, bstate, instance)
        stack.callback(peer.close)
        marker = directories['B'] / 'terminal-file-download-opens' if os.environ.get('SODA_TEST_FILE_LINK_OBSERVE') == '1' else None
        terminal_socket = TerminalSocket(marker)
        peer.frame_hook = terminal_socket.observe
        astate = root / 'A'
        machines = json.loads(ssh.catalog(astate, bstate))['machines']
        a, url, token = stack.enter_context(ssh.server(astate, ssh.ssh_environment(root, env, peer), directories['A']))
        aterminal, apane, arun, aworkspace = workspace(stack, url, token, directories['A'])
        ssh.until(lambda: any(trace.roundtrip for trace in peer.traces) or peer.errors, 24)
        assert not peer.errors and peer.executions == 1
        ready = {'url': url, 'token': token, 'machine': machines[0]['id'],
                 'workspace': bworkspace, 'aPane': apane, 'bPane': bpane,
                 'aDirectory': str(directories['A']), 'bDirectory': str(directories['B'])}
        if helper_backend:
            ready.update(gates=str(root), internalB=burl, aRun=arun, bRun=brun, aWorkspace=aworkspace,
                         ports={target: listener.getsockname()[1] for target, listener in monitored.items()})
        print(json.dumps(ready), flush=True)
        for line in sys.stdin:
            command = json.loads(line)
            action = command['action']
            if action == 'run':
                target = command['target']
                script = str(uuid.UUID(command['script'])) + '.sh'
                terminal, pane, run = (aterminal, apane, arun) if target == 'A' else (bterminal, bpane, brun)
                assert target in directories and (directories[target] / script).is_file()
                if 'pane' in command:
                    assert target == 'B'
                    pane = str(uuid.UUID(command['pane']))
                if 'run' in command:
                    run = str(uuid.UUID(command['run']))
                assert terminal.input(pane, run, ('./' + script + '\n').encode())['accepted_bytes'] > 0
            elif action == 'register-preparations':
                assert any((root / f'{mode}-fixture').is_file() for mode in ('preparations', 'offers'))
                sodactl = Path(ssh.binary).with_name('sodactl').resolve(strict=True)
                for target, terminal, pane, run in (
                    ('A', aterminal, apane, arun), ('B', bterminal, bpane, brun),
                ):
                    script = 'register-preparations.sh'
                    file = directories[target] / script
                    port = monitored[target].getsockname()[1]
                    command = shlex.join([str(sodactl), 'preview', 'register', '--name', 'Prepared PTY app', '--port', str(port)])
                    file.write_text('#!/bin/sh\n' + command + ' > preparations.out 2> preparations.err\n')
                    file.chmod(0o700)
                    assert terminal.input(pane, run, ('./' + script + '\n').encode())['accepted_bytes'] > 0
            elif action == 'disconnect':
                count = len(peer.traces)
                peer.transports[-1].close()
                ssh.until(lambda: len(peer.traces) > count and peer.traces[-1].hello or peer.errors, 15)
                assert not peer.errors
            elif action == 'observe-screen-close':
                assert terminal_socket.closed.wait(8), 'selected TerminalClient channel did not retire'
                (directories['B'] / 'screen-closed').touch()
            elif action == 'stop':
                break
            else:
                raise AssertionError('unknown private question browser fixture command')
        ssh.stop_a(a)
        ssh.until(lambda: peer.done == peer.executions or peer.errors)
        assert not peer.errors
        if helper_backend:
            assert not select.select(list(monitored.values()), [], [], 0)[0], 'preview preparation or helper contacted an app port'
        else:
            ssh.stop_a(b)


if __name__ == '__main__':
    main()
