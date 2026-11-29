"""Exercise local pane arrangement through a real terminal and isolated server."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from smoke_terminal_workspace_management import setup, normal, one_outer_read, held_ok
from smoke_terminal_tab_management import (fixture, login, outer, frame, fence, send,
    wait_value, snapshot, pane_run, leave)
from smoke_terminal_pane_management import (OrdinalTap, selected_receipt, launch_split,
    status, pane_state)
from smoke_terminal_cycle import edit, split
from smoke_terminal_input import create_pane
from smoke_terminal_viewer import management_tap, ResponseGate

PATH = b'/api/v1/terminal/arrange-pane'

@contextmanager
def arrangement_outer(soda, state, root, env, url):
    proxy = root / 'arrangement-proxy'
    with management_tap(url, lambda endpoint: OrdinalTap(endpoint, state, proxy, PATH)) as tap:
        with outer(soda, ['--state-dir', str(proxy)], root / 'viewer.pid', root, env) as (tty, attrs):
            tty.git_tap = tap
            yield tty, attrs

def tab(url, cookie):
    return snapshot(url, cookie)['workspaces'][0]['tabs'][0]

def leaves(layout):
    if layout['kind'] == 'pane':
        return [layout['pane_id']]
    return leaves(layout['first']) + leaves(layout['second'])

def splits(layout):
    if layout['kind'] == 'pane':
        return {}
    return {layout['id']: layout, **splits(layout['first']), **splits(layout['second'])}

def parent(layout, pane):
    if layout['kind'] == 'pane':
        return None
    for side in ('first', 'second'):
        child = layout[side]
        if child['kind'] == 'pane' and child['pane_id'] == pane:
            return layout
        found = parent(child, pane)
        if found:
            return found
    return None

def child_position(screen, pid):
    token = 'CHILD_' + str(pid)
    return next((row, line.index(token)) for row, line in enumerate(screen['lines']) if token in line)

def screen_step(tty, keys, text, log, tag, predicate=None):
    offset = len(tty.data)
    send(tty, keys, log)
    return frame(tty, text, log, tag, after=offset, predicate=lambda f: f['lines'][0] == 'Arrange pane' and (predicate is None or predicate(f)))

def open_editor(tty, source, log, tag):
    return screen_step(tty, b'\x02A', 'Arrange pane', log, tag,
        )

def prepare(tty, url, cookie, source, operation, target, log, tag, edge=b'h'):
    open_editor(tty, source, log, tag + '-menu')
    assert 'Source ' + source[:8] in '\n'.join(frame(tty, 'Arrange pane', log, tag + '-source')['lines'])
    index = {'swap': 0, 'move': 1, 'resize': 2, 'replace': 3}[operation]
    if index:
        send(tty, b'j' * index, log)
    if operation == 'resize':
        boundary = parent(tab(url, cookie)['layout'], source)
        axis = boundary['direction'].capitalize()
        next_ratio = min(.95, boundary['ratio'] + .05)
        screen_step(tty, b'\r', 'Resize ' + axis + ':', log, tag + '-ratio', lambda f: 'Enter' in '\n'.join(f['lines']))
        screen_step(tty, b'l' if axis == 'Right' else b'j', f'→ {next_ratio:.2f}', log, tag + '-ratio-draft', lambda f: 'Resize ' + axis + ':' in '\n'.join(f['lines']))
        screen_step(tty, b'\r', 'Resize boundary to', log, tag + '-confirm', lambda f: 'Enter: confirm / Esc: cancel' in '\n'.join(f['lines']) and f'{next_ratio:.2f}' in '\n'.join(f['lines']))
    else:
        screen_step(tty, b'\r', 'choose pane', log, tag + '-peers')
        peers = [p for p in leaves(tab(url, cookie)['layout']) if p != source]
        index = peers.index(target)
        if index:
            send(tty, b'j' * index, log)
        frame(tty, target[:8], log, tag + '-target', predicate=lambda f: any(line.lstrip().startswith('> ' + target[:8]) for line in f['lines']))
        if operation == 'move':
            screen_step(tty, b'\r', 'Move relative to', log, tag + '-edge')
            screen_step(tty, edge, 'Enter: confirm', log, tag + '-confirm', lambda f: target[:8] in '\n'.join(f['lines']) and 'Move ' in '\n'.join(f['lines']))
        elif operation == 'replace':
            screen_step(tty, b'\r', 'Replace ' + target[:8], log, tag + '-confirm', lambda f: 'y: confirm / n: cancel' in '\n'.join(f['lines']))
        else:
            screen_step(tty, b'\r', 'Swap with ' + target[:8], log, tag + '-confirm', lambda f: 'Enter: confirm / Esc: cancel' in '\n'.join(f['lines']))

def operations(soda, root, log, explicit):
    state, env, program = setup(root, log, explicit)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        first, first_run = create_pane(url, cookie, root, program)
        second, second_run = split(url, cookie, first, root, program)
        third, third_run = split(url, cookie, second, root, program)
        runs = {first:first_run, second:second_run, third:third_run}
        pids = {p:status(url, cookie, p)['pid'] for p in runs}
        edit(url, cookie, {'op':'focus_pane', 'pane_id':third})
        args = ['--state-dir', str(state)] if explicit else []
        with outer(soda, args, root / 'viewer.pid', root, env) as (tty, attrs):
            try:
                start, _ = launch_split(tty, url, cookie, third, root, log)
                offset = len(tty.data)
                send(tty, b'\x02\t', log)
                normal(tty, first, log, 'select-source', after=offset)
                receipt = selected_receipt(tty, url, cookie, first, root, log, 'source-child')
                fence(tty, receipt, log, 'source-ready')
                assert snapshot(url, cookie)['focus']['pane_id'] == third
                previous = tab(url, cookie)['layout']
                before_screen = frame(tty, 'CHILD_' + str(pids[first]), log, 'before-positions', predicate=lambda f: all('CHILD_' + str(pid) in '\n'.join(f['lines']) for pid in pids.values()))
                steps = [('swap', second, None, 'swap'), ('resize', None, None, 'resize-down'),
                         ('move', third, b'h', 'move-left'), ('resize', None, None, 'resize-right'),
                         ('move', third, b'l', 'move-right'), ('move', third, b'k', 'move-up'),
                         ('move', third, b'j', 'move-down'), ('replace', second, None, 'replace')]
                for op, target, edge, tag in steps:
                    prepare(tty, url, cookie, first, op, target, log, tag, edge=edge or b'h')
                    offset = len(tty.data)
                    send(tty, b'y' if op == 'replace' else b'\r', log)
                    current = wait_value(lambda: tab(url, cookie), lambda t: t['layout'] != previous)
                    current_layout = current['layout']
                    before_leaves, after_leaves = leaves(previous), leaves(current_layout)
                    if op == 'swap':
                        expected = list(before_leaves)
                        a, b = expected.index(first), expected.index(second)
                        expected[a], expected[b] = expected[b], expected[a]
                        assert after_leaves == expected
                    elif op == 'move':
                        added = set(splits(current_layout)) - set(splits(previous))
                        assert len(added) == 1
                        inserted = splits(current_layout)[next(iter(added))]
                        expected_direction = 'right' if edge in (b'h', b'l') else 'down'
                        assert inserted['direction'] == expected_direction
                        expected_children = (first, third) if edge in (b'h', b'k') else (third, first)
                        assert (inserted['first']['pane_id'], inserted['second']['pane_id']) == expected_children
                        assert len(set(after_leaves)) == 3 and set(after_leaves) == set(before_leaves)
                    elif op == 'resize':
                        old_parent, new_parent = parent(previous, first), parent(current_layout, first)
                        assert old_parent['id'] == new_parent['id'] and old_parent['direction'] == ('down' if tag == 'resize-down' else 'right')
                        assert abs(new_parent['ratio'] - old_parent['ratio'] - .05) < 1e-8
                        for sid in set(splits(previous)) - {old_parent['id']}:
                            assert splits(previous)[sid]['ratio'] == splits(current_layout)[sid]['ratio']
                    else:
                        assert set(after_leaves) == {first, third}
                    previous = current_layout
                    after_screen = normal(tty, first, log, tag + '-normal', after=offset)
                    if op == 'swap':
                        after_screen = frame(tty, 'CHILD_' + str(pids[first]), log, 'swap-positions', after=offset, predicate=lambda f: all('CHILD_' + str(pid) in '\n'.join(f['lines']) for pid in pids.values()))
                        assert child_position(before_screen, pids[first]) == child_position(after_screen, pids[second])
                        assert child_position(before_screen, pids[second]) == child_position(after_screen, pids[first])
                        assert child_position(before_screen, pids[third]) == child_position(after_screen, pids[third])
                    elif op == 'move':
                        after_screen = frame(tty, 'CHILD_' + str(pids[first]), log, tag + '-positions', after=offset, predicate=lambda f: all('CHILD_' + str(pid) in '\n'.join(f['lines']) for pid in pids.values()))
                        source_pos = child_position(after_screen, pids[first])
                        target_pos = child_position(after_screen, pids[third])
                        assert {b'h': source_pos[1] < target_pos[1], b'l': source_pos[1] > target_pos[1],
                                b'k': source_pos[0] < target_pos[0], b'j': source_pos[0] > target_pos[0]}[edge]
                    selected_receipt(tty, url, cookie, first, root, log, tag + '-source')
                    fence(tty, receipt, log, tag + '-fresh')
                    for pane in ((first, third) if op == 'replace' else (first, second, third)):
                        assert pane_run(url, cookie, pane) == runs[pane]
                        assert status(url, cookie, pane)['pid'] == pids[pane]
                    if op == 'replace':
                        assert pane_state(url, cookie, second) is None
                        fixture.until(lambda: not Path('/proc', str(pids[second])).exists(), timeout=20)
                saved = tab(url, cookie)
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)
    with fixture.server(state, env, root) as (_, url, _):
        cookie = login(url, token)
        restored = tab(url, cookie)
        assert restored['layout'] == saved['layout']
        assert set(leaves(restored['layout'])) == {first, third}
        (log / 'restored.json').write_text(json.dumps(restored, indent=2))
        args = ['--state-dir', str(state)] if explicit else []
        with outer(soda, args, root / 'viewer.pid', root, env) as (tty, attrs):
            try:
                start, receipt = launch_split(tty, url, cookie, first, root, log)
                assert status(url, cookie, first)['pid'] is not None
                fence(tty, receipt, log, 'restart-fresh')
                leave(tty, start, attrs)
            finally:
                (log / 'restart.bin').write_bytes(tty.data)

def gates(soda, root, log, lost):
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        first, first_run = create_pane(url, cookie, root, program)
        second, second_run = split(url, cookie, first, root, program)
        expected_pid = status(url, cookie, second)['pid']
        with arrangement_outer(soda, state, root, env, url) as (tty, attrs):
            tap = tty.git_tap
            try:
                start, receipt = launch_split(tty, url, cookie, second, root, log, True)
                prepare(tty, url, cookie, second, 'swap', first, log, 'swap')
                assert [b['op'] for b in tap.management_bodies] == ['begin', 'prepare']
                update = tap.hold_http_response('POST /api/v1/terminal/arrange-pane ')
                ack_from = len(tap.commands)
                if not lost:
                    confirmation = tap.hold_confirmation(second)
                    tap.held_ordinal = 5
                    tap.expected_pane, tap.expected_run, tap.ack_from = second, second_run, ack_from
                    tap.ack_before_final = False
                    tap.ordinal_gate = ResponseGate(b'POST /api/v1/terminal/arrange-pane ')
                offset = len(tty.data)
                one_outer_read(tty, b'\r', root, log, 'apply')
                held_ok(update, log)
                assert [b['op'] for b in tap.management_bodies].count('apply') == 1
                if not lost:
                    update.release.set()
                    assert confirmation.held.wait(20)
                    assert not any(c.get('method') == 'pane_ack' and c.get('params', {}).get('pane_id') == second for c in tap.commands[ack_from:])
                    one_outer_read(tty, b'\x1b[200~GHOST_PREACK', root, log, 'paste-start')
                    assert b'GHOST_PREACK' not in receipt.read_bytes()
                    confirmation.release.set()
                    assert confirmation.replied.wait(20)
                    fixture.until(lambda: any(c.get('method') == 'pane_ack' and c.get('params', {}).get('pane_id') == second and c.get('params', {}).get('run_id') == second_run for c in tap.commands[ack_from:]), timeout=20)
                    held_ok(tap.ordinal_gate, log)
                    assert tap.ack_before_final
                    one_outer_read(tty, b'GHOST_POSTACK\x1b[201~', root, log, 'paste-end')
                    assert b'GHOST_POSTACK' not in receipt.read_bytes()
                    tap.ordinal_gate.release.set()
                else:
                    frame(tty, 'Arrangement outcome unknown', log, 'unknown', after=offset)
                normal(tty, second, log, 'restored', after=offset)
                fence(tty, receipt, log, 'fresh')
                assert status(url, cookie, second)['pid'] == expected_pid
                assert pane_run(url, cookie, second) == second_run and pane_run(url, cookie, first) == first_run
                assert b'GHOST_PREACK' not in receipt.read_bytes() and b'GHOST_POSTACK' not in receipt.read_bytes()
                ops = [b['op'] for b in tap.management_bodies]
                assert ops == ['begin', 'prepare', 'apply', 'verify', 'verify'], ops
                (log / 'requests.json').write_text(json.dumps({'ops':ops, 'source_run':second_run, 'source_pid':expected_pid, 'lost_response':lost}, indent=2))
                leave(tty, start, attrs)
            finally:
                update = locals().get('update')
                if update: update.release.set()
                if tap.ordinal_gate: tap.ordinal_gate.release.set()
                (log / 'outer.bin').write_bytes(tty.data)

def cancel(soda, root, log):
    import select
    import time
    from smoke_terminal_viewer import screen, resize
    from smoke_terminal_tab_management import COLUMNS, ROWS
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        first, _ = create_pane(url, cookie, root, program)
        second, run = split(url, cookie, first, root, program)
        with arrangement_outer(soda, state, root, env, url) as (tty, attrs):
            try:
                start, receipt = launch_split(tty, url, cookie, second, root, log, True)
                before = tab(url, cookie)
                original_pid = status(url, cookie, second)['pid']
                boundary_id = parent(before['layout'], second)['id']
                for name, direction, expected in [('upper', b'j', .95), ('lower', b'k', .05)]:
                    open_editor(tty, second, log, name + '-menu')
                    send(tty, b'jj', log)
                    screen_step(tty, b'\r', 'Resize Down:', log, name + '-ratio',
                        lambda f: 'Enter' in '\n'.join(f['lines']))
                    screen_step(tty, direction * 20, 'Boundary limit reached', log, name + '-limit',
                        lambda f: f'→ {expected:.2f}' in '\n'.join(f['lines']))
                    before_requests = len(tty.git_tap.management_bodies)
                    screen_step(tty, b'\r', f'Resize boundary to {expected:.2f}', log, name + '-confirm',
                        lambda f: 'Enter: confirm / Esc: cancel' in '\n'.join(f['lines']))
                    requests = tty.git_tap.management_bodies[before_requests:]
                    assert len(requests) == 1 and requests[0]['op'] == 'prepare', requests
                    intent = requests[0]['intent']
                    assert intent['kind'] == 'resize' and intent['split_id'] == boundary_id
                    assert intent['ratio'] == expected, intent
                    assert tab(url, cookie) == before
                    offset = len(tty.data)
                    one_outer_read(tty, b'\x1b', root, log, name + '-cancel')
                    normal(tty, second, log, name + '-return', after=offset)
                    fence(tty, receipt, log, name + '-fresh')
                    assert tab(url, cookie) == before and pane_run(url, cookie, second) == run
                    assert status(url, cookie, second)['pid'] == original_pid
                    assert not any(body['op'] == 'apply' for body in tty.git_tap.management_bodies)
                prepare(tty, url, cookie, second, 'replace', first, log, 'replace')
                offset = len(tty.data)
                resize(tty.fd, 39, 6)
                deadline = time.monotonic() + 20
                while True:
                    current = screen(tty.data, (39, 6))
                    if len(tty.data) > offset and 'Enlarge terminal' in '\n'.join(current['lines']):
                        (log / 'small.screen.json').write_text(json.dumps(current, indent=2))
                        break
                    remaining = deadline - time.monotonic()
                    assert remaining > 0, current
                    if select.select([tty.fd], [], [], min(.1, remaining))[0]:
                        tty.receive(remaining, b'Enlarge terminal')
                one_outer_read(tty, b'y', root, log, 'small-confirm')
                assert pane_state(url, cookie, first) is not None
                offset = len(tty.data)
                resize(tty.fd, COLUMNS, ROWS)
                frame(tty, 'Replace ' + first[:8], log, 'resized-confirm', after=offset,
                    predicate=lambda f: 'y: confirm / n: cancel' in '\n'.join(f['lines']))
                for i, data in enumerate((b'\r', b'yEXTRA', b'\x1b[200~y', b'\x1b[201~', b'\x1b[<0;2;3M')):
                    one_outer_read(tty, data, root, log, 'invalid-' + str(i))
                assert tab(url, cookie) == before and pane_state(url, cookie, first)
                offset = len(tty.data)
                one_outer_read(tty, b'nGHOST_CANCEL', root, log, 'cancel')
                normal(tty, second, log, 'cancel-return', after=offset)
                fence(tty, receipt, log, 'cancel-fresh')
                assert b'GHOST_CANCEL' not in receipt.read_bytes()
                assert pane_run(url, cookie, second) == run
                assert not any(b['op'] == 'apply' for b in tty.git_tap.management_bodies)
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)


def sixty_four(soda, root, log):
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        first, _ = create_pane(url, cookie, root, program)
        queue = [first]
        for _ in range(63):
            source = queue.pop(0)
            added, _ = split(url, cookie, source, root, program)
            queue.extend([source, added])
        edit(url, cookie, {'op':'focus_pane', 'pane_id':first})
        edit(url, cookie, {'op':'zoom_pane', 'pane_id':first, 'enabled':True})
        target = leaves(tab(url, cookie)['layout'])[-1]
        with arrangement_outer(soda, state, root, env, url) as (tty, attrs):
            try:
                start, receipt = launch_split(tty, url, cookie, first, root, log, True)
                open_editor(tty, first, log, 'menu')
                screen_step(tty, b'\r', 'choose pane', log, 'peers')
                send(tty, b'j' * 62, log)
                frame(tty, target[:8], log, 'last-peer', predicate=lambda f: any(line.lstrip().startswith('> ' + target[:8]) for line in f['lines']))
                screen_step(tty, b'\r', 'Swap with ' + target[:8], log, 'confirm', lambda f: 'Enter: confirm' in '\n'.join(f['lines']))
                offset = len(tty.data)
                send(tty, b'\x03', log)
                normal(tty, first, log, 'cancel', after=offset)
                fence(tty, receipt, log, 'fresh')
                assert not any(b['op'] == 'apply' for b in tty.git_tap.management_bodies)
                leave(tty, start, attrs)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)

def stopped_zoom(soda, root, log):
    import select
    import time
    from native_ws import WebSocket
    from smoke_terminal_viewer import query_session, resize, screen
    from smoke_terminal_tab_management import start_probe, OPEN, COLUMNS, ROWS
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        first, first_run = create_pane(url, cookie, root, program)
        second, second_run = split(url, cookie, first, root, program)
        third, third_run = split(url, cookie, second, root, program)
        edit(url, cookie, {'op':'zoom_pane', 'pane_id':first, 'enabled':True})
        control = WebSocket(url, query_session(cookie))
        try:
            code, _, _ = fixture.http(url, 'POST', f'/api/v1/panes/{first}/stop', cookie=cookie,
                extra_headers={'soda-connection-id':control.connection, 'soda-run-id':first_run})
            assert code == 200
        finally:
            control.socket.close()
        with arrangement_outer(soda, state, root, env, url) as (tty, attrs):
            try:
                send(tty, b'\n', log)
                start = start_probe(tty)
                tty.until(OPEN, start)
                resize(tty.fd, COLUMNS, ROWS)
                frame(tty, 'no running pane', log, 'stopped')
                prepare(tty, url, cookie, first, 'replace', second, log, 'replace')
                tap = tty.git_tap
                tap.held_ordinal = 5
                tap.expected_pane, tap.expected_run = third, third_run
                tap.ack_from = len(tap.commands)
                tap.ack_before_final = False
                tap.ordinal_gate = ResponseGate(b'POST /api/v1/terminal/arrange-pane ')
                offset = len(tty.data)
                send(tty, b'y', log)
                wait_value(lambda: tab(url, cookie), lambda t: t['zoomed_pane_id'] is None and second not in leaves(t['layout']))
                frame(tty, 'Selected stopped ' + first[:8], log, 'selected-stopped', after=offset)
                third_pid = status(url, cookie, third)['pid']
                receipt = root / ('received_' + str(third_pid))
                fixture.until(receipt.exists, timeout=20)
                one_outer_read(tty, b'GHOST_STOPPED', root, log, 'navigation-only')
                assert b'GHOST_STOPPED' not in receipt.read_bytes()
                held_ok(tap.ordinal_gate, log)
                assert tap.ack_before_final
                ops = [body['op'] for body in tap.management_bodies]
                assert ops == ['begin', 'prepare', 'apply', 'verify', 'verify'], ops
                assert tap.management_grants[3] and tap.management_grants[3] == tap.management_grants[4]
                assert tap.management_grants[0] == tap.management_grants[1] == tap.management_grants[2]
                ack = next(c for c in tap.commands[tap.ack_from:] if c.get('method') == 'pane_ack' and c.get('params', {}).get('pane_id') == third and c.get('params', {}).get('run_id') == third_run)
                offset = len(tty.data)
                tap.ordinal_gate.release.set()
                frame(tty, 'Selected stopped ' + first[:8], log, 'final-redraw', after=offset)
                deadline = time.monotonic() + 20
                selected = None
                attempts = 0
                while time.monotonic() < deadline:
                    # One live pane remains, so each fresh selection is idempotent.
                    offset = len(tty.data)
                    one_outer_read(tty, b'\x02\t', root, log, 'select-live-' + str(attempts))
                    attempts += 1
                    until = min(deadline, time.monotonic() + .5)
                    while time.monotonic() < until:
                        current = screen(tty.data, (COLUMNS, ROWS))
                        if len(tty.data) > offset and 'input ' + third[:8] in current['lines'][0]:
                            selected = current
                            break
                        if select.select([tty.fd], [], [], .05)[0]:
                            tty.receive(.1, third[:8].encode())
                    if selected is not None:
                        break
                assert selected is not None, 'fresh navigation never selected the surviving live pane'
                (log / 'explicit-live.screen.json').write_text(json.dumps(selected, indent=2))
                (log / 'final-verify.json').write_text(json.dumps({'ops':ops, 'candidate_ack':ack, 'candidate_run':third_run, 'candidate_connection':tap.management_grants[4], 'selection_attempts':attempts}, indent=2))
                fence(tty, receipt, log, 'fresh')
                assert pane_run(url, cookie, third) == third_run and pane_state(url, cookie, second) is None
                leave(tty, start, attrs)
            finally:
                if tty.git_tap.ordinal_gate:
                    tty.git_tap.ordinal_gate.release.set()
                (log / 'outer.bin').write_bytes(tty.data)

def hidden_run_conflict(soda, root, log):
    import termios
    from native_ws import WebSocket
    from smoke_terminal_viewer import query_session
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        first, first_run = create_pane(url, cookie, root, program)
        second, second_run = split(url, cookie, first, root, program)
        edit(url, cookie, {'op':'zoom_pane', 'pane_id':first, 'enabled':True})
        with arrangement_outer(soda, state, root, env, url) as (tty, attrs):
            try:
                start, receipt = launch_split(tty, url, cookie, first, root, log, True)
                open_editor(tty, first, log, 'menu')
                screen_step(tty, b'\r', 'choose pane', log, 'peers')
                control = WebSocket(url, query_session(cookie))
                try:
                    code, _, _ = fixture.http(url, 'POST', f'/api/v1/panes/{second}/stop', cookie=cookie,
                        extra_headers={'soda-connection-id':control.connection, 'soda-run-id':second_run})
                    assert code == 200
                    assert fixture.http(url, 'POST', f'/api/v1/panes/{second}/start', cookie=cookie)[0] == 200
                finally:
                    control.socket.close()
                assert pane_run(url, cookie, second) != second_run
                offset = len(tty.data)
                send(tty, b'\r', log)
                tty.until(b'VIEWER_STATUS_0', offset, timeout=30)
                assert termios.tcgetattr(tty.fd) == attrs
                assert pane_run(url, cookie, first) == first_run
                assert not any(b['op'] == 'apply' for b in tty.git_tap.management_bodies)
                assert b'GHOST_CONFLICT' not in receipt.read_bytes()
            finally:
                (log / 'outer.bin').write_bytes(tty.data)

def before_send(soda, root, log):
    import termios
    state, env, program = setup(root, log)
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        first, first_run = create_pane(url, cookie, root, program)
        second, second_run = split(url, cookie, first, root, program)
        before = tab(url, cookie)['layout']
        with arrangement_outer(soda, state, root, env, url) as (tty, attrs):
            tap = tty.git_tap
            try:
                start, receipt = launch_split(tty, url, cookie, second, root, log, True)
                prepare(tty, url, cookie, second, 'swap', first, log, 'swap')
                tap.before_ordinal = 3
                offset = len(tty.data)
                one_outer_read(tty, b'\r', root, log, 'apply')
                assert tap.before_held.wait(20)
                assert tab(url, cookie)['layout'] == before
                one_outer_read(tty, b'GHOST_PENDING', root, log, 'pending')
                tty.until(b'VIEWER_STATUS_0', offset, timeout=30)
                assert termios.tcgetattr(tty.fd) == attrs
                tap.before_release.set()
                assert tap.before_response_done.wait(20)
                assert tab(url, cookie)['layout'] == before
                assert pane_run(url, cookie, first) == first_run and pane_run(url, cookie, second) == second_run
                assert b'GHOST_PENDING' not in receipt.read_bytes()
                ops = [body['op'] for body in tap.management_bodies]
                assert ops.count('apply') == 1, ops
                (log / 'requests.json').write_text(json.dumps({'ops':ops, 'boundary':'before send; not actor admission', 'transport':tap.before_transport}, indent=2))
            finally:
                tap.before_release.set()
                (log / 'outer.bin').write_bytes(tty.data)


def main(soda, log):
    from smoke_terminal_pane_management import fixed, remote
    subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
    cases = [('default', lambda r,l: operations(soda,r,l,False)),
             ('explicit', lambda r,l: operations(soda,r,l,True)),
             ('cancel', lambda r,l: cancel(soda,r,l)),
             ('gates', lambda r,l: gates(soda,r,l,False)),
             ('lost', lambda r,l: gates(soda,r,l,True)),
             ('stopped-zoom', lambda r,l: stopped_zoom(soda,r,l)),
             ('64', lambda r,l: sixty_four(soda,r,l)),
             ('hidden-run', lambda r,l: hidden_run_conflict(soda,r,l)),
             ('before-send', lambda r,l: before_send(soda,r,l)),
             ('fixed-pane', lambda r,l: fixed(soda,r,l,'pane', (b'A',), PATH)),
             ('fixed-tab', lambda r,l: fixed(soda,r,l,'tab', (b'A',), PATH)),
             ('remote', lambda r,l: remote(soda,r,l,(b'A',), PATH))]
    selected = os.environ.get('SODA_TEST_TUI_PANE_ARRANGEMENT_CASE')
    if selected:
        cases = [(n, f) for n, f in cases if n == selected]
        assert cases, 'unknown pane arrangement case'
    completed = []
    with tempfile.TemporaryDirectory(prefix='soda-pane-arrangement-') as directory:
        root = Path(directory)
        for name, run in cases:
            run(root / name, log / name)
            completed.append(name)
            print(json.dumps({'completed': completed}), flush=True)
    (log / 'cases.json').write_text(json.dumps(completed, indent=2) + '\n')

if __name__ == '__main__':
    binary = Path(sys.argv[1])
    assert binary.is_absolute() and binary.is_file() and os.access(binary, os.X_OK)
    log = Path(os.environ['SODA_TEST_TUI_PANE_ARRANGEMENT_LOGDIR'])
    assert log.is_absolute() and log.is_dir()
    if len(sys.argv) == 3 and sys.argv[2] == '--isolated':
        main(str(binary), log)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
                        '--pid', '--fork', '--kill-child', '--mount-proc', '--net', sys.executable,
                        str(Path(__file__).resolve()), str(binary), '--isolated'], check=True)
