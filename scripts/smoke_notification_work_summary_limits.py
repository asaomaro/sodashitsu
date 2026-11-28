"""Exercise the real 180-second queue deadline with isolated, held model processes."""
from contextlib import ExitStack
from itertools import count
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import time

import smoke_machine_ssh as ssh
import smoke_notification_work_fixture as work
from smoke_agent_conversation import login
from smoke_agent_extra_detection import output, with_socket
from smoke_web_preview_registration import pane


def wait(predicate, label, timeout):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(.1)
    raise AssertionError('timed out: ' + label)


def main(soda, cli):
    ssh.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix='soda-notice-queue-') as tmp, ExitStack() as stack:
        root = Path(tmp)
        home, models = root / 'home', root / 'models'
        home.mkdir(mode=0o700)
        models.mkdir(mode=0o700)
        records = home / '.claude/projects/fixture'
        records.mkdir(mode=0o700, parents=True)
        work.cli_program(models)
        model = models / 'claude'
        program = model.read_text().replace("['/bin/sleep', '45']", "['/bin/sleep', '300']")
        program = program.replace("temporary = folder / 'processes.tmp'", "temporary = folder / ('processes.' + str(__import__('os').getpid()) + '.tmp')")
        program = program.replace("temporary.rename(folder / 'processes')", "temporary.rename(folder / ('processes.' + str(__import__('os').getpid())))")
        model.write_text(program)
        (models / 'hold').touch()
        env = {'PATH': str(models)+':/usr/bin:/bin', 'HOME':str(home), 'TMPDIR':str(root), 'LANG':'C.UTF-8'}
        _, url, token = stack.enter_context(ssh.server(root / 'state', env, root))
        cookie = login(url, token)
        def connect():
            socket = with_socket(url, cookie)
            stack.callback(socket.socket.close)
            return socket
        sockets = [connect() for _ in range(6)]
        ids = count(100)
        work.settings(sockets[0], ids, None, True)
        selected = []
        for i, socket in enumerate(sockets):
            session = f'fixture-queue-{i}'
            source = f'queue-source-{i}'
            (records / (session + '.jsonl')).write_text(json.dumps({
                'sessionId': session, 'message': {'role':'user', 'content':source}}) + '\n')
            project, foreground = root / f'project-{i}', root / f'foreground-{i}'
            project.mkdir(mode=0o700)
            foreground.mkdir(mode=0o700)
            terminal, target = pane(stack, url, token, project)
            work.SESSION = session
            output(terminal, target, shlex.join(map(str, work.pane_fixture(foreground, cli))) + '\n')
            wait((foreground / 'ready').exists, f'foreground {i}', 10)
            notice = work.result(socket, ids, 'notification_current', target)['notice']
            assert notice and notice['kind'] == 'waiting', notice
            selected.append(dict(target, notice_id=notice['notice_id']))
        starts = models / 'runs.jsonl'
        admitted = []
        for socket, notice in zip(sockets, selected, strict=True):
            began = time.monotonic()
            result = work.fetch(socket, ids, notice, {'waiting', 'summarizing'})
            assert result['status'] in ('waiting', 'summarizing')
            admitted.append(began)
        runs = lambda: [json.loads(line) for line in starts.read_text().splitlines()] if starts.exists() else []
        wait(lambda: len(runs()) == 2, 'two active models', 15)
        time.sleep(2)
        assert len(runs()) == 2, len(runs())
        def process_identities():
            return {pid: ssh.process_start(pid) for marker in models.glob('processes.*')
                    if not marker.name.endswith('.tmp') for pid in json.loads(marker.read_text())}
        tracked = process_identities()
        assert len(tracked) == 4 and all(tracked.values()), tracked
        print('admitted six; two models active; four waiting', flush=True)
        wait(lambda: len(runs()) >= 4, 'first timeout frees two slots', 140)
        assert len(runs()) == 4, len(runs())
        current = process_identities()
        tracked.update({pid: start for pid, start in current.items() if start is not None})
        assert len(tracked) == 8, tracked
        queued_sources = {f'queue-source-{i}' for i in range(6)}
        actual = [next((source for source in queued_sources if source in row['prompt']), None) for row in runs()]
        assert None not in actual and len(set(actual)) == 4, actual
        queued = [i for i in range(6) if f'queue-source-{i}' not in actual]
        assert len(queued) == 2, queued
        print('two timed out and next two started; still queued:', queued, flush=True)
        # Do not poll early: observe real deadline, without changing the product timeout.
        for i in queued:
            remaining = admitted[i] + 181 - time.monotonic()
            if remaining > 0:
                time.sleep(remaining)
            sockets[i] = connect()
            value = work.fetch(sockets[i], ids, selected[i], {'error'})
            assert value['status'] == 'error' and len(runs()) == 4, (i, value, len(runs()))
            print(f'queued {i}: error after {time.monotonic() - admitted[i]:.1f}s; model starts still 4', flush=True)
        # Release running work and prove capacity can be used again with explicit refresh.
        (models / 'release').touch()
        for i in range(6):
            if i not in queued:
                sockets[i] = connect()
                work.fetch(sockets[i], ids, selected[i], {'ready', 'error'})
        retry = work.result(sockets[queued[0]], ids, 'notification_summary', dict(selected[queued[0]], refresh=True))
        assert retry['status'] in ('waiting', 'summarizing'), retry
        work.fetch(sockets[queued[0]], ids, selected[queued[0]], {'ready'})
        assert len(runs()) == 5
        wait(lambda: all(ssh.process_start(pid) != start for pid, start in tracked.items()), 'model process and child reclamation', 10)
        print('explicit retry after expiry succeeded; four held models and children reclaimed', flush=True)


if __name__ == '__main__':
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:3]]
    if len(sys.argv) == 5 and sys.argv[3] == '--isolated':
        assert os.readlink('/proc/self/ns/net') != sys.argv[4]
        main(*paths)
    else:
        assert len(sys.argv) == 3
        subprocess.run(['unshare', '--user', '--map-root-user', '--net', '--', 'bash', '-c',
                        'ip link set lo up; exec "$@"', 'fixture', sys.executable,
                        str(Path(__file__).resolve()), *(str(path) for path in paths),
                        '--isolated', os.readlink('/proc/self/ns/net')], check=True, timeout=240)
