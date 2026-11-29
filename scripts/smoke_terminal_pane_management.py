"""Pane management through a real outer terminal and isolated server."""
import json
import os
import select
from pathlib import Path
import subprocess
import sys
import tempfile
import termios
import threading

from smoke_terminal_workspace_management import (setup, launch, normal, one_outer_read,
    held_ok)
from smoke_terminal_tab_management import (fixture, login, outer, tapped_outer, frame,
    receipt_for, fence, send, wait_value, snapshot, pane_run, leave, COLUMNS, ROWS)
from smoke_terminal_cycle import edit, split
from smoke_terminal_input import create_pane

PATH = b'/api/v1/terminal/manage-pane'


def pane_state(url, cookie, pane):
    return next((p for w in snapshot(url, cookie)['workspaces'] for t in w['tabs']
                 for p in t['panes'] if p['id'] == pane), None)


def status(url, cookie, pane):
    code, _, body = fixture.http(url, 'GET', f'/api/v1/panes/{pane}/status', cookie=cookie)
    assert code == 200
    return body


def dialog(tty, key, log, name):
    offset = len(tty.data)
    send(tty, b'\x02' + key, log)
    title = 'Rename pane' if key == b'P' else 'Close pane'
    def complete(f):
        lines = f['lines']
        return (lines[0] == title and
                (('Enter: rename / Esc: cancel / Ctrl+U: clear' in lines[2]
                  and not f['cursorHidden'] and f['cursor'][1] == 3) if key == b'P'
                 else 'y: close / n, Esc: cancel (Enter does not close)' in lines[4]))
    return frame(tty, title, log, name, after=offset, predicate=complete)


def selected_receipt(tty, url, cookie, pane, root, log, tag):
    pid = status(url, cookie, pane)['pid']
    assert pid is not None
    receipt = root / ('received_' + str(pid))
    fixture.until(receipt.exists, timeout=20)
    frame(tty, 'CHILD_' + str(pid), log, tag,
          predicate=lambda f: 'input ' + pane[:8] in f['lines'][0])
    return receipt


def launch_split(tty, url, cookie, pane, root, log, tapped=False):
    from smoke_terminal_tab_management import start_probe, resize, OPEN
    send(tty, b'\n', log)
    start = start_probe(tty)
    tty.until(OPEN, start)
    resize(tty.fd, COLUMNS, ROWS)
    normal(tty, pane, log, 'original')
    receipt = selected_receipt(tty, url, cookie, pane, root, log, 'original-selected-child')
    if tapped:
        run = pane_run(url, cookie, pane)
        fixture.until(lambda: any(c.get('method') == 'pane_ack' and
            c.get('params', {}).get('pane_id') == pane and
            c.get('params', {}).get('run_id') == run for c in tty.git_tap.commands), timeout=20)
    fence(tty, receipt, log, 'original-ready')
    return start, receipt


def rename(tty, url, cookie, pane, receipt, value, log, tag):
    dialog(tty, b'P', log, tag + '-dialog')
    send(tty, b'\x15' + (value or '').encode(), log)
    if value:
        frame(tty, value, log, tag + '-draft')
    offset = len(tty.data)
    send(tty, b'\r', log)
    wait_value(lambda: pane_state(url, cookie, pane), lambda p: p is not None and p['label'] == value)
    normal(tty, pane, log, tag + '-normal', after=offset)
    fence(tty, receipt, log, tag + '-ready')


def persistence(soda, root, log, explicit):
    state, env, program = setup(root, log, explicit)
    fixture.binary = soda
    args = ['--state-dir', str(state)] if explicit else []
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        first, first_run = create_pane(url, cookie, root, program)
        second, second_run = split(url, cookie, first, root, program)
        # Set saved focus explicitly, then choose the other pane locally.
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': second})
        with outer(soda, args, root / 'viewer.pid', root, env) as (tty, attrs):
            try:
                start, second_receipt = launch_split(tty, url, cookie, second, root, log)
                offset = len(tty.data)
                send(tty, b'\x02\t', log)
                normal(tty, first, log, 'selected-other', after=offset)
                first_receipt = selected_receipt(tty, url, cookie, first, root, log, 'first-child')
                fence(tty, first_receipt, log, 'selected-ready')
                assert pane_run(url, cookie, first) == first_run and pane_run(url, cookie, second) == second_run
                rename(tty, url, cookie, first, first_receipt, '操舵室日本語', log, 'name')
                assert pane_state(url, cookie, second)['label'] is None
                assert snapshot(url, cookie)['focus']['pane_id'] == second
                leave(tty, start, attrs)
            finally:
                (log / 'first.bin').write_bytes(tty.data)
    with fixture.server(state, env, root) as (_, url, _):
        cookie = login(url, token)
        assert pane_state(url, cookie, first)['label'] == '操舵室日本語'
        with outer(soda, args, root / 'viewer.pid', root, env) as (tty, attrs):
            try:
                start, _ = launch_split(tty, url, cookie, second, root, log)
                send(tty, b'\x02\t', log)
                normal(tty, first, log, 'restart-selected')
                receipt = selected_receipt(tty, url, cookie, first, root, log, 'restart-first')
                fence(tty, receipt, log, 'restart-ready')
                frame(tty, '操舵室日本語', log, 'restored-name')
                rename(tty, url, cookie, first, receipt, None, log, 'clear')
                leave(tty, start, attrs)
            finally:
                (log / 'second.bin').write_bytes(tty.data)
    with fixture.server(state, env, root) as (_, url, _):
        cookie = login(url, token)
        assert pane_state(url, cookie, first)['label'] is None
        with outer(soda, args, root / 'viewer.pid', root, env) as (tty, attrs):
            try:
                start, _ = launch_split(tty, url, cookie, second, root, log)
                send(tty, b'\x02\t', log)
                normal(tty, first, log, 'clear-restart-selected')
                receipt = selected_receipt(tty, url, cookie, first, root, log, 'clear-restart-first')
                assert '操舵室日本語' not in '\n'.join(frame(tty, 'input ' + first[:8], log, 'restored-clear')['lines'])
                fence(tty, receipt, log, 'clear-ready')
                leave(tty, start, attrs)
            finally:
                (log / 'third.bin').write_bytes(tty.data)


def close_and_cancel(soda, root, log):
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        first, first_run = create_pane(url, cookie, root, program)
        second, second_run = split(url, cookie, first, root, program)
        first_status, second_status = status(url, cookie, first), status(url, cookie, second)
        with tapped_outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env, origin=url) as (tty, attrs):
            try:
                start, second_receipt = launch_split(tty, url, cookie, second, root, log, True)
                first_receipt = root / ('received_' + str(first_status['pid']))
                fixture.until(first_receipt.exists, timeout=20)
                rename(tty, url, cookie, second, second_receipt, '操舵の端末', log, 'named-pane')
                frame(tty, '操舵の端末', log, 'named-pane-heading',
                      predicate=lambda f: 'input ' + second[:8] in f['lines'][0])
                assert pane_run(url, cookie, second) == second_run
                dialog(tty, b'P', log, 'draft-dialog')
                send(tty, b'\x15DISCARDED', log)
                frame(tty, 'DISCARDED', log, 'draft')
                offset = len(tty.data)
                send(tty, b'\x03GHOST_DRAFT', log)
                normal(tty, second, log, 'draft-cancel', after=offset)
                fence(tty, second_receipt, log, 'draft-cancel-ready')
                assert pane_state(url, cookie, second)['label'] == '操舵の端末'
                dialog(tty, b'P', log, 'draft-again')
                assert 'DISCARDED' not in '\n'.join(frame(tty, 'Rename pane', log, 'draft-empty')['lines'])
                send(tty, b'\x1b', log)
                normal(tty, second, log, 'draft-escape')
                fence(tty, second_receipt, log, 'draft-escape-ready')
                for i, cancel in enumerate((b'n', b'\x1b', b'\x03')):
                    dialog(tty, b'x', log, f'close-dialog-{i}')
                    one_outer_read(tty, b'\r', root, log, f'enter-{i}')
                    one_outer_read(tty, b'\x1b[200~y', root, log, f'paste-start-{i}')
                    one_outer_read(tty, b'\x1b[201~', root, log, f'paste-end-{i}')
                    one_outer_read(tty, b'\x1b[<0;2;2M', root, log, f'mouse-{i}')
                    one_outer_read(tty, b'yNO', root, log, f'compound-{i}')
                    assert pane_state(url, cookie, second) is not None
                    offset = len(tty.data)
                    send(tty, cancel if cancel == b'\x1b' else cancel + b'GHOST_CANCEL', log)
                    normal(tty, second, log, f'cancel-{i}', after=offset)
                    fence(tty, second_receipt, log, f'cancel-ready-{i}')
                    assert pane_state(url, cookie, second)['label'] == '操舵の端末'
                final_dialog = dialog(tty, b'x', log, 'close-final')
                assert '操舵の端末' in final_dialog['lines'][1]
                offset = len(tty.data)
                send(tty, b'y', log)
                wait_value(lambda: pane_state(url, cookie, second), lambda p: p is None)
                normal(tty, first, log, 'survivor', after=offset)
                fixture.until(lambda: not Path('/proc', str(second_status['pid'])).exists(), timeout=20)
                assert Path('/proc', str(first_status['pid'])).exists()
                assert pane_run(url, cookie, first) == first_run
                fence(tty, first_receipt, log, 'survivor-ready')
                assert b'GHOST_DRAFT' not in first_receipt.read_bytes() + second_receipt.read_bytes()
                assert b'GHOST_CANCEL' not in first_receipt.read_bytes() + second_receipt.read_bytes()
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)


def last(soda, root, log):
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, _ = create_pane(url, cookie, root, program)
        pid = status(url, cookie, pane)['pid']
        with outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env) as (tty, attrs):
            try:
                start, _ = launch(tty, pane, root, log)
                screen = dialog(tty, b'x', log, 'last-confirm')
                assert 'Close the last workspace and exit TUI' in screen['lines'][2]
                send(tty, b'y', log)
                tty.until(b'Last pane closed', start, timeout=20)
                tty.until(b'VIEWER_STATUS_0', start, timeout=20)
                wait_value(lambda: snapshot(url, cookie), lambda s: not s['workspaces'])
                fixture.until(lambda: not Path('/proc', str(pid)).exists(), timeout=20)
                assert termios.tcgetattr(tty.fd) == attrs
                assert not snapshot(url, cookie)['workspaces']
            finally:
                (log / 'outer.bin').write_bytes(tty.data)


def fixed(soda, root, log, kind, keys=(b'P', b'x'), management_path=PATH):
    from smoke_terminal_tab_management import RecordingTap
    from smoke_terminal_viewer import management_tap, query_session
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, _ = create_pane(url, cookie, root, program)
        tab = snapshot(url, cookie)['workspaces'][0]['tabs'][0]['id']
        with management_tap(url, RecordingTap) as tap:
            args = ['tui', '--input', '--url', tap.url, '--' + kind, tab if kind == 'tab' else pane]
            with outer(soda, args, root / 'viewer.pid', root, dict(env, SODA_SESSION=query_session(cookie))) as (tty, attrs):
                try:
                    if kind == 'pane':
                        from smoke_terminal_tab_management import start_probe, resize, OPEN
                        send(tty, b'\n', log)
                        start = start_probe(tty)
                        tty.until(OPEN, start)
                        resize(tty.fd, COLUMNS, ROWS)
                        frame(tty, pane[:8], log, 'fixed-pane-initial',
                              predicate=lambda f: pane[:8] in f['lines'][0] and 'input' in f['lines'][0])
                        pid = status(url, cookie, pane)['pid']
                        receipt = root / ('received_' + str(pid))
                        fixture.until(receipt.exists, timeout=20)
                        frame(tty, 'CHILD_' + str(pid), log, 'fixed-pane-child')
                        fence(tty, receipt, log, 'fixed-pane-ready')
                    else:
                        start, receipt = launch(tty, pane, root, log)
                    before = snapshot(url, cookie)
                    for i, key in enumerate(keys):
                        marker = ('FIXED' + str(i)).encode()
                        offset = len(tty.data)
                        one_outer_read(tty, b'\x02' + key + marker, root, log, f'fixed-read-{i}')
                        frame(tty, 'Pane management is available in local normal soda', log, f'fixed-{i}', after=offset)
                        fixture.until(lambda: marker in receipt.read_bytes(), timeout=20)
                        fence(tty, receipt, log, f'fixed-ready-{i}')
                    assert snapshot(url, cookie) == before
                    assert not any(management_path in x for x in tap.starts)
                    leave(tty, start, attrs)
                finally:
                    (log / 'outer.bin').write_bytes(tty.data)


def remote(soda, root, log, keys=(b'P', b'x'), management_path=PATH):
    from contextlib import ExitStack
    import smoke_machine_ssh as ssh
    state, env, program = setup(root, log)
    os.chmod(root, 0o700)
    env['TMPDIR'] = str(root)
    astate, bstate = state, root / 'state-b'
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
        local_pane, _ = create_pane(aurl, acookie, root, program)
        tty, attrs = stack.enter_context(tapped_outer(soda, ['--state-dir', str(astate)], root / 'viewer.pid', root, aenv, origin=aurl))
        try:
            start, local_receipt = launch(tty, local_pane, root, log, True)
            for navigation_keys, marker in ((b'\x02m', 'Machine / arrows select'), (b'\x1b[B', '> private native B'),
                                 (b'\r', 'Workspace / arrows select'), (b'\r', 'Tab / arrows select'),
                                 (b'\r', 'Pane / arrows select'), (b'\r', 'private native B')):
                offset = len(tty.data)
                send(tty, navigation_keys, log)
                frame(tty, marker, log, 'remote-step-' + str(offset), after=offset)
            receipt = receipt_for(tty, root, log, 'remote-child')
            assert receipt != local_receipt
            fence(tty, receipt, log, 'remote-ready')
            before_a, before_b = snapshot(aurl, acookie), snapshot(burl, bcookie)
            for i, key in enumerate(keys):
                marker = ('REMOTE' + str(i)).encode()
                offset = len(tty.data)
                one_outer_read(tty, b'\x02' + key + marker, root, log, f'remote-read-{i}')
                frame(tty, 'Pane management is available in local normal soda', log, f'remote-{i}', after=offset)
                fixture.until(lambda: marker in receipt.read_bytes(), timeout=20)
                fence(tty, receipt, log, f'remote-ready-{i}')
            assert snapshot(aurl, acookie) == before_a and snapshot(burl, bcookie) == before_b
            assert any(b'GET /api/v1/ws ' in data for data in requests.values())
            assert not any(management_path in data for data in requests.values())
            assert not any(management_path in x for x in tty.git_tap.starts)
            leave(tty, start, attrs)
        finally:
            (log / 'outer.bin').write_bytes(tty.data)



from contextlib import contextmanager
from smoke_terminal_agent_fork import LocalTap, LocalTapHandler
from smoke_terminal_viewer import management_tap, ResponseGate


class OrdinalHandler(LocalTapHandler):
    def handle(self):
        local, origin = self.request, self.server.origin
        local.settimeout(4)
        failure = None
        try:
            with self.open_upstream(local) as upstream:
                if upstream is None:
                    return
                request = bytearray()
                while b"\r\n\r\n" not in request:
                    chunk = local.recv(4096)
                    if not chunk:
                        return
                    request.extend(chunk)
                    assert len(request) < 16384
                head, body = request.split(b"\r\n\r\n", 1)
                start, *headers = head.split(b"\r\n")
                if self.server.management_path in start:
                    length = next(int(h.split(b':', 1)[1].strip()) for h in headers
                                  if h.split(b':', 1)[0].lower() == b'content-length')
                    while len(body) < length:
                        chunk = local.recv(min(65536, length - len(body)))
                        assert chunk, 'incomplete management body'
                        body.extend(chunk)
                    assert len(body) == length
                    self.server.management_bodies.append(json.loads(body))
                    self.server.management_grants.append(next((h.split(b':', 1)[1].strip().decode() for h in headers if h.split(b':', 1)[0].lower() == b'soda-connection-id'), None))
                self.request_seen(start, headers)
                response = self.local_response(start)
                if response is not None:
                    local.sendall(response)
                    return
                websocket = start.startswith(b'GET /api/v1/ws ')
                gate = self.server.http_gate
                if gate and start.startswith(gate.request):
                    self.server.http_gate = None
                else:
                    gate = None
                rewritten = []
                for line in headers:
                    name = line.split(b':', 1)[0].lower()
                    if name == b'host':
                        line = b'Host: ' + origin.netloc.encode()
                    elif name == b'origin':
                        line = b'Origin: ' + origin.geturl().encode()
                    rewritten.append(line)
                if not websocket and not self.http_keep_alive:
                    rewritten = [line for line in rewritten if not line.lower().startswith(b'connection:')]
                    rewritten.append(b'Connection: close')
                upstream.sendall(b'\r\n'.join([start, *rewritten, b'', bytes(body)]))
                self.relay(local, upstream, websocket, bytearray(body), gate)
        except OSError as error:
            failure = {'kind': 'transport_error', 'errno': error.errno, 'message': str(error)}
        finally:
            if getattr(self, 'capture_delayed', False) and not self.server.before_response_done.is_set():
                self.server.before_transport = failure or {'kind': 'connection_closed'}
                self.server.before_response_done.set()

    def request_seen(self, start, headers):
        self.server.starts.append(start)
        if self.server.management_path in start:
            count = sum(self.server.management_path in x for x in self.server.starts)
            if count == self.server.before_ordinal:
                self.capture_delayed = True
                self.server.before_held.set()
                assert self.server.before_release.wait(30), 'late request not released'
            if count == self.server.held_ordinal:
                assert any(c.get('method') == 'pane_ack' and
                    c.get('params', {}).get('pane_id') == self.server.expected_pane and
                    c.get('params', {}).get('run_id') == self.server.expected_run
                    for c in self.server.commands[self.server.ack_from:]), 'final verify preceded candidate ACK'
                self.server.ack_before_final = True
                assert self.server.http_gate is None
                self.server.http_gate = self.server.ordinal_gate

    def relay(self, local, upstream, websocket, requests, status_gate):
        if not getattr(self, 'capture_delayed', False):
            return super().relay(local, upstream, websocket, requests, status_gate)
        # The caller can have closed its socket by the time the held request is
        # forwarded. Keep observing upstream through EOF, while still forwarding
        # any remaining request body, so rejection is an actual HTTP observation.
        readers = [local, upstream]
        response = bytearray()
        while upstream in readers:
            ready, _, _ = select.select(readers, [], [], 20)
            assert ready, 'delayed upstream response did not complete'
            for source in ready:
                chunk = source.recv(65536)
                if source is local:
                    if chunk:
                        requests.extend(chunk)
                        upstream.sendall(chunk)
                    else:
                        readers.remove(local)
                elif chunk:
                    response.extend(chunk)
                else:
                    readers.remove(upstream)
        self.server.before_response = bytes(response)
        self.server.before_body = bytes(requests)
        self.server.before_transport = {'kind': 'upstream_eof'}
        self.server.before_response_done.set()


class OrdinalTap(LocalTap):
    def __init__(self, origin, state, proxy, management_path=PATH):
        super().__init__(origin, state, proxy)
        self.management_path = management_path
        self.starts = []
        self.management_bodies = []
        self.management_grants = []
        self.before_transport = None
        self.held_ordinal = None
        self.before_ordinal = None
        self.before_held = threading.Event()
        self.before_release = threading.Event()
        self.before_response_done = threading.Event()
        self.before_response = None
        self.ordinal_gate = None
        self.RequestHandlerClass = OrdinalHandler


@contextmanager
def ordinal_outer(soda, state, root, env, url):
    proxy = root / 'ordinal-proxy'
    with management_tap(url, lambda endpoint: OrdinalTap(endpoint, state, proxy)) as tap:
        with outer(soda, ['--state-dir', str(proxy)], root / 'viewer.pid', root, env) as (tty, attrs):
            tty.git_tap = tap
            yield tty, attrs


def gates(soda, root, log, lost):
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        first, first_run = create_pane(url, cookie, root, program)
        second, _ = split(url, cookie, first, root, program)
        first_status, second_status = status(url, cookie, first), status(url, cookie, second)
        with ordinal_outer(soda, state, root, env, url) as (tty, attrs):
            try:
                start, second_receipt = launch_split(tty, url, cookie, second, root, log, True)
                first_receipt = root / ('received_' + str(first_status['pid']))
                fixture.until(first_receipt.exists, timeout=20)
                dialog(tty, b'x', log, 'close-dialog')
                tap = tty.git_tap
                assert sum(PATH in x for x in tap.starts) == 1
                update = tap.hold_http_response('POST /api/v1/terminal/manage-pane ')
                ack_from = len(tap.commands)
                if not lost:
                    confirm = tap.hold_confirmation(first)
                    tap.held_ordinal = 4
                    tap.expected_pane, tap.expected_run, tap.ack_from = first, first_run, ack_from
                    tap.ack_before_final = False
                    tap.ordinal_gate = ResponseGate(b'POST /api/v1/terminal/manage-pane ')
                send(tty, b'y', log)
                held_ok(update, log)
                assert pane_state(url, cookie, second) is None
                fixture.until(lambda: not Path('/proc', str(second_status['pid'])).exists(), timeout=20)
                if not lost:
                    update.release.set()
                    assert confirm.held.wait(20)
                    assert not any(c.get('method') == 'pane_ack' and c.get('params', {}).get('pane_id') == first
                                   for c in tap.commands[ack_from:])
                    one_outer_read(tty, b'GHOST_PREACK', root, log, 'preack')
                    assert b'GHOST_PREACK' not in first_receipt.read_bytes()
                    confirm.release.set()
                    assert confirm.replied.wait(20)
                    fixture.until(lambda: any(c.get('method') == 'pane_ack' and
                        c.get('params', {}).get('pane_id') == first and
                        c.get('params', {}).get('run_id') == first_run
                        for c in tap.commands[ack_from:]), timeout=20)
                    held_ok(tap.ordinal_gate, log)
                    assert tap.ack_before_final
                    one_outer_read(tty, b'GHOST_POSTACK', root, log, 'postack')
                    assert b'GHOST_POSTACK' not in first_receipt.read_bytes()
                    tap.ordinal_gate.release.set()
                else:
                    frame(tty, 'Pane operation outcome unknown; inspect current panes', log, 'unknown')
                normal(tty, first, log, 'survivor')
                fence(tty, first_receipt, log, 'fresh')
                assert pane_run(url, cookie, first) == first_run
                for path in (first_receipt, second_receipt):
                    assert b'GHOST_PREACK' not in path.read_bytes()
                    assert b'GHOST_POSTACK' not in path.read_bytes()
                requests = [x for x in tap.starts if PATH in x]
                assert len(requests) == 4, requests
                candidate_ack = any(c.get('method') == 'pane_ack' and
                    c.get('params', {}).get('pane_id') == first and
                    c.get('params', {}).get('run_id') == first_run for c in tap.commands[ack_from:])
                assert candidate_ack
                (log / 'requests.json').write_text(json.dumps({'count': len(requests), 'candidate_run': first_run,
                    'lost_response': lost, 'candidate_ack': candidate_ack}, indent=2))
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)


def stopped_and_zoom(soda, root, log, stopped):
    from native_ws import WebSocket
    from smoke_terminal_viewer import query_session
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        first, first_run = create_pane(url, cookie, root, program)
        second, second_run = split(url, cookie, first, root, program)
        first_pid, second_pid = status(url, cookie, first)['pid'], status(url, cookie, second)['pid']
        if stopped:
            control = WebSocket(url, query_session(cookie))
            try:
                for pane, run in ((first, first_run), (second, second_run)):
                    code, _, _ = fixture.http(url, 'POST', f'/api/v1/panes/{pane}/stop', cookie=cookie,
                        extra_headers={'soda-connection-id': control.connection, 'soda-run-id': run})
                    assert code == 200
            finally:
                control.socket.close()
        with outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env) as (tty, attrs):
            try:
                if stopped:
                    from smoke_terminal_tab_management import start_probe, resize, OPEN
                    send(tty, b'\n', log)
                    start = start_probe(tty)
                    tty.until(OPEN, start)
                    resize(tty.fd, COLUMNS, ROWS)
                    frame(tty, 'no running pane', log, 'all-stopped')
                    for tag, label in (('name', '停止中の端末'), ('clear', None)):
                        dialog(tty, b'P', log, 'stopped-' + tag + '-dialog')
                        send(tty, b'\x15' + (label or '').encode(), log)
                        if label:
                            frame(tty, label, log, 'stopped-draft')
                        offset = len(tty.data)
                        send(tty, b'\r', log)
                        wait_value(lambda: pane_state(url, cookie, second),
                                   lambda p: p is not None and p['label'] == label)
                        frame(tty, 'no running pane', log, 'stopped-' + tag + '-normal', after=offset)
                        if label:
                            frame(tty, label, log, 'stopped-name-heading')
                        for pane, run in ((first, first_run), (second, second_run)):
                            current = status(url, cookie, pane)
                            assert current['status'] == 'exited' and current['run_id'] == run and current['pid'] is None
                else:
                    start, _ = launch_split(tty, url, cookie, second, root, log)
                    offset = len(tty.data)
                    send(tty, b'\x02z', log)
                    wait_value(lambda: snapshot(url, cookie)['workspaces'][0]['tabs'][0],
                               lambda t: t['zoomed_pane_id'] == second)
                    normal(tty, second, log, 'zoomed', after=offset)
                    receipt = selected_receipt(tty, url, cookie, second, root, log, 'zoomed-child')
                    fence(tty, receipt, log, 'zoomed-ready')
                screen = dialog(tty, b'x', log, 'close')
                assert 'Close this pane and its process' in screen['lines'][2]
                send(tty, b'y', log)
                wait_value(lambda: pane_state(url, cookie, second), lambda p: p is None)
                tab = snapshot(url, cookie)['workspaces'][0]['tabs'][0]
                assert tab['zoomed_pane_id'] is None
                if stopped:
                    frame(tty, 'no running pane', log, 'remaining-stopped')
                    remaining = status(url, cookie, first)
                    assert remaining['status'] == 'exited' and remaining['run_id'] == first_run and remaining['pid'] is None
                else:
                    normal(tty, first, log, 'remaining')
                    assert pane_run(url, cookie, first) == first_run
                    assert Path('/proc', str(first_pid)).exists()
                    fixture.until(lambda: not Path('/proc', str(second_pid)).exists(), timeout=20)
                    receipt = root / ('received_' + str(first_pid))
                    fence(tty, receipt, log, 'remaining-ready')
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)
                observed = {'snapshot': snapshot(url, cookie), 'panes': {}}
                for pane in (first, second):
                    code, _, body = fixture.http(url, 'GET', f'/api/v1/panes/{pane}/status', cookie=cookie)
                    observed['panes'][pane] = {'http_status': code, 'body': body}
                (log / 'final-state.json').write_text(json.dumps(observed, indent=2))


def parent_return(soda, root, log, scope, stale):
    from smoke_terminal_workspace_management import create_dialog, added
    from native_ws import WebSocket
    from smoke_terminal_viewer import query_session
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        parent, parent_run = create_pane(url, cookie, root, program)
        origin = snapshot(url, cookie)['workspaces'][0]
        with tapped_outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env, origin=url) as (tty, attrs):
            try:
                start, parent_receipt = launch(tty, parent, root, log, True)
                if scope == 'workspace':
                    create_dialog(tty, root, program, origin, log)
                    send(tty, b'\r', log)
                    child_workspace = added(url, cookie, origin)
                    child = child_workspace['tabs'][0]['panes'][0]['id']
                else:
                    send(tty, b'\x02c', log)
                    current = wait_value(lambda: snapshot(url, cookie), lambda x: len(x['workspaces'][0]['tabs']) == 2)
                    child = next(t for t in current['workspaces'][0]['tabs'] if t['id'] != origin['tabs'][0]['id'])['panes'][0]['id']
                normal(tty, child, log, 'child')
                child_receipt = receipt_for(tty, root, log, 'child-receipt')
                fence(tty, child_receipt, log, 'child-ready')
                child_pid = status(url, cookie, child)['pid']
                if stale == 'run':
                    control = WebSocket(url, query_session(cookie))
                    try:
                        code, _, _ = fixture.http(url, 'POST', f'/api/v1/panes/{parent}/stop', cookie=cookie,
                            extra_headers={'soda-connection-id': control.connection, 'soda-run-id': parent_run})
                        assert code == 200
                        assert fixture.http(url, 'POST', f'/api/v1/panes/{parent}/start', cookie=cookie)[0] == 200
                    finally:
                        control.socket.close()
                    replacement = status(url, cookie, parent)
                    assert replacement['run_id'] != parent_run
                screen = dialog(tty, b'x', log, 'child-close')
                assert ('Close this pane and its tab' if scope == 'tab' else
                        'Close this pane, tab and workspace') in screen['lines'][2]
                if stale == 'focus':
                    # The witness was captured by inspect before this change.
                    edit(url, cookie, {'op': 'focus_pane', 'pane_id': parent})
                    assert snapshot(url, cookie)['focus']['pane_id'] == parent
                    rejection = tty.git_tap.hold_http_response('POST /api/v1/terminal/manage-pane ')
                offset = len(tty.data)
                one_outer_read(tty, b'y', root, log, 'confirm')
                if stale:
                    if stale == 'focus':
                        assert rejection.held.wait(20) and rejection.response is not None
                        status_line = rejection.response.split(b'\r\n', 1)[0]
                        (log / 'stale-rejection-status.txt').write_bytes(status_line + b'\n')
                        assert status_line.startswith(b'HTTP/1.1 409'), status_line
                        rejection.release.set()
                        tty.until(b'Pane operation rejected', offset, timeout=20)
                    tty.until(b'VIEWER_STATUS_0', offset, timeout=20)
                    assert termios.tcgetattr(tty.fd) == attrs
                    assert pane_run(url, cookie, parent) == (replacement['run_id'] if stale == 'run' else parent_run)
                    if stale == 'focus':
                        assert snapshot(url, cookie)['focus']['pane_id'] == parent
                        assert pane_state(url, cookie, child) is not None
                        assert Path('/proc', str(child_pid)).exists()
                    assert b'GHOST_STALE' not in parent_receipt.read_bytes()
                else:
                    normal(tty, parent, log, 'parent-return', after=offset)
                    assert pane_run(url, cookie, parent) == parent_run
                    fixture.until(lambda: not Path('/proc', str(child_pid)).exists(), timeout=20)
                    fence(tty, parent_receipt, log, 'parent-return-ready')
                    leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)


def delayed_before_send(soda, root, log):
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        first, first_run = create_pane(url, cookie, root, program)
        second, _ = split(url, cookie, first, root, program)
        second_pid = status(url, cookie, second)['pid']
        with ordinal_outer(soda, state, root, env, url) as (tty, attrs):
            try:
                start, receipt = launch_split(tty, url, cookie, second, root, log, True)
                dialog(tty, b'x', log, 'close-dialog')
                tap = tty.git_tap
                tap.before_ordinal = 2
                offset = len(tty.data)
                one_outer_read(tty, b'y', root, log, 'confirm')
                assert tap.before_held.wait(20)
                assert pane_state(url, cookie, second) is not None
                one_outer_read(tty, b'GHOST_LATE', root, log, 'late-input')
                # The unsent mutation cannot be mistaken for a safe return to before.
                tty.until(b'VIEWER_STATUS_0', offset, timeout=30)
                assert termios.tcgetattr(tty.fd) == attrs
                assert pane_run(url, cookie, first) == first_run
                tap.before_release.set()
                assert tap.before_response_done.wait(20), 'delayed upstream response not observed'
                requests = [x for x in tap.starts if PATH in x]
                (log / 'delayed-requests.txt').write_bytes(b'\n'.join(requests) + b'\n')
                (log / 'delayed-bodies.json').write_text(json.dumps(tap.management_bodies, indent=2))
                (log / 'delayed-transport.json').write_text(json.dumps(tap.before_transport, indent=2))
                if tap.before_response is not None:
                    (log / 'delayed-response.http').write_bytes(tap.before_response)
                assert tap.before_transport['kind'] in ('transport_error', 'upstream_eof')
                assert pane_state(url, cookie, second) is not None
                assert Path('/proc', str(second_pid)).exists()
                ops = [body['action']['op'] for body in tap.management_bodies]
                assert ops.count('inspect') == 1 and ops.count('close') == 1, ops
                assert all(op in ('inspect', 'close', 'verify') for op in ops), ops
                assert len(requests) == len(ops)
                assert b'GHOST_LATE' not in receipt.read_bytes()
            finally:
                tty.git_tap.before_release.set()
                (log / 'outer.bin').write_bytes(tty.data)


def app_only(soda, root, log):
    """Close the last terminal while a declared app tab remains."""
    import uuid
    from native_ws import WebSocket
    from smoke_terminal_viewer import query_session
    state, env, program = setup(root, log)
    state.mkdir(mode=0o700)
    passive = root / 'passive-extension.py'
    passive.write_text('import sys\nfor line in sys.stdin:\n    pass\n')
    config = state / 'extensions.json'
    config.write_text(json.dumps({'schema_version': 1, 'extensions': [{
        'id': 'fixture-app', 'allow': [],
        'execution': {'kind': 'native', 'program': '/usr/bin/python3', 'args': ['-u', str(passive)]},
        'main_view': {'title': 'Fixture app', 'display': 'main', 'requires_project': False}
    }]}))
    config.chmod(0o600)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        terminal, run = create_pane(url, cookie, root, program)
        workspace = snapshot(url, cookie)['workspaces'][0]['id']
        terminal_pid = status(url, cookie, terminal)['pid']
        control = WebSocket(url, query_session(cookie))
        try:
            headers = {'Soda-Connection-Id': control.connection}
            def app(route, body, expected=200):
                code, _, reply = fixture.http(url, 'POST', '/api/v1/apps/' + route, body, cookie,
                                              extra_headers=headers)
                with (log / 'app-http.jsonl').open('a') as out:
                    out.write(json.dumps({'route': route, 'request': body, 'status': code, 'response': reply}) + '\n')
                assert code == expected, (route, code, reply)
                return reply
            (log / 'extension-config.json').write_text(config.read_text())
            def catalogue_ready():
                current = app('catalog', {'workspace_id': workspace})
                (log / 'catalogue.json').write_text(json.dumps(current, indent=2))
                return current
            catalogue = wait_value(catalogue_ready, lambda c: any(
                row['selection']['extension_key'] == 'user:fixture-app' for row in c['candidates']))
            candidate = next(c['selection'] for c in catalogue['candidates']
                             if c['selection']['extension_key'] == 'user:fixture-app')
            operation = str(uuid.uuid4())
            app('change', {'operation_id': operation, 'expected_revision': catalogue['source_revision'],
                'change': {'kind': 'create', 'workspace_id': workspace, 'selection': candidate}}, 202)
            def applied():
                result = app('operation', {'operation_id': operation})
                assert result['status'] not in ('rejected', 'uncertain'), result
                return result['status'] == 'succeeded' and result['effect'] == 'applied'
            fixture.until(applied, timeout=20)
            before = snapshot(url, cookie)
            [app_pane] = [p for w in before['workspaces'] for t in w['tabs'] for p in t['panes']
                          if p['content']['kind'] == 'app']
            edit(url, cookie, {'op': 'focus_pane', 'pane_id': terminal})
        finally:
            control.socket.close()
        with tapped_outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env, origin=url) as (tty, attrs):
            try:
                start, receipt = launch(tty, terminal, root, log, True)
                screen = dialog(tty, b'x', log, 'app-only-close')
                assert 'Close this pane and its tab' in screen['lines'][2]
                assert 'No proven return destination; TUI will exit' in screen['lines'][3]
                offset = len(tty.data)
                one_outer_read(tty, b'y', root, log, 'app-close-confirm')
                tty.until(b'Pane closed; no proven terminal destination', offset, timeout=20)
                tty.until(b'VIEWER_STATUS_0', offset, timeout=20)
                remaining = snapshot(url, cookie)
                assert len(remaining['workspaces']) == 1
                assert remaining['workspaces'][0]['id'] == workspace
                assert pane_state(url, cookie, terminal) is None
                assert pane_state(url, cookie, app_pane['id']) == app_pane
                fixture.until(lambda: not Path('/proc', str(terminal_pid)).exists(), timeout=20)
                assert termios.tcgetattr(tty.fd) == attrs
                assert len([x for x in tty.git_tap.starts if PATH in x]) == 3
            finally:
                (log / 'outer.bin').write_bytes(tty.data)

def main(soda, log):
    subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
    cases = [('default', lambda r, l: persistence(soda, r, l, False)),
             ('explicit', lambda r, l: persistence(soda, r, l, True)),
             ('close-and-cancel', lambda r, l: close_and_cancel(soda, r, l)),
             ('last', lambda r, l: last(soda, r, l)),
             ('app-only', lambda r, l: app_only(soda, r, l)),
             ('tab-return', lambda r, l: parent_return(soda, r, l, 'tab', None)),
             ('workspace-return', lambda r, l: parent_return(soda, r, l, 'workspace', None)),
             ('stale-parent-run', lambda r, l: parent_return(soda, r, l, 'workspace', 'run')),
             ('stale-parent-focus', lambda r, l: parent_return(soda, r, l, 'workspace', 'focus')),
             ('stopped', lambda r, l: stopped_and_zoom(soda, r, l, True)),
             ('zoom', lambda r, l: stopped_and_zoom(soda, r, l, False)),
             ('gates', lambda r, l: gates(soda, r, l, False)),
             ('lost', lambda r, l: gates(soda, r, l, True)),
             ('delayed-before-send', lambda r, l: delayed_before_send(soda, r, l)),
             ('fixed-tab', lambda r, l: fixed(soda, r, l, 'tab')),
             ('fixed-pane', lambda r, l: fixed(soda, r, l, 'pane')),
             ('remote', lambda r, l: remote(soda, r, l))]
    selected = os.environ.get('SODA_TEST_TUI_PANE_MANAGEMENT_CASE')
    if selected:
        cases = [(n, f) for n, f in cases if n == selected]
        assert cases, 'unknown pane management case'
    completed = []
    with tempfile.TemporaryDirectory(prefix='soda-pane-management-') as directory:
        root = Path(directory)
        for name, run in cases:
            run(root / name, log / name)
            completed.append(name)
            print(json.dumps({'completed': completed}, ensure_ascii=False), flush=True)
    (log / 'cases.json').write_text(json.dumps(completed, indent=2) + '\n')


if __name__ == '__main__':
    binary = Path(sys.argv[1])
    assert binary.is_absolute() and binary.is_file() and os.access(binary, os.X_OK)
    log = Path(os.environ['SODA_TEST_TUI_PANE_MANAGEMENT_LOGDIR'])
    assert log.is_absolute() and log.is_dir()
    if len(sys.argv) == 3 and sys.argv[2] == '--isolated':
        main(str(binary), log)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
                        '--pid', '--fork', '--kill-child', '--mount-proc', '--net', sys.executable,
                        str(Path(__file__).resolve()), str(binary), '--isolated'], check=True)
