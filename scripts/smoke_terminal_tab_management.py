"""Exercise local tab management through an outer TTY and real child PTYs.

The management connection only creates the initial workspace and observes state.
The input and visible result under test always travel through the outer TTY.
"""
import json
from contextlib import ExitStack, contextmanager
import os
import re
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import time
import uuid

from smoke_terminal_default_launch import outer, pane_run, leave
from smoke_terminal_input import create_pane, start_probe
from terminal_git_readiness import ready as ack_ready
from smoke_terminal_agent_fork import LocalTap, LocalTapHandler
import smoke_machine_ssh as ssh
from native_ws import WebSocket
from smoke_terminal_viewer import (COLUMNS, ROWS, OPEN, fixture, login, screen,
                                   ManagementTap, ManagementHandler, management_tap, query_session, resize)

INNER = r'''#!/usr/bin/python3
import os
from pathlib import Path
import tty
tty.setraw(0)
pid = str(os.getpid())
os.write(1, ('\x1b[2J\x1b[HCHILD_' + pid).encode())
f = os.open(str(Path.cwd() / ('received_' + pid)), os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)
while data := os.read(0, 8192):
    os.write(f, data)
    os.write(1, b'\x1b[2;1H\x1b[2KRESPONSE_' + data)
'''


def snapshot(url, cookie):
    code, _, result = fixture.http(url, 'GET', '/api/v1/state', cookie=cookie)
    assert code == 200
    return result['snapshot']


COLUMNS, ROWS = 132, 43


def frame(tty, text, log, name, *, after=0, predicate=None):
    deadline = time.monotonic() + 20
    while True:
        current = screen(tty.data, (COLUMNS, ROWS))
        if len(tty.data) > after and text in '\n'.join(current['lines']) and (predicate is None or predicate(current)): 
            (log / (name + '.screen.json')).write_text(json.dumps(current, ensure_ascii=False, indent=2))
            return current
        remaining = deadline - time.monotonic()
        assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
        if select.select([tty.fd], [], [], min(remaining, .1))[0]:
            tty.receive(remaining, text.encode())



def normal(tty, pane, label, log, name, *, after=0):
    def matches(current):
        lines = current['lines']
        return (('input ' + pane[:8]) in lines[0] and (not label or label in lines[0])
                and not any('Rename tab' in line or 'Close tab' in line for line in lines))
    return frame(tty, 'input ' + pane[:8], log, name, after=after, predicate=matches)


def receipt_for(tty, root, log, name):
    current = frame(tty, 'CHILD_', log, name)
    match = re.search(r'CHILD_(\d+)', '\n'.join(current['lines']))
    assert match
    path = root / ('received_' + match.group(1))
    fixture.until(path.exists, timeout=20)
    return path


def fence(tty, receipt, log, name):
    # A dropped input before ACK is retried as a distinct harmless probe.
    # The actual receipt, not a delay, establishes readiness for the next key.
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        marker = ('F' + uuid.uuid4().hex[:10]).encode()
        send(tty, marker, log)
        end = min(deadline, time.monotonic() + .4)
        while time.monotonic() < end:
            if marker in receipt.read_bytes():
                frame(tty, 'RESPONSE_' + marker.decode(), log, name)
                return
            if select.select([tty.fd], [], [], .05)[0]:
                tty.receive(.1, marker)
    raise AssertionError(name + ': fresh PTY input was never received')

def send(tty, data, log):
    with (log / 'input.bin').open('ab') as output:
        output.write(data)
    assert os.write(tty.fd, data) == len(data)


def wait_value(fn, predicate):
    result = [None]
    def check():
        result[0] = fn()
        return predicate(result[0])
    fixture.until(check, timeout=20)
    return result[0]



class PrivateHandler(LocalTapHandler):
    def request_seen(self, start, headers):
        self.server.starts.append(start)


class PrivateTap(LocalTap):
    def __init__(self, origin, state, proxy_state):
        super().__init__(origin, state, proxy_state)
        self.starts = []
        self.RequestHandlerClass = PrivateHandler


@contextmanager
def tapped_outer(soda, arguments, pid_path, cwd, env, *, origin):
    arguments = list(arguments)
    index = arguments.index('--state-dir') + 1
    state = Path(arguments[index])
    proxy = Path(cwd) / 'tab-management-proxy-state'
    with management_tap(origin, lambda endpoint: PrivateTap(endpoint, state, proxy)) as tap:
        arguments[index] = str(proxy)
        with outer(soda, arguments, pid_path, cwd, env) as (tty, attrs):
            tty.git_tap = tap
            yield tty, attrs

def run_case(soda, root, log, explicit):
    root.mkdir()
    log.mkdir()
    state = root / 'state-home' / 'sodashitsu-rust' if not explicit else root / 'state'
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'XDG_STATE_HOME': str(root / 'state-home'),
           'LANG': 'C.UTF-8', 'TERM': 'xterm-256color'}
    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, original_run = create_pane(url, cookie, root, program)
        initial = snapshot(url, cookie)
        [workspace] = initial['workspaces']
        [original] = workspace['tabs']
        args = ['--state-dir', str(state)] if explicit else []
        viewer = (tapped_outer(soda, args, root / 'viewer.pid', root, env, origin=url)
                  if explicit else outer(soda, args, root / 'viewer.pid', root, env))
        with viewer as (tty, attrs):
            try:
                send(tty, b'\n', log)
                start = start_probe(tty)
                tty.until(OPEN, start)
                resize(tty.fd, COLUMNS, ROWS)
                initial_frame = frame(tty, 'CHILD_', log, 'original')
                match = re.search(r'CHILD_(\d+)', '\n'.join(initial_frame['lines']))
                assert match
                receipt = root / ('received_' + match.group(1))
                fixture.until(receipt.exists, timeout=20)
                if explicit:
                    ack_ready(tty, pane, COLUMNS, ROWS, received=receipt)
                else:
                    fence(tty, receipt, log, 'original-ready')
                send(tty, b'\x02cGHOST_ADD', log)
                state_after = wait_value(lambda: snapshot(url, cookie),
                    lambda s: len(s['workspaces'][0]['tabs']) == 2)
                child = next(t for t in state_after['workspaces'][0]['tabs'] if t['id'] != original['id'])
                child_pane = child['panes'][0]['id']
                child_run = pane_run(url, cookie, child_pane)
                def child_visible(current):
                    seen = re.search(r'CHILD_(\d+)', '\n'.join(current['lines']))
                    return ('input ' + child_pane[:8] in current['lines'][0]
                            and seen is not None and seen.group(1) != match.group(1))
                child_frame = frame(tty, 'CHILD_', log, 'added', predicate=child_visible)
                child_pid = re.search(r'CHILD_(\d+)', '\n'.join(child_frame['lines']))
                assert child_pid and child_pid.group(1) != match.group(1)
                child_receipt = root / ('received_' + child_pid.group(1))
                fixture.until(child_receipt.exists, timeout=20)
                normal(tty, child_pane, '', log, 'child-normal')
                fence(tty, child_receipt, log, 'child-response')
                assert b'GHOST_ADD' not in receipt.read_bytes()
                assert b'GHOST_ADD' not in child_receipt.read_bytes()
                for number, label in enumerate(('操舵室一', '操舵室二'), 1):
                    offset = len(tty.data)
                    send(tty, b'\x02,', log)
                    frame(tty, 'Rename tab', log, f'rename-dialog-{number}', after=offset)
                    send(tty, b'\x15', log)
                    send(tty, label.encode() if number == 1 else b'\x1b[200~' + label.encode() + b'\x1b[201~', log)
                    frame(tty, label, log, f'draft-{number}')
                    offset = len(tty.data)
                    send(tty, b'\r', log)
                    wait_value(lambda: snapshot(url, cookie), lambda s: any(
                        t['id'] == child['id'] and t.get('label') == label
                        for t in s['workspaces'][0]['tabs']))
                    normal(tty, child_pane, label, log, f'rename-{number}', after=offset)
                    fence(tty, child_receipt, log, f'rename-ready-{number}')
                offset = len(tty.data)
                send(tty, b'\x02,', log)
                frame(tty, 'Rename tab', log, 'cancel-rename-dialog', after=offset)
                send(tty, b'\x15CANCELLED_NAME', log)
                frame(tty, 'CANCELLED_NAME', log, 'cancel-rename-draft')
                offset = len(tty.data)
                send(tty, b'\x03GHOST_CANCEL', log)
                normal(tty, child_pane, '操舵室二', log, 'rename-cancelled', after=offset)
                fence(tty, child_receipt, log, 'rename-cancel-ready')
                current = snapshot(url, cookie)
                assert next(t for t in current['workspaces'][0]['tabs'] if t['id'] == child['id'])['label'] == '操舵室二'
                assert b'GHOST_CANCEL' not in receipt.read_bytes()
                assert b'GHOST_CANCEL' not in child_receipt.read_bytes()
                offset = len(tty.data)
                send(tty, b'\x02&', log)
                frame(tty, 'Close tab', log, 'close-dialog', after=offset)
                send(tty, b'\r\x1b[200~y\x1b[201~', log)
                offset = len(tty.data)
                send(tty, b'n', log)
                normal(tty, child_pane, '操舵室二', log, 'cancelled', after=offset)
                fence(tty, child_receipt, log, 'cancel-ready')
                assert len(snapshot(url, cookie)['workspaces'][0]['tabs']) == 2
                assert pane_run(url, cookie, pane) == original_run
                assert pane_run(url, cookie, child_pane) == child_run
                offset = len(tty.data)
                send(tty, b'\x02&', log)
                frame(tty, 'Close tab', log, 'close-confirm', after=offset)
                send(tty, b'y', log)
                wait_value(lambda: snapshot(url, cookie), lambda s: len(s['workspaces'][0]['tabs']) == 1)
                normal(tty, pane, '', log, 'returned')
                assert pane_run(url, cookie, pane) == original_run
                code, _, status = fixture.http(url, 'GET', f'/api/v1/panes/{child_pane}/status', cookie=cookie)
                assert code in (404, 410) or (code == 200 and status['status'] != 'running')
                fixture.until(lambda: not Path('/proc', child_pid.group(1)).exists(), timeout=20)
                fence(tty, receipt, log, 'original-response')
                (log / 'identity.json').write_text(json.dumps({'original_tab': original['id'], 'original_pane': pane,
                    'original_run': original_run, 'child_tab': child['id'], 'child_pane': child_pane,
                    'child_run': child_run}, indent=2))
                if explicit:
                    starts = [x for x in tty.git_tap.starts if b'/api/v1/terminal/manage-tab' in x]
                    assert len(starts) == 4, starts
                    (log / 'manage-requests.txt').write_bytes(b'\n'.join(starts))
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)
    print(f'ok {log.name}: add, rename twice, cancel, close and same-run return', flush=True)




def lost_add_reply_case(soda, root, log):
    """Drop an applied add's reply and verify no retry from the real TUI."""
    root.mkdir()
    log.mkdir()
    state = root / 'state'
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'LANG': 'C.UTF-8',
           'TERM': 'xterm-256color'}
    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, root, program)
        initial = snapshot(url, cookie)
        [workspace] = initial['workspaces']
        [original] = workspace['tabs']
        with tapped_outer(soda, ['--state-dir', str(state)], root / 'viewer.pid',
                          root, env, origin=url) as (tty, attrs):
            try:
                send(tty, b'\n', log)
                start = start_probe(tty)
                tty.until(OPEN, start)
                resize(tty.fd, COLUMNS, ROWS)
                normal(tty, pane, '', log, 'original')
                receipt = receipt_for(tty, root, log, 'original-child')
                ack_ready(tty, pane, COLUMNS, ROWS, received=receipt)
                gate = tty.git_tap.hold_http_response('POST /api/v1/terminal/manage-tab ')
                offset = len(tty.data)
                send(tty, b'\x02c', log)
                assert gate.held.wait(20), 'applied add reply was not received by the proxy'
                assert gate.response is not None
                status_line = gate.response.split(b'\r\n', 1)[0]
                assert status_line.startswith(b'HTTP/1.1 200 ') or status_line == b'HTTP/1.1 200'
                (log / 'held-response-status.txt').write_bytes(status_line + b'\n')
                applied = wait_value(lambda: snapshot(url, cookie),
                    lambda s: len(s['workspaces'][0]['tabs']) == 2)
                child = next(t for t in applied['workspaces'][0]['tabs'] if t['id'] != original['id'])
                child_pane = child['panes'][0]['id']
                child_run = pane_run(url, cookie, child_pane)
                # Do not release the gate: its timeout closes the connection after
                # the upstream has committed, without forwarding the response.
                frame(tty, 'Tab operation outcome unknown; inspect current tabs', log,
                      'outcome-unknown', after=offset)
                normal(tty, pane, '', log, 'original-after-unknown', after=offset)
                fence(tty, receipt, log, 'original-after-unknown-ready')
                starts = [x for x in tty.git_tap.starts if b'/api/v1/terminal/manage-tab' in x]
                assert len(starts) == 1, starts
                (log / 'manage-requests.txt').write_bytes(b'\n'.join(starts) + b'\n')
                assert len(snapshot(url, cookie)['workspaces'][0]['tabs']) == 2
                assert pane_run(url, cookie, pane) == run
                offset = len(tty.data)
                send(tty, b'\x02n', log)
                normal(tty, child_pane, '', log, 'child-selected', after=offset)
                child_receipt = receipt_for(tty, root, log, 'child')
                assert child_receipt != receipt
                fence(tty, child_receipt, log, 'child-ready')
                assert pane_run(url, cookie, child_pane) == child_run
                assert len([x for x in tty.git_tap.starts if b'/api/v1/terminal/manage-tab' in x]) == 1
                (log / 'identity.json').write_text(json.dumps({'original_tab': original['id'],
                    'original_pane': pane, 'original_run': run, 'child_tab': child['id'],
                    'child_pane': child_pane, 'child_run': child_run}, indent=2))
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)
    print('ok lost-add-reply: applied once, reported unknown, and child remained selectable', flush=True)


def spawn_rejection_case(soda, root, log):
    """An unlaunchable saved shell rejects add without disturbing the live run."""
    root.mkdir()
    log.mkdir()
    state = root / 'state'
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'LANG': 'C.UTF-8',
           'TERM': 'xterm-256color'}
    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, root, program)
        before = snapshot(url, cookie)
        [workspace] = before['workspaces']
        [tab] = workspace['tabs']
        with tapped_outer(soda, ['--state-dir', str(state)], root / 'viewer.pid',
                          root, env, origin=url) as (tty, attrs):
            try:
                send(tty, b'\n', log)
                start = start_probe(tty)
                tty.until(OPEN, start)
                resize(tty.fd, COLUMNS, ROWS)
                normal(tty, pane, '', log, 'original')
                receipt = receipt_for(tty, root, log, 'original-child')
                ack_ready(tty, pane, COLUMNS, ROWS, received=receipt)
                program.unlink()
                offset = len(tty.data)
                send(tty, b'\x02c', log)
                frame(tty, 'Tab creation rejected: shell could not start', log,
                      'spawn-rejected', after=offset)
                normal(tty, pane, '', log, 'original-after-rejection', after=offset)
                fence(tty, receipt, log, 'original-after-rejection-ready')
                after = snapshot(url, cookie)
                assert len(after['workspaces']) == 1
                assert after['workspaces'][0]['id'] == workspace['id']
                assert [item['id'] for item in after['workspaces'][0]['tabs']] == [tab['id']]
                assert pane_run(url, cookie, pane) == run
                starts = [x for x in tty.git_tap.starts if b'/api/v1/terminal/manage-tab' in x]
                assert len(starts) == 1, starts
                (log / 'manage-requests.txt').write_bytes(b'\n'.join(starts) + b'\n')
                (log / 'identity.json').write_text(json.dumps({'workspace': workspace['id'],
                    'tab': tab['id'], 'pane': pane, 'run': run}, indent=2))
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)
    print('ok spawn-rejection: add rejected and original run remained usable', flush=True)

def persistence_case(soda, root, log):
    """Restart the server separately from the live-run return scenario."""
    root.mkdir()
    log.mkdir()
    state = root / 'state'
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'LANG': 'C.UTF-8', 'TERM': 'xterm-256color'}
    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, root, program)
        [workspace] = snapshot(url, cookie)['workspaces']
        [tab] = workspace['tabs']
        with outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env) as (tty, attrs):
            try:
                send(tty, b'\n', log)
                start = start_probe(tty)
                tty.until(OPEN, start)
                resize(tty.fd, COLUMNS, ROWS)
                normal(tty, pane, '', log, 'before-rename')
                receipt = receipt_for(tty, root, log, 'persistence-child')
                fence(tty, receipt, log, 'persistence-ready')
                offset = len(tty.data)
                send(tty, b'\x02,', log)
                frame(tty, 'Rename tab', log, 'rename-dialog', after=offset)
                send(tty, b'\x15', log)
                send(tty, '保存名'.encode(), log)
                frame(tty, '保存名', log, 'rename-draft')
                offset = len(tty.data)
                send(tty, b'\r', log)
                wait_value(lambda: snapshot(url, cookie), lambda s: s['workspaces'][0]['tabs'][0]['label'] == '保存名')
                normal(tty, pane, '保存名', log, 'saved-name', after=offset)
                fence(tty, receipt, log, 'saved-ready')
                leave(tty, start, attrs)
            finally:
                (log / 'before-restart.bin').write_bytes(tty.data)
    with fixture.server(state, env, root) as (_, url, _):
        cookie = login(url, token)
        [restored] = snapshot(url, cookie)['workspaces']
        [restored_tab] = restored['tabs']
        assert restored['id'] == workspace['id'] and restored_tab['id'] == tab['id']
        assert restored_tab['label'] == '保存名' and restored_tab['panes'][0]['id'] == pane
        with outer(soda, ['--state-dir', str(state)], root / 'again.pid', root, env) as (tty, attrs):
            try:
                send(tty, b'\n', log)
                start = start_probe(tty)
                tty.until(OPEN, start)
                resize(tty.fd, COLUMNS, ROWS)
                normal(tty, pane, '保存名', log, 'after-restart')
                receipt = receipt_for(tty, root, log, 'restart-child')
                fence(tty, receipt, log, 'restart-ready')
                assert pane_run(url, cookie, pane) != run
                leave(tty, start, attrs)
            finally:
                (log / 'after-restart.bin').write_bytes(tty.data)
    print('ok persistence: saved tab UUID and name after a separate server restart', flush=True)


def last_tab_case(soda, root, log):
    root.mkdir()
    log.mkdir()
    state = root / 'state'
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'LANG': 'C.UTF-8', 'TERM': 'xterm-256color'}
    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, _ = create_pane(url, cookie, root, program)
        with outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env) as (tty, attrs):
            try:
                send(tty, b'\n', log)
                start = start_probe(tty)
                tty.until(OPEN, start)
                resize(tty.fd, COLUMNS, ROWS)
                normal(tty, pane, '', log, 'last-tab')
                receipt = receipt_for(tty, root, log, 'last-child')
                fence(tty, receipt, log, 'last-ready')
                offset = len(tty.data)
                send(tty, b'\x02&', log)
                frame(tty, 'Close tab', log, 'last-confirm', after=offset)
                send(tty, b'y', log)
                tty.until(b'Last tab closed', start, timeout=20)
                tty.until(b'VIEWER_STATUS_0', start, timeout=20)
                wait_value(lambda: snapshot(url, cookie), lambda s: not s['workspaces'])
                assert not snapshot(url, cookie)['workspaces'], 'last tab was recreated'
                import termios
                assert termios.tcgetattr(tty.fd) == attrs
            finally:
                (log / 'outer.bin').write_bytes(tty.data)
    print('ok last-tab: normal exit without recreating a workspace', flush=True)




def stopped_case(soda, root, log):
    root.mkdir()
    log.mkdir()
    state = root / 'state'
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'LANG': 'C.UTF-8', 'TERM': 'xterm-256color'}
    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, root, program)
        control = WebSocket(url, query_session(cookie))
        try:
            code, _, _ = fixture.http(url, 'POST', f'/api/v1/panes/{pane}/stop', cookie=cookie,
                extra_headers={'soda-connection-id': control.connection, 'soda-run-id': run})
            assert code == 200
        finally:
            control.socket.close()
        with outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env) as (tty, attrs):
            try:
                send(tty, b'\n', log)
                start = start_probe(tty)
                tty.until(OPEN, start)
                resize(tty.fd, COLUMNS, ROWS)
                frame(tty, 'no running pane', log, 'stopped')
                offset = len(tty.data)
                send(tty, b'\x02,', log)
                frame(tty, 'Rename tab', log, 'stopped-rename-dialog', after=offset)
                send(tty, '停止中'.encode(), log)
                frame(tty, '停止中', log, 'stopped-draft')
                offset = len(tty.data)
                send(tty, b'\r', log)
                wait_value(lambda: snapshot(url, cookie),
                    lambda s: s['workspaces'][0]['tabs'][0]['label'] == '停止中')
                frame(tty, 'no running pane', log, 'stopped-renamed', after=offset,
                      predicate=lambda f: '停止中' in f['lines'][0] and not any(
                          'Rename tab' in line or 'Close tab' in line for line in f['lines']))
                code, _, status = fixture.http(url, 'GET', f'/api/v1/panes/{pane}/status', cookie=cookie)
                assert code == 200 and status['status'] == 'exited'
                assert status['run_id'] == run and status['pid'] is None
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)
    print('ok stopped tab: rename saved without starting its pane', flush=True)

class RecordingHandler(ManagementHandler):
    def request_seen(self, start, headers):
        self.server.starts.append(start)


class RecordingTap(ManagementTap):
    def __init__(self, origin):
        self.starts = []
        super().__init__(origin, handler=RecordingHandler)


def fixed_case(soda, root, log):
    root.mkdir()
    log.mkdir()
    state = root / 'state'
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'LANG': 'C.UTF-8', 'TERM': 'xterm-256color'}
    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, _ = create_pane(url, cookie, root, program)
        [workspace] = snapshot(url, cookie)['workspaces']
        [tab] = workspace['tabs']
        with management_tap(url, RecordingTap) as tap:
            args = ['tui', '--input', '--url', tap.url, '--tab', tab['id']]
            with outer(soda, args, root / 'viewer.pid', root,
                       dict(env, SODA_SESSION=query_session(cookie))) as (tty, attrs):
                try:
                    send(tty, b'\n', log)
                    start = start_probe(tty)
                    tty.until(OPEN, start)
                    resize(tty.fd, COLUMNS, ROWS)
                    normal(tty, pane, '', log, 'fixed')
                    receipt = receipt_for(tty, root, log, 'fixed-child')
                    fence(tty, receipt, log, 'fixed-ready')
                    before = snapshot(url, cookie)
                    for index, key in enumerate((b'c', b',', b'&')):
                        offset = len(tty.data)
                        send(tty, b'\x02' + key, log)
                        frame(tty, 'Tab management is available', log, 'fixed-refusal-' + str(index), after=offset)
                        fence(tty, receipt, log, 'fixed-ready-' + str(index))
                    assert snapshot(url, cookie) == before
                    assert not any(b'/api/v1/terminal/manage-tab' in item for item in tap.starts)
                    leave(tty, start, attrs)
                finally:
                    (log / 'outer.bin').write_bytes(tty.data)
    print('ok fixed tab: management refused without a request', flush=True)

def remote_case(soda, root, log):
    """Use the existing private OpenSSH peer and observe the actual TUI."""
    root.mkdir(mode=0o700)
    log.mkdir()
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'TMPDIR': str(root),
           'LANG': 'C.UTF-8', 'TERM': 'xterm-256color'}
    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    astate, bstate = root / 'state-a', root / 'state-b'
    ssh.binary = soda
    with ExitStack() as stack:
        _, burl, btoken = stack.enter_context(ssh.server(bstate, env, root))
        bcookie = login(burl, btoken)
        create_pane(burl, bcookie, root, program)
        instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
        peer = ssh.Peer(root, bstate, instance)
        stack.callback(peer.close)
        requests = {}
        def observe(direction, kind, channel, payload):
            if direction == 'a' and kind == 11:
                requests.setdefault(channel, bytearray()).extend(payload)
        peer.frame_hook = observe
        ssh.catalog(astate, bstate)
        aenv = ssh.ssh_environment(root, env, peer)
        _, aurl, atoken = stack.enter_context(ssh.server(astate, aenv, root))
        acookie = login(aurl, atoken)
        create_pane(aurl, acookie, root, program)
        tty, attrs = stack.enter_context(outer(soda, ['--state-dir', str(astate)], root / 'viewer.pid', root, aenv))
        try:
            send(tty, b'\n', log)
            start = start_probe(tty)
            tty.until(OPEN, start)
            resize(tty.fd, COLUMNS, ROWS)
            local_receipt = receipt_for(tty, root, log, 'local')
            fence(tty, local_receipt, log, 'local-ready')
            for keys, marker in ((b'\x02m', 'Machine / arrows select'),
                                 (b'\x1b[B', '> private native B'),
                                 (b'\r', 'Workspace / arrows select'),
                                 (b'\r', 'Tab / arrows select'),
                                 (b'\r', 'Pane / arrows select'),
                                 (b'\r', 'private native B')):
                offset = len(tty.data)
                send(tty, keys, log)
                frame(tty, marker, log, 'remote-step-' + str(offset), after=offset)
            remote_receipt = receipt_for(tty, root, log, 'remote-child')
            assert remote_receipt != local_receipt
            fence(tty, remote_receipt, log, 'remote-ready')
            before_a = snapshot(aurl, acookie)
            before = snapshot(burl, bcookie)
            for index, key in enumerate((b'c', b',', b'&')):
                offset = len(tty.data)
                send(tty, b'\x02' + key, log)
                frame(tty, 'Tab management is available', log, 'remote-refusal-' + str(index), after=offset)
                fence(tty, remote_receipt, log, 'remote-ready-' + str(index))
            assert snapshot(aurl, acookie) == before_a
            assert snapshot(burl, bcookie) == before
            assert any(b'GET /api/v1/ws ' in data for data in requests.values()), 'remote WS request was not observed'
            assert not any(b'/api/v1/terminal/manage-tab' in data for data in requests.values())
            (log / 'remote-observation.txt').write_text(
                f'observed remote WS request; channels: {len(requests)}; manage-tab requests: 0\n')
            leave(tty, start, attrs)
        finally:
            (log / 'outer.bin').write_bytes(tty.data)
    print('ok remote: tab management refused without a remote request', flush=True)

def main(soda, log):
    subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
    with tempfile.TemporaryDirectory(prefix='soda-tab-management-') as directory:
        root = Path(directory)
        run_case(soda, root / 'default', log / 'default', False)
        run_case(soda, root / 'explicit', log / 'explicit', True)
        lost_add_reply_case(soda, root / 'lost-add-reply', log / 'lost-add-reply')
        spawn_rejection_case(soda, root / 'spawn-rejection', log / 'spawn-rejection')
        persistence_case(soda, root / 'persistence', log / 'persistence')
        last_tab_case(soda, root / 'last-tab', log / 'last-tab')
        stopped_case(soda, root / 'stopped', log / 'stopped')
        fixed_case(soda, root / 'fixed', log / 'fixed')
        remote_case(soda, root / 'remote', log / 'remote')


if __name__ == '__main__':
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    log = Path(os.environ['SODA_TEST_TUI_TAB_MANAGEMENT_LOGDIR'])
    assert log.is_absolute() and log.is_dir()
    if len(sys.argv) == 3 and sys.argv[2] == '--isolated':
        main(binary, log)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
                        '--pid', '--fork', '--kill-child', '--mount-proc', '--net', sys.executable,
                        str(Path(__file__).resolve()), binary, '--isolated'], check=True)
