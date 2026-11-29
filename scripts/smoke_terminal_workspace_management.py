"""Workspace management through the normal outer TTY and real child PTYs."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from smoke_terminal_tab_management import (INNER, COLUMNS, ROWS, OPEN, fixture, login,
    outer, tapped_outer, frame, receipt_for, fence, send, wait_value, snapshot,
    pane_run, leave, start_probe, create_pane, ack_ready, resize)
from smoke_terminal_cycle import edit, split


def normal(tty, pane, log, name, after=0):
    return frame(tty, 'input ' + pane[:8], log, name, after=after,
                 predicate=lambda f: 'input ' + pane[:8] in f['lines'][0])


def launch(tty, pane, root, log, tapped=False):
    send(tty, b'\n', log)
    start = start_probe(tty)
    tty.until(OPEN, start)
    resize(tty.fd, COLUMNS, ROWS)
    normal(tty, pane, log, 'original')
    receipt = receipt_for(tty, root, log, 'original-child')
    if tapped:
        ack_ready(tty, pane, COLUMNS, ROWS, received=receipt)
    else:
        fence(tty, receipt, log, 'original-ready')
    return start, receipt


def dialog(tty, key, title, log, name):
    offset = len(tty.data)
    send(tty, b'\x02' + key, log)
    def complete(current):
        lines = current['lines']
        if lines[0] != title:
            return False
        if key == b'N':
            return ('Enter: create / Esc: cancel' in lines[5]
                    or 'No saved launch settings; Esc: cancel' in lines[5])
        if key == b'W':
            return ('Enter: rename / Esc: cancel / Ctrl+U: clear' in lines[2]
                    and not current['cursorHidden'] and current['cursor'][1] == 3)
        return 'y: close / n, Esc: cancel (Enter does not close)' in lines[4]
    return frame(tty, title, log, name, after=offset, predicate=complete)


def one_outer_read(tty, data, root, log, tag):
    """Force a private viewer's input into a separate OS read, without reading it."""
    import array
    import fcntl
    import signal
    import termios
    pid = int((root / 'viewer.pid').read_text())
    fd = os.open(f'/proc/{pid}/fd/0', os.O_RDONLY | os.O_NOCTTY | os.O_NONBLOCK)
    def queued():
        count = array.array('i', [0])
        fcntl.ioctl(fd, termios.FIONREAD, count, True)
        return count[0]
    try:
        assert os.isatty(fd)
        os.kill(pid, signal.SIGSTOP)
        try:
            send(tty, data, log)
            fixture.until(lambda: queued() > 0, timeout=5)
        finally:
            try:
                os.kill(pid, signal.SIGCONT)
            except ProcessLookupError:
                pass
        fixture.until(lambda: queued() == 0, timeout=5)
        (log / (tag + '-read.txt')).write_text('queued while stopped; consumed after continue\n')
    finally:
        os.close(fd)


def setup(root, log, explicit=True):
    root.mkdir()
    log.mkdir()
    state = root / 'state' if explicit else root / 'state-home' / 'sodashitsu-rust'
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'XDG_STATE_HOME': str(root / 'state-home'),
           'LANG': 'C.UTF-8', 'TERM': 'xterm-256color'}
    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    return state, env, program


def create_dialog(tty, root, program, workspace, log):
    screen = dialog(tty, b'N', 'Create workspace', log, 'create-dialog')
    lines = '\n'.join(screen['lines'])
    assert workspace['id'].replace('-', '')[:8] in lines
    assert 'cwd: ' + str(root) in lines and 'shell: ' + str(program) in lines
    assert 'Enter: create' in lines


def added(url, cookie, workspace):
    state = wait_value(lambda: snapshot(url, cookie), lambda s: len(s['workspaces']) == 2)
    return next(w for w in state['workspaces'] if w['id'] != workspace['id'])


def held_ok(gate, log):
    assert gate.held.wait(20) and gate.response is not None
    status = gate.response.split(b'\r\n', 1)[0]
    assert status.startswith(b'HTTP/1.1 200')
    (log / 'held-response-status.txt').write_bytes(status + b'\n')


def rename(tty, url, cookie, workspace, pane, receipt, label, log, name):
    dialog(tty, b'W', 'Rename workspace', log, name + '-dialog')
    send(tty, b'\x15' + label.encode(), log)
    frame(tty, label, log, name + '-draft')
    offset = len(tty.data)
    send(tty, b'\r', log)
    wait_value(lambda: snapshot(url, cookie), lambda s: any(
        w['id'] == workspace and w['label'] == label for w in s['workspaces']))
    normal(tty, pane, log, name + '-normal', after=offset)
    fence(tty, receipt, log, name + '-ready')


def run_case(soda, root, log, explicit):
    state, env, program = setup(root, log, explicit)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, root, program)
        [origin] = snapshot(url, cookie)['workspaces']
        viewer = (tapped_outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env, origin=url)
                  if explicit else outer(soda, [], root / 'viewer.pid', root, env))
        with viewer as (tty, attrs):
            try:
                start, receipt = launch(tty, pane, root, log, explicit)
                create_dialog(tty, root, program, origin, log)
                gate = tty.git_tap.hold_http_response('POST /api/v1/terminal/manage-workspace ') if explicit else None
                send(tty, b'\rGHOST_ADD', log)
                if gate:
                    held_ok(gate, log)
                child = added(url, cookie, origin)
                child_pane = child['tabs'][0]['panes'][0]['id']
                child_run = pane_run(url, cookie, child_pane)
                if gate:
                    confirm = tty.git_tap.hold_confirmation(child_pane)
                    gate.release.set()
                    assert confirm.held.wait(20), 'pane_confirm was not held before forwarding'
                    assert not any(c.get('method') == 'pane_ack' and c.get('params', {}).get('pane_id') == child_pane for c in tty.git_tap.commands)
                    send(tty, b'GHOST_PREACK', log)
                    confirm.release.set()
                normal(tty, child_pane, log, 'child')
                child_receipt = receipt_for(tty, root, log, 'child-receipt')
                if gate:
                    ack_ready(tty, child_pane, COLUMNS, ROWS, received=child_receipt)
                else:
                    fence(tty, child_receipt, log, 'child-ready')
                for path in (receipt, child_receipt):
                    assert b'GHOST_ADD' not in path.read_bytes() and b'GHOST_PREACK' not in path.read_bytes()
                for i, label in enumerate(('操舵室一', '操舵室二')):
                    rename(tty, url, cookie, child['id'], child_pane, child_receipt, label, log, 'rename-' + str(i))
                dialog(tty, b'W', 'Rename workspace', log, 'cancel-rename')
                send(tty, b'\x15CANCELLED_NAME', log)
                frame(tty, 'CANCELLED_NAME', log, 'cancel-draft')
                send(tty, b'\x1b[200~bad\nname\x1b[201~', log)
                frame(tty, 'Invalid name or paste; edit before confirming', log, 'invalid-draft')
                send(tty, b'\r', log)
                frame(tty, 'Rename workspace', log, 'invalid-not-confirmed')
                offset = len(tty.data)
                send(tty, b'\x03GHOST_CANCEL', log)
                normal(tty, child_pane, log, 'cancelled-rename', after=offset)
                fence(tty, child_receipt, log, 'cancelled-ready')
                assert b'GHOST_CANCEL' not in receipt.read_bytes() and b'GHOST_CANCEL' not in child_receipt.read_bytes()
                assert next(w for w in snapshot(url, cookie)['workspaces'] if w['id'] == child['id'])['label'] == '操舵室二'
                extra = edit(url, cookie, {'op': 'add_tab', 'workspace_id': child['id'], 'cwd': str(root), 'shell': str(program)})
                extra_pane = extra['pane_id']
                split_pane, _ = split(url, cookie, extra_pane, root, program)
                pids = []
                for p in (child_pane, extra_pane, split_pane):
                    code, _, status = fixture.http(url, 'GET', f'/api/v1/panes/{p}/status', cookie=cookie)
                    assert code == 200 and status['status'] == 'running'
                    pids.append(status['pid'])
                offset = len(tty.data)
                send(tty, b'\x02n', log)
                normal(tty, split_pane, log, 'moved-tab', after=offset)
                moved_receipt = root / ('received_' + str(pids[2]))
                fixture.until(moved_receipt.exists, timeout=20)
                fence(tty, moved_receipt, log, 'moved-ready')
                for i, cancel in enumerate((b'n', b'\x1b', b'\x03')):
                    screen = dialog(tty, b'D', 'Close workspace', log, 'close-cancel-' + str(i))
                    lines = '\n'.join(screen['lines'])
                    assert child['id'].replace('-', '')[:8] in lines and '操舵室二' in lines
                    assert 'Close 2 tabs and 3 panes' in lines
                    one_outer_read(tty, b'\r', root, log, 'close-enter-' + str(i))
                    assert len(snapshot(url, cookie)['workspaces']) == 2
                    offset = len(tty.data)
                    if cancel == b'\x1b':
                        one_outer_read(tty, b'\x1b[200~y\x1b[201~', root, log, 'close-paste-' + str(i))
                        assert len(snapshot(url, cookie)['workspaces']) == 2
                        send(tty, cancel, log)  # ESC + ASCII would be an Alt chord.
                    else:
                        send(tty, b'\x1b[200~y\x1b[201~' + cancel + b'GHOST_CLOSE', log)
                    normal(tty, split_pane, log, 'close-cancelled-' + str(i), after=offset)
                    fence(tty, moved_receipt, log, 'close-cancel-ready-' + str(i))
                    assert len(snapshot(url, cookie)['workspaces']) == 2
                assert b'GHOST_CLOSE' not in moved_receipt.read_bytes()
                dialog(tty, b'D', 'Close workspace', log, 'close-confirm')
                send(tty, b'yGHOST_CLOSE_FINAL', log)
                wait_value(lambda: snapshot(url, cookie), lambda s: len(s['workspaces']) == 1)
                normal(tty, pane, log, 'returned')
                assert pane_run(url, cookie, pane) == run
                for pid in pids:
                    fixture.until(lambda: not Path('/proc', str(pid)).exists(), timeout=20)
                fence(tty, receipt, log, 'original-return-ready')
                for path in (receipt, *(root / ('received_' + str(pid)) for pid in pids)):
                    assert b'GHOST_CLOSE_FINAL' not in path.read_bytes()
                (log / 'identity.json').write_text(json.dumps({'origin': origin['id'], 'pane': pane, 'run': run,
                    'child': child['id'], 'child_pane': child_pane, 'child_run': child_run, 'child_pids': pids}, indent=2))
                if explicit:
                    requests = [x for x in tty.git_tap.starts if b'/api/v1/terminal/manage-workspace' in x]
                    # create + two renames + cancelled rename + three cancelled closes + close
                    # each dialog inspects, only four dialogs mutate.
                    assert len(requests) == 12, requests
                    (log / 'request-counts.json').write_text(json.dumps({'inspect': 8, 'mutation': 4}, indent=2))
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)


def exceptional_case(soda, root, log, lost):
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, root, program)
        [origin] = snapshot(url, cookie)['workspaces']
        with tapped_outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env, origin=url) as (tty, attrs):
            try:
                start, receipt = launch(tty, pane, root, log, True)
                if not lost:
                    program.unlink()
                create_dialog(tty, root, program, origin, log)
                gate = tty.git_tap.hold_http_response('POST /api/v1/terminal/manage-workspace ') if lost else None
                offset = len(tty.data)
                send(tty, b'\r', log)
                if lost:
                    held_ok(gate, log)
                    child = added(url, cookie, origin)
                    child_pane = child['tabs'][0]['panes'][0]['id']
                    child_run = pane_run(url, cookie, child_pane)
                    frame(tty, 'Workspace operation outcome unknown; inspect current workspaces', log, 'unknown', after=offset)
                else:
                    frame(tty, 'Workspace creation rejected: shell could not start', log, 'rejected', after=offset)
                normal(tty, pane, log, 'original-after', after=offset)
                fence(tty, receipt, log, 'original-after-ready')
                assert pane_run(url, cookie, pane) == run
                requests = [x for x in tty.git_tap.starts if b'/api/v1/terminal/manage-workspace' in x]
                assert len(requests) == 2, requests
                (log / 'request-counts.json').write_text(json.dumps({'inspect': 1, 'mutation': 1}, indent=2))
                if lost:
                    assert len(snapshot(url, cookie)['workspaces']) == 2
                    offset = len(tty.data)
                    send(tty, b'\x02u', log)
                    frame(tty, 'Choose workspace', log, 'picker', after=offset)
                    send(tty, b'2', log)
                    normal(tty, child_pane, log, 'child-selected')
                    child_receipt = receipt_for(tty, root, log, 'child')
                    fence(tty, child_receipt, log, 'child-ready')
                    assert pane_run(url, cookie, child_pane) == child_run
                    assert len([x for x in tty.git_tap.starts if b'/api/v1/terminal/manage-workspace' in x]) == 2
                else:
                    assert snapshot(url, cookie)['workspaces'] == [origin]
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)


def persistence_case(soda, root, log):
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, root, program)
        [workspace] = snapshot(url, cookie)['workspaces']
        with outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env) as (tty, attrs):
            try:
                start, receipt = launch(tty, pane, root, log)
                rename(tty, url, cookie, workspace['id'], pane, receipt, '保存名', log, 'persist')
                leave(tty, start, attrs)
            finally:
                (log / 'before-restart.bin').write_bytes(tty.data)
    with fixture.server(state, env, root) as (_, url, _):
        cookie = login(url, token)
        [restored] = snapshot(url, cookie)['workspaces']
        assert restored['id'] == workspace['id'] and restored['label'] == '保存名'
        with outer(soda, ['--state-dir', str(state)], root / 'again.pid', root, env) as (tty, attrs):
            try:
                start, receipt = launch(tty, pane, root, log)
                assert pane_run(url, cookie, pane) != run
                frame(tty, '保存名', log, 'restored-name')
                leave(tty, start, attrs)
            finally:
                (log / 'after-restart.bin').write_bytes(tty.data)


def last_case(soda, root, log, stopped=False):
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, root, program)
        if stopped:
            from native_ws import WebSocket
            from smoke_terminal_viewer import query_session
            control = WebSocket(url, query_session(cookie))
            try:
                code, _, _ = fixture.http(url, 'POST', f'/api/v1/panes/{pane}/stop', cookie=cookie,
                    extra_headers={'soda-connection-id': control.connection, 'soda-run-id': run})
                assert code == 200
            finally:
                control.socket.close()
        with outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env) as (tty, attrs):
            try:
                if stopped:
                    send(tty, b'\n', log)
                    start = start_probe(tty)
                    tty.until(OPEN, start)
                    resize(tty.fd, COLUMNS, ROWS)
                    frame(tty, 'no running pane', log, 'stopped')
                    dialog(tty, b'W', 'Rename workspace', log, 'rename-stopped')
                    send(tty, '停止中'.encode() + b'\r', log)
                    wait_value(lambda: snapshot(url, cookie), lambda s: s['workspaces'][0]['label'] == '停止中')
                    frame(tty, 'no running pane', log, 'stopped-renamed')
                    code, _, status = fixture.http(url, 'GET', f'/api/v1/panes/{pane}/status', cookie=cookie)
                    assert code == 200 and status['status'] == 'exited' and status['run_id'] == run and status['pid'] is None
                else:
                    start, _ = launch(tty, pane, root, log)
                screen = dialog(tty, b'D', 'Close workspace', log, 'last-confirm')
                assert 'This is the last workspace' in '\n'.join(screen['lines'])
                send(tty, b'y', log)
                tty.until(b'Last workspace closed', start, timeout=20)
                tty.until(b'VIEWER_STATUS_0', start, timeout=20)
                wait_value(lambda: snapshot(url, cookie), lambda s: not s['workspaces'])
                assert not snapshot(url, cookie)['workspaces']
                import termios
                assert termios.tcgetattr(tty.fd) == attrs
            finally:
                (log / 'outer.bin').write_bytes(tty.data)


def fixed_case(soda, root, log):
    from smoke_terminal_tab_management import RecordingTap
    from smoke_terminal_viewer import management_tap, query_session
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, _ = create_pane(url, cookie, root, program)
        [workspace] = snapshot(url, cookie)['workspaces']
        tab = workspace['tabs'][0]['id']
        with management_tap(url, RecordingTap) as tap:
            with outer(soda, ['tui', '--input', '--url', tap.url, '--tab', tab], root / 'viewer.pid', root,
                       dict(env, SODA_SESSION=query_session(cookie))) as (tty, attrs):
                try:
                    start, receipt = launch(tty, pane, root, log)
                    before = snapshot(url, cookie)
                    for i, key in enumerate((b'N', b'W', b'D')):
                        offset = len(tty.data)
                        marker = ('FIXED' + str(i)).encode()
                        send(tty, b'\x02' + key + marker, log)
                        frame(tty, 'Workspace management is available in local normal soda', log, 'refusal-' + str(i), after=offset)
                        fixture.until(lambda: marker in receipt.read_bytes(), timeout=20)
                        fence(tty, receipt, log, 'fixed-ready-' + str(i))
                    assert snapshot(url, cookie) == before
                    assert not any(b'/api/v1/terminal/manage-workspace' in x for x in tap.starts)
                    (log / 'request-counts.json').write_text(json.dumps({'inspect': 0, 'mutation': 0}))
                    leave(tty, start, attrs)
                finally:
                    (log / 'outer.bin').write_bytes(tty.data)


def remote_case(soda, root, log):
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
            for keys, marker in ((b'\x02m', 'Machine / arrows select'),
                                 (b'\x1b[B', '> private native B'),
                                 (b'\r', 'Workspace / arrows select'),
                                 (b'\r', 'Tab / arrows select'),
                                 (b'\r', 'Pane / arrows select'),
                                 (b'\r', 'private native B')):
                offset = len(tty.data)
                send(tty, keys, log)
                frame(tty, marker, log, 'remote-step-' + str(offset), after=offset)
            receipt = receipt_for(tty, root, log, 'remote-child')
            assert receipt != local_receipt
            fence(tty, receipt, log, 'remote-ready')
            before_a, before_b = snapshot(aurl, acookie), snapshot(burl, bcookie)
            for i, key in enumerate((b'N', b'W', b'D')):
                marker = ('REMOTE' + str(i)).encode()
                offset = len(tty.data)
                send(tty, b'\x02' + key + marker, log)
                frame(tty, 'Workspace management is available in local normal soda', log, 'remote-refusal-' + str(i), after=offset)
                fixture.until(lambda: marker in receipt.read_bytes(), timeout=20)
                fence(tty, receipt, log, 'remote-ready-' + str(i))
            assert snapshot(aurl, acookie) == before_a and snapshot(burl, bcookie) == before_b
            assert any(b'GET /api/v1/ws ' in data for data in requests.values())
            assert not any(b'/api/v1/terminal/manage-workspace' in data for data in requests.values())
            assert not any(b'/api/v1/terminal/manage-workspace' in x for x in tty.git_tap.starts)
            (log / 'request-counts.json').write_text(json.dumps({'local_inspect': 0, 'local_mutation': 0,
                'remote_inspect': 0, 'remote_mutation': 0, 'remote_ws_observed': True}, indent=2))
            leave(tty, start, attrs)
        finally:
            (log / 'outer.bin').write_bytes(tty.data)


def stale_parent_case(soda, root, log):
    from native_ws import WebSocket
    from smoke_terminal_viewer import query_session
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, root, program)
        [origin] = snapshot(url, cookie)['workspaces']
        with tapped_outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env, origin=url) as (tty, attrs):
            try:
                start, receipt = launch(tty, pane, root, log, True)
                create_dialog(tty, root, program, origin, log)
                send(tty, b'\r', log)
                child = added(url, cookie, origin)
                child_pane = child['tabs'][0]['panes'][0]['id']
                normal(tty, child_pane, log, 'child')
                child_receipt = receipt_for(tty, root, log, 'child')
                fence(tty, child_receipt, log, 'child-ready')
                code, _, child_status = fixture.http(url, 'GET', f'/api/v1/panes/{child_pane}/status', cookie=cookie)
                assert code == 200 and child_status['status'] == 'running'
                control = WebSocket(url, query_session(cookie))
                try:
                    code, _, _ = fixture.http(url, 'POST', f'/api/v1/panes/{pane}/stop', cookie=cookie,
                        extra_headers={'soda-connection-id': control.connection, 'soda-run-id': run})
                    assert code == 200
                    assert fixture.http(url, 'POST', f'/api/v1/panes/{pane}/start', cookie=cookie)[0] == 200
                finally:
                    control.socket.close()
                code, _, replacement = fixture.http(url, 'GET', f'/api/v1/panes/{pane}/status', cookie=cookie)
                assert code == 200 and replacement['status'] == 'running' and replacement['run_id'] != run
                replacement_receipt = root / ('received_' + str(replacement['pid']))
                fixture.until(replacement_receipt.exists, timeout=20)
                dialog(tty, b'D', 'Close workspace', log, 'close-stale-parent')
                offset = len(tty.data)
                send(tty, b'yGHOST_STALE_PARENT', log)
                # No quit key is sent: automatically attaching the new run must fail.
                tty.until(b'Workspace update succeeded; safe display unavailable', offset, timeout=20)
                tty.until(b'VIEWER_STATUS_0', offset, timeout=20)
                [remaining] = snapshot(url, cookie)['workspaces']
                assert remaining['id'] == origin['id']
                fixture.until(lambda: not Path('/proc', str(child_status['pid'])).exists(), timeout=20)
                assert Path('/proc', str(replacement['pid'])).exists()
                assert pane_run(url, cookie, pane) == replacement['run_id']
                for path in (receipt, child_receipt, replacement_receipt):
                    assert b'GHOST_STALE_PARENT' not in path.read_bytes()
                import termios
                assert termios.tcgetattr(tty.fd) == attrs
                (log / 'identity.json').write_text(json.dumps({'origin': origin['id'], 'old_run': run,
                    'new_run': replacement['run_id'], 'child': child['id'], 'safe_automatic_exit': True}, indent=2))
            finally:
                (log / 'outer.bin').write_bytes(tty.data)


def main(soda, log):
    subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
    with tempfile.TemporaryDirectory(prefix='soda-workspace-management-') as directory:
        root = Path(directory)
        run_case(soda, root / 'default', log / 'default', False)
        run_case(soda, root / 'explicit', log / 'explicit', True)
        exceptional_case(soda, root / 'lost', log / 'lost', True)
        exceptional_case(soda, root / 'rejected', log / 'rejected', False)
        persistence_case(soda, root / 'persistence', log / 'persistence')
        last_case(soda, root / 'last', log / 'last')
        last_case(soda, root / 'stopped', log / 'stopped', True)
        fixed_case(soda, root / 'fixed', log / 'fixed')
        remote_case(soda, root / 'remote', log / 'remote')
        stale_parent_case(soda, root / 'stale-parent', log / 'stale-parent')
        print('ok workspace management: 10 named scenarios completed', flush=True)


if __name__ == '__main__':
    binary = Path(sys.argv[1])
    assert binary.is_absolute() and binary.is_file() and os.access(binary, os.X_OK)
    log = Path(os.environ['SODA_TEST_TUI_WORKSPACE_MANAGEMENT_LOGDIR'])
    assert log.is_absolute() and log.is_dir()
    if len(sys.argv) == 3 and sys.argv[2] == '--isolated':
        main(str(binary), log)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
                        '--pid', '--fork', '--kill-child', '--mount-proc', '--net', sys.executable,
                        str(Path(__file__).resolve()), str(binary), '--isolated'], check=True)
