"""Exercise pane transfer through a real TTY and an isolated native server."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from smoke_terminal_workspace_management import setup, launch, normal, one_outer_read, held_ok
from smoke_terminal_tab_management import (fixture, login, outer, frame, fence, send,
    wait_value, snapshot, pane_run, leave)
from smoke_terminal_pane_management import OrdinalTap, status, fixed, remote, launch_split
from smoke_terminal_pane_arrangement import leaves, splits, parent
from smoke_terminal_cycle import edit, split
from smoke_terminal_input import create_pane
from smoke_terminal_viewer import management_tap, ResponseGate

PATH = b'/api/v1/terminal/move-pane'


@contextmanager
def transfer_outer(soda, state, root, env, url):
    proxy = root / 'transfer-proxy'
    with management_tap(url, lambda endpoint: OrdinalTap(endpoint, state, proxy, PATH)) as tap:
        with outer(soda, ['--state-dir', str(proxy)], root / 'viewer.pid', root, env) as (tty, attrs):
            tty.git_tap = tap
            yield tty, attrs


def locate(state, pane):
    return next((w, t) for w in state['workspaces'] for t in w['tabs']
                if any(p['id'] == pane for p in t['panes']))


def choose(tty, root, log, workspace, tab_id=None):
    offset = len(tty.data)
    send(tty, b'\x02M', log)
    frame(tty, 'Move pane', log, 'kind', after=offset,
          predicate=lambda f: f['lines'][0] == 'Move pane' and '> Existing tab' in f['lines'][2])
    if tab_id is None:
        send(tty, b'j', log)
        frame(tty, '> New tab', log, 'new-kind')
    offset = len(tty.data)
    one_outer_read(tty, b'\r\r', root, log, 'kind-read')
    kind = 'Existing tab' if tab_id else 'New tab'
    frame(tty, kind, log, 'choices', after=offset,
          predicate=lambda f: f['lines'][0] == 'Move pane' and f['lines'][2] == kind)
    target = workspace.replace('-', '')[:8]
    if tab_id:
        target += ' ' + tab_id.replace('-', '')[:8]
    for index in range(65):
        current = frame(tty, 'Move pane', log, 'choice-' + str(index),
                        predicate=lambda f: f['lines'][0] == 'Move pane')
        if any(line.startswith('> ' + target) for line in current['lines']):
            break
        previous = next(line for line in current['lines'][3:] if line.startswith('> '))
        offset = len(tty.data)
        send(tty, b'j', log)
        frame(tty, 'Move pane', log, 'choice-step-' + str(index), after=offset,
              predicate=lambda f: f['lines'][0] == 'Move pane' and any(
                  line.startswith('> ') and line != previous for line in f['lines'][3:]))
    else:
        raise AssertionError('destination not found: ' + target)
    offset = len(tty.data)
    one_outer_read(tty, b'\ry', root, log, 'prepare-read')
    result = frame(tty, 'y: confirm / Esc: cancel', log, 'confirmation', after=offset,
                   predicate=lambda f: f['lines'][0] == 'Move pane')
    assert target.split()[0] in result['lines'][2]
    assert (tab_id.replace('-', '')[:8] if tab_id else 'New tab') in result['lines'][3]
    return result


def run_case(soda, root, log, explicit, cross, new, tapped=False, lost=False, gates=False, siblings=False, focus_diff=False, extra_source_tab=False):
    state, env, program = setup(root, log, explicit)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        if cross:
            other, other_run = create_pane(url, cookie, root, program)
            other_ws, other_tab = locate(snapshot(url, cookie), other)
        source, source_run = create_pane(url, cookie, root, program)
        source_ws, source_tab = locate(snapshot(url, cookie), source)
        runs = {source: source_run}
        if extra_source_tab:
            extra = edit(url, cookie, {'op':'add_tab', 'workspace_id':source_ws['id'], 'cwd':str(root), 'shell':str(program)})
            extra_pane = extra['pane_id']
            runs[extra_pane] = pane_run(url, cookie, extra_pane)
        if siblings:
            sibling, sibling_run = split(url, cookie, source, root, program)
            runs[sibling] = sibling_run
        if cross:
            runs[other] = other_run
            destination_ws, destination_tab = other_ws['id'], other_tab['id']
        else:
            destination_ws = source_ws['id']
            if not new:
                result = edit(url, cookie, {'op': 'add_tab', 'workspace_id': destination_ws,
                                             'cwd': str(root), 'shell': str(program)})
                destination_tab = result['tab_id']
                target_tab = next(t for t in locate(snapshot(url, cookie), source)[0]['tabs'] if t['id'] == destination_tab)
                target_pane = target_tab['panes'][0]['id']
                runs[target_pane] = pane_run(url, cookie, target_pane)
            else:
                destination_tab = None
        if new:
            destination_tab = None
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': source})
        before = snapshot(url, cookie)
        pids = {p: status(url, cookie, p)['pid'] for p in runs}
        args = ['--state-dir', str(state)] if explicit else []
        viewer = transfer_outer(soda, state, root, env, url) if tapped else outer(soda, args, root / 'viewer.pid', root, env)
        with viewer as (tty, attrs):
            try:
                start, receipt = launch(tty, source, root, log, tapped)
                if focus_diff:
                    edit(url, cookie, {'op':'focus_pane', 'pane_id':sibling})
                    wait_value(lambda: snapshot(url, cookie), lambda s: s['focus']['pane_id'] == sibling)
                confirm = choose(tty, root, log, destination_ws, destination_tab)
                assert ('Close tab:false' if siblings else 'Close tab:true') in confirm['lines'][4]
                assert ('WS:true' if cross and not extra_source_tab else 'WS:false') in confirm['lines'][4]
                tap = tty.git_tap if tapped else None
                if tap:
                    assert [b['op'] for b in tap.management_bodies] == ['begin', 'prepare']
                    if focus_diff:
                        screen = tap.management_bodies[0]['screen']
                        assert screen['selected_pane_id'] == source
                        assert screen['saved_focus']['pane_id'] == sibling
                update = tap.hold_http_response('POST /api/v1/terminal/move-pane ') if tap and (gates or lost) else None
                if gates:
                    confirmation = tap.hold_confirmation(source)
                    tap.held_ordinal = 5
                    tap.expected_pane, tap.expected_run, tap.ack_from = source, source_run, len(tap.commands)
                    tap.ack_before_final = False
                    tap.ordinal_gate = ResponseGate(b'POST /api/v1/terminal/move-pane ')
                offset = len(tty.data)
                one_outer_read(tty, b'y', root, log, 'apply-read')
                if update:
                    held_ok(update, log)
                    assert [b['op'] for b in tap.management_bodies].count('apply') == 1
                    if gates:
                        update.release.set()
                        assert confirmation.held.wait(20)
                        one_outer_read(tty, b'\x1b[200~GHOST_PREACK', root, log, 'preack')
                        assert b'GHOST_PREACK' not in receipt.read_bytes()
                        confirmation.release.set()
                        assert confirmation.replied.wait(20)
                        held_ok(tap.ordinal_gate, log)
                        assert tap.ack_before_final
                        one_outer_read(tty, b'GHOST_POSTACK\x1b[201~\x1b[<0;2;2M', root, log, 'postack')
                        assert b'GHOST_POSTACK' not in receipt.read_bytes()
                        tap.ordinal_gate.release.set()
                    else:
                        frame(tty, 'Transfer outcome unknown', log, 'unknown', after=offset)
                after = wait_value(lambda: snapshot(url, cookie),
                                   lambda s: locate(s, source)[1]['id'] != source_tab['id'])
                w, t = locate(after, source)
                assert w['id'] == destination_ws
                if destination_tab:
                    assert t['id'] == destination_tab
                remaining_tabs = [x['id'] for ws in after['workspaces'] for x in ws['tabs']]
                assert (source_tab['id'] in remaining_tabs) == siblings
                if siblings:
                    assert locate(after, sibling)[1]['id'] == source_tab['id']
                assert (source_ws['id'] in [x['id'] for x in after['workspaces']]) == (not cross or extra_source_tab)
                if extra_source_tab:
                    assert locate(after, extra_pane)[1]['id'] == extra['tab_id']
                assert after['focus']['workspace_id'] == destination_ws
                assert after['focus']['tab_id'] == t['id'] and after['focus']['pane_id'] == source
                assert t['focused_pane_id'] == source
                if destination_tab:
                    branch = parent(t['layout'], source)
                    assert branch['direction'] == 'right' and branch['second'] == {'kind':'pane', 'pane_id':source}
                    assert other in leaves(branch['first']) if cross else target_pane in leaves(branch['first'])
                for pane, run in runs.items():
                    assert pane_run(url, cookie, pane) == run and status(url, cookie, pane)['pid'] == pids[pane]
                normal(tty, source, log, 'moved', after=offset)
                fence(tty, receipt, log, 'fresh-after-move')
                assert b'GHOST_PREACK' not in receipt.read_bytes() and b'GHOST_POSTACK' not in receipt.read_bytes()
                if tap:
                    ops = [b['op'] for b in tap.management_bodies]
                    assert ops == ['begin', 'prepare', 'apply', 'verify', 'verify'], ops
                    plan = tap.management_bodies[2]['plan']
                    reserved = plan['reserved_id']
                    assert (t['id'] == reserved if new else reserved in splits(t['layout']))
                    assert any(c.get('method') == 'pane_ack' and c.get('params', {}).get('pane_id') == source and c.get('params', {}).get('run_id') == source_run for c in tap.commands)
                    (log / 'requests.json').write_text(json.dumps(tap.management_bodies, indent=2))
                (log / 'state.json').write_text(json.dumps({'before': before, 'after': after, 'runs': runs, 'pids': pids}, indent=2))
                leave(tty, start, attrs)
            finally:
                if locals().get('update'):
                    update.release.set()
                if tapped and tty.git_tap.ordinal_gate:
                    tty.git_tap.ordinal_gate.release.set()
                (log / 'outer.bin').write_bytes(tty.data)
    # Server restart is a separate observation from preserving the live run.
    with fixture.server(state, env, root) as (_, url, _):
        cookie = login(url, token)
        restored = snapshot(url, cookie)
        assert restored == after
        (log / 'restored.json').write_text(json.dumps(restored, indent=2))
        with outer(soda, args, root / 'viewer.pid', root, env) as (tty, attrs):
            try:
                start, receipt = launch_split(tty, url, cookie, source, root, log)
                assert pane_run(url, cookie, source) != source_run
                assert status(url, cookie, source)['pid'] != pids[source]
                fence(tty, receipt, log, 'restart-fresh')
                leave(tty, start, attrs)
            finally:
                (log / 'restart.bin').write_bytes(tty.data)



def cancel_case(soda, root, log):
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        source, run = create_pane(url, cookie, root, program)
        ws, _ = locate(snapshot(url, cookie), source)
        added = edit(url, cookie, {'op':'add_tab', 'workspace_id':ws['id'], 'cwd':str(root), 'shell':str(program)})
        edit(url, cookie, {'op':'focus_pane', 'pane_id':source})
        before = snapshot(url, cookie)
        with transfer_outer(soda, state, root, env, url) as (tty, attrs):
            try:
                start, receipt = launch(tty, source, root, log, True)
                choose(tty, root, log, ws['id'], added['tab_id'])
                for i, data in enumerate((b'\r', b'yEXTRA', b'\x1b[200~y', b'\x1b[201~', b'\x1b[<0;2;3M')):
                    one_outer_read(tty, data, root, log, 'invalid-' + str(i))
                assert snapshot(url, cookie) == before
                assert not any(b['op'] == 'apply' for b in tty.git_tap.management_bodies)
                offset = len(tty.data)
                one_outer_read(tty, b'nGHOST_CANCEL', root, log, 'cancel')
                normal(tty, source, log, 'cancelled', after=offset)
                fence(tty, receipt, log, 'cancel-fresh')
                assert b'GHOST_CANCEL' not in receipt.read_bytes()
                assert snapshot(url, cookie) == before and pane_run(url, cookie, source) == run
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)


def stale_case(soda, root, log):
    from native_ws import WebSocket
    from smoke_terminal_viewer import query_session
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        source, run = create_pane(url, cookie, root, program)
        ws, _ = locate(snapshot(url, cookie), source)
        added = edit(url, cookie, {'op':'add_tab', 'workspace_id':ws['id'], 'cwd':str(root), 'shell':str(program)})
        target = added['pane_id']
        target_run = pane_run(url, cookie, target)
        edit(url, cookie, {'op':'focus_pane', 'pane_id':source})
        with transfer_outer(soda, state, root, env, url) as (tty, attrs):
            try:
                start, receipt = launch(tty, source, root, log, True)
                offset = len(tty.data)
                send(tty, b'\x02M', log)
                frame(tty, '> Existing tab', log, 'kind', after=offset)
                offset = len(tty.data)
                send(tty, b'\r', log)
                frame(tty, added['tab_id'].replace('-', '')[:8], log, 'choice', after=offset)
                control = WebSocket(url, query_session(cookie))
                try:
                    code, _, _ = fixture.http(url, 'POST', f'/api/v1/panes/{target}/stop', cookie=cookie,
                        extra_headers={'soda-connection-id':control.connection, 'soda-run-id':target_run})
                    assert code == 200
                    assert fixture.http(url, 'POST', f'/api/v1/panes/{target}/start', cookie=cookie)[0] == 200
                finally:
                    control.socket.close()
                assert pane_run(url, cookie, target) != target_run
                offset = len(tty.data)
                send(tty, b'\r', log)
                frame(tty, 'Unavailable: TargetChanged', log, 'stale-reason', after=offset)
                offset = len(tty.data)
                one_outer_read(tty, b'\x1b', root, log, 'stale-cancel')
                import termios
                tty.until(b'Arrangement could not be verified', offset, timeout=30)
                tty.until(b'VIEWER_STATUS_0', offset, timeout=30)
                assert termios.tcgetattr(tty.fd) == attrs
                assert not any(b['op'] == 'apply' for b in tty.git_tap.management_bodies)
                assert pane_run(url, cookie, source) == run
                assert b'GHOST_CONFLICT' not in receipt.read_bytes()
            finally:
                (log / 'outer.bin').write_bytes(tty.data)


def different_worktree_case(soda, root, log):
    state, env, program = setup(root, log)
    fixture.binary = soda
    other_dir = root / 'other'
    other_dir.mkdir()
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        target, _ = create_pane(url, cookie, other_dir, program)
        target_ws, target_tab = locate(snapshot(url, cookie), target)
        source, run = create_pane(url, cookie, root, program)
        edit(url, cookie, {'op':'focus_pane', 'pane_id':source})
        before = snapshot(url, cookie)
        with transfer_outer(soda, state, root, env, url) as (tty, attrs):
            try:
                start, receipt = launch(tty, source, root, log, True)
                offset = len(tty.data)
                send(tty, b'\x02M', log)
                frame(tty, '> Existing tab', log, 'kind', after=offset)
                offset = len(tty.data)
                send(tty, b'\r', log)
                frame(tty, target_tab['id'].replace('-', '')[:8], log, 'destination', after=offset,
                      predicate=lambda f: any(line.startswith('> ' + target_ws['id'].replace('-', '')[:8]) and target_tab['id'].replace('-', '')[:8] in line for line in f['lines']))
                offset = len(tty.data)
                send(tty, b'\r', log)
                frame(tty, 'Unavailable: DifferentWorktree', log, 'reason', after=offset)
                assert [b['op'] for b in tty.git_tap.management_bodies] == ['begin', 'prepare']
                offset = len(tty.data)
                send(tty, b'\x1b', log)
                normal(tty, source, log, 'return', after=offset)
                fence(tty, receipt, log, 'fresh')
                assert snapshot(url, cookie) == before and pane_run(url, cookie, source) == run
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)



def small_case(soda, root, log):
    import select
    import time
    from smoke_terminal_viewer import resize, screen
    from smoke_terminal_tab_management import COLUMNS, ROWS
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        source, run = create_pane(url, cookie, root, program)
        ws, _ = locate(snapshot(url, cookie), source)
        added = edit(url, cookie, {'op':'add_tab', 'workspace_id':ws['id'], 'cwd':str(root), 'shell':str(program)})
        edit(url, cookie, {'op':'focus_pane', 'pane_id':source})
        before = snapshot(url, cookie)
        with transfer_outer(soda, state, root, env, url) as (tty, attrs):
            try:
                start, receipt = launch(tty, source, root, log, True)
                choose(tty, root, log, ws['id'], added['tab_id'])
                offset = len(tty.data)
                resize(tty.fd, 24, 5)
                deadline = time.monotonic() + 20
                while True:
                    current = screen(tty.data, (24, 5))
                    if len(tty.data) > offset and 'Enlarge terminal' in '\n'.join(current['lines']):
                        (log / 'small.screen.json').write_text(json.dumps(current, indent=2))
                        break
                    remaining = deadline - time.monotonic()
                    assert remaining > 0, current
                    if select.select([tty.fd], [], [], min(.1, remaining))[0]:
                        tty.receive(remaining, b'Enlarge terminal')
                one_outer_read(tty, b'y', root, log, 'small-y')
                assert snapshot(url, cookie) == before
                offset = len(tty.data)
                one_outer_read(tty, b'\x1b', root, log, 'small-cancel')
                fixture.until(lambda: any(b['op'] == 'verify' for b in tty.git_tap.management_bodies), timeout=20)
                deadline = time.monotonic() + 20
                while True:
                    current = screen(tty.data, (24, 5))
                    if current['lines'][0].startswith('Local') and source[:8] in current['lines'][1] and 'active' in current['lines'][1]:
                        (log / 'small-return.screen.json').write_text(json.dumps(current, indent=2))
                        break
                    remaining = deadline - time.monotonic()
                    assert remaining > 0, current
                    if select.select([tty.fd], [], [], min(.1, remaining))[0]:
                        tty.receive(remaining, source[:8].encode())
                resize(tty.fd, COLUMNS, ROWS)
                normal(tty, source, log, 'return', after=offset)
                fence(tty, receipt, log, 'fresh')
                assert pane_run(url, cookie, source) == run
                assert not any(b['op'] == 'apply' for b in tty.git_tap.management_bodies)
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)


def stopped_case(soda, root, log):
    from native_ws import WebSocket
    from smoke_terminal_viewer import query_session, resize
    from smoke_terminal_tab_management import COLUMNS, ROWS, OPEN, start_probe
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        source, run = create_pane(url, cookie, root, program)
        ws, _ = locate(snapshot(url, cookie), source)
        added = edit(url, cookie, {'op':'add_tab', 'workspace_id':ws['id'], 'cwd':str(root), 'shell':str(program)})
        live = added['pane_id']
        live_run, live_pid = pane_run(url, cookie, live), status(url, cookie, live)['pid']
        edit(url, cookie, {'op':'focus_pane', 'pane_id':source})
        control = WebSocket(url, query_session(cookie))
        try:
            code, _, _ = fixture.http(url, 'POST', f'/api/v1/panes/{source}/stop', cookie=cookie,
                extra_headers={'soda-connection-id':control.connection, 'soda-run-id':run})
            assert code == 200
        finally:
            control.socket.close()
        with transfer_outer(soda, state, root, env, url) as (tty, attrs):
            try:
                send(tty, b'\n', log)
                start = start_probe(tty)
                tty.until(OPEN, start)
                resize(tty.fd, COLUMNS, ROWS)
                frame(tty, 'no running pane', log, 'stopped-source')
                choose(tty, root, log, ws['id'], added['tab_id'])
                tap = tty.git_tap
                tap.held_ordinal = 5
                tap.expected_pane, tap.expected_run, tap.ack_from = live, live_run, len(tap.commands)
                tap.ack_before_final = False
                tap.ordinal_gate = ResponseGate(b'POST /api/v1/terminal/move-pane ')
                offset = len(tty.data)
                one_outer_read(tty, b'y', root, log, 'apply')
                frame(tty, 'Selected stopped ' + source[:8], log, 'selected-stopped', after=offset)
                receipt = root / ('received_' + str(live_pid))
                fixture.until(receipt.exists, timeout=20)
                one_outer_read(tty, b'GHOST_STOPPED', root, log, 'stopped-input')
                assert b'GHOST_STOPPED' not in receipt.read_bytes()
                held_ok(tap.ordinal_gate, log)
                assert tap.ack_before_final
                tap.ordinal_gate.release.set()
                import select
                import time
                from smoke_terminal_viewer import screen
                fixture.until(lambda: [b['op'] for b in tty.git_tap.management_bodies].count('verify') == 2, timeout=20)
                fixture.until(lambda: any(c.get('method') == 'pane_ack' and c.get('params', {}).get('pane_id') == live and c.get('params', {}).get('run_id') == live_run for c in tty.git_tap.commands), timeout=20)
                deadline = time.monotonic() + 20
                selected = None
                attempts = 0
                while time.monotonic() < deadline:
                    offset = len(tty.data)
                    one_outer_read(tty, b'\x02\t', root, log, 'select-live-' + str(attempts))
                    attempts += 1
                    until = min(deadline, time.monotonic() + .5)
                    while time.monotonic() < until:
                        current = screen(tty.data, (COLUMNS, ROWS))
                        if len(tty.data) > offset and 'input ' + live[:8] in current['lines'][0]:
                            selected = current
                            break
                        if select.select([tty.fd], [], [], .05)[0]:
                            tty.receive(.1, live[:8].encode())
                    if selected is not None:
                        break
                assert selected is not None, 'fresh navigation never selected live pane'
                (log / 'selected-live.screen.json').write_text(json.dumps(selected, indent=2))
                (log / 'requests.json').write_text(json.dumps(tty.git_tap.management_bodies, indent=2))
                fence(tty, receipt, log, 'fresh')
                assert pane_run(url, cookie, live) == live_run and status(url, cookie, live)['pid'] == live_pid
                assert locate(snapshot(url, cookie), source)[1]['id'] == added['tab_id']
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)



def sixty_four_case(soda, root, log):
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        source, run = create_pane(url, cookie, root, program)
        ws, _ = locate(snapshot(url, cookie), source)
        for _ in range(63):
            added = edit(url, cookie, {'op':'add_tab', 'workspace_id':ws['id'], 'cwd':str(root), 'shell':str(program)})
        edit(url, cookie, {'op':'focus_pane', 'pane_id':source})
        before = snapshot(url, cookie)
        with transfer_outer(soda, state, root, env, url) as (tty, attrs):
            try:
                start, receipt = launch(tty, source, root, log, True)
                choose(tty, root, log, ws['id'], added['tab_id'])
                offset = len(tty.data)
                one_outer_read(tty, b'\x1b', root, log, 'cancel-last')
                normal(tty, source, log, 'return', after=offset)
                fence(tty, receipt, log, 'fresh')
                assert snapshot(url, cookie) == before and pane_run(url, cookie, source) == run
                assert not any(b['op'] == 'apply' for b in tty.git_tap.management_bodies)
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)



def protected_case(soda, root, log):
    import uuid
    uid = lambda: str(uuid.uuid4())
    state, env, program = setup(root, log)
    state.mkdir(mode=0o700)
    ws, tab_id, destination, source, sibling, other, boundary, binding = [uid() for _ in range(8)]
    def pane(id):
        return {'id':id, 'label':None, 'content':{'kind':'terminal', 'cwd':str(root), 'shell':str(program)}}
    source_tab = {'id':tab_id, 'label':'', 'focused_pane_id':source, 'zoomed_pane_id':None,
        'layout':{'kind':'split', 'id':boundary, 'direction':'right', 'ratio':0.5,
                  'first':{'kind':'pane','pane_id':source}, 'second':{'kind':'pane','pane_id':sibling}},
        'views':[{'id':binding, 'extension_key':'user:fixture', 'view_id':'details',
                  'target':'pane', 'pane_id':source, 'placement':'right'}],
        'panes':[pane(source), pane(sibling)]}
    target_tab = {'id':destination, 'label':'', 'focused_pane_id':other, 'zoomed_pane_id':None,
        'layout':{'kind':'pane','pane_id':other}, 'views':[], 'panes':[pane(other)]}
    body = {'schema_version':1, 'snapshot':{'saved_ms':0, 'groups':[], 'workspaces':[
        {'id':ws,'label':'','cwd':str(root),'project_dir':None,'group_id':None,
         'active_tab_id':tab_id,'tabs':[source_tab,target_tab]}],
        'focus':{'workspace_id':ws,'tab_id':tab_id,'pane_id':source}}}
    record = state / 'session.json'
    record.write_text(json.dumps(body))
    record.chmod(0o600)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        before = snapshot(url, cookie)
        with transfer_outer(soda, state, root, env, url) as (tty, attrs):
            try:
                start, receipt = launch_split(tty, url, cookie, source, root, log, True)
                offset = len(tty.data)
                send(tty, b'\x02M', log)
                frame(tty, '> Existing tab', log, 'kind', after=offset)
                offset = len(tty.data)
                send(tty, b'\r', log)
                frame(tty, 'Protected', log, 'protected-choice', after=offset,
                    predicate=lambda f: destination.replace('-', '')[:8] in '\n'.join(f['lines']))
                offset = len(tty.data)
                send(tty, b'\r', log)
                frame(tty, 'Unavailable: Protected', log, 'protected-reason', after=offset)
                assert [b['op'] for b in tty.git_tap.management_bodies] == ['begin']
                offset = len(tty.data)
                send(tty, b'\x1b', log)
                normal(tty, source, log, 'return', after=offset)
                fence(tty, receipt, log, 'fresh')
                assert snapshot(url, cookie) == before
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)



def before_send_case(soda, root, log):
    import termios
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        source, run = create_pane(url, cookie, root, program)
        ws, _ = locate(snapshot(url, cookie), source)
        added = edit(url, cookie, {'op':'add_tab', 'workspace_id':ws['id'], 'cwd':str(root), 'shell':str(program)})
        target, target_run = added['pane_id'], pane_run(url, cookie, added['pane_id'])
        edit(url, cookie, {'op':'focus_pane', 'pane_id':source})
        before = snapshot(url, cookie)
        with transfer_outer(soda, state, root, env, url) as (tty, attrs):
            tap = tty.git_tap
            try:
                start, receipt = launch(tty, source, root, log, True)
                choose(tty, root, log, ws['id'], added['tab_id'])
                tap.before_ordinal = 3
                offset = len(tty.data)
                one_outer_read(tty, b'y', root, log, 'apply')
                assert tap.before_held.wait(20)
                assert snapshot(url, cookie) == before
                one_outer_read(tty, b'GHOST_PENDING', root, log, 'pending')
                tty.until(b'VIEWER_STATUS_0', offset, timeout=30)
                assert termios.tcgetattr(tty.fd) == attrs
                assert b'GHOST_PENDING' not in receipt.read_bytes()
                tap.before_release.set()
                assert tap.before_response_done.wait(20)
                assert snapshot(url, cookie) == before
                assert pane_run(url, cookie, source) == run and pane_run(url, cookie, target) == target_run
                ops = [body['op'] for body in tap.management_bodies]
                assert ops.count('apply') == 1, ops
                assert tap.before_transport['kind'] in ('transport_error', 'upstream_eof')
                (log / 'requests.json').write_text(json.dumps({'bodies':tap.management_bodies,
                    'boundary':'before forwarding; actor admission not observed',
                    'transport':tap.before_transport}, indent=2))
                if tap.before_response is not None:
                    (log / 'late-response.http').write_bytes(tap.before_response)
                    if tap.before_response:
                        assert b'"status":"rejected"' in tap.before_response or not tap.before_response.startswith(b'HTTP/1.1 200'), tap.before_response
            finally:
                tap.before_release.set()
                (log / 'outer.bin').write_bytes(tty.data)


def main(soda, log):
    subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
    cases = [
        ('default-same-existing', lambda r,l: run_case(soda,r,l,False,False,False)),
        ('absolute-same-new', lambda r,l: run_case(soda,r,l,True,False,True)),
        ('absolute-cross-existing', lambda r,l: run_case(soda,r,l,True,True,False)),
        ('absolute-cross-new', lambda r,l: run_case(soda,r,l,True,True,True)),
        ('protected', lambda r,l: protected_case(soda,r,l)),
        ('64', lambda r,l: sixty_four_case(soda,r,l)),
        ('small', lambda r,l: small_case(soda,r,l)),
        ('stopped', lambda r,l: stopped_case(soda,r,l)),
        ('cancel', lambda r,l: cancel_case(soda,r,l)),
        ('stale', lambda r,l: stale_case(soda,r,l)),
        ('different-worktree', lambda r,l: different_worktree_case(soda,r,l)),
        ('source-other-tab', lambda r,l: run_case(soda,r,l,True,True,False,True,False,False,False,False,True)),
        ('focus-difference', lambda r,l: run_case(soda,r,l,True,False,False,True,False,False,True,True)),
        ('siblings', lambda r,l: run_case(soda,r,l,True,False,False,True,False,False,True)),
        ('before-send', lambda r,l: before_send_case(soda,r,l)),
        ('gates', lambda r,l: run_case(soda,r,l,True,False,False,True,False,True)),
        ('lost', lambda r,l: run_case(soda,r,l,True,False,False,True,True)),
        ('fixed-pane', lambda r,l: fixed(soda,r,l,'pane',(b'M',),PATH)),
        ('fixed-tab', lambda r,l: fixed(soda,r,l,'tab',(b'M',),PATH)),
        ('remote', lambda r,l: remote(soda,r,l,(b'M',),PATH)),
    ]
    selected = os.environ.get('SODA_TEST_TUI_PANE_TRANSFER_CASE')
    if selected:
        cases = [(name, run) for name, run in cases if name == selected]
        assert cases, 'unknown pane transfer case'
    completed = []
    with tempfile.TemporaryDirectory(prefix='soda-pane-transfer-') as directory:
        root = Path(directory)
        for name, run in cases:
            run(root / name, log / name)
            completed.append(name)
            print(json.dumps({'completed': completed}), flush=True)
    (log / 'cases.json').write_text(json.dumps(completed, indent=2) + '\n')


if __name__ == '__main__':
    binary = Path(sys.argv[1])
    assert binary.is_absolute() and binary.is_file() and os.access(binary, os.X_OK)
    log = Path(os.environ['SODA_TEST_TUI_PANE_TRANSFER_LOGDIR'])
    assert log.is_absolute() and log.is_dir()
    if len(sys.argv) == 3 and sys.argv[2] == '--isolated':
        main(str(binary), log)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
                        '--pid', '--fork', '--kill-child', '--mount-proc', '--net', sys.executable,
                        str(Path(__file__).resolve()), str(binary), '--isolated'], check=True)
