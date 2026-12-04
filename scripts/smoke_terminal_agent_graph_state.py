#!/usr/bin/python3
"""Local graph state and a failed-then-continued real engine launch."""
from contextlib import ExitStack
import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import time

from smoke_operator_launch import ENGINE
from smoke_agent_graph_links import add, update
from smoke_cli_graph_reads import change_screen, terminals
from smoke_terminal_agent_graph import (
    DIMENSIONS, GRAPH_HELP, WINDOW_CLOSE, ObserverWebSocket, capture_failure, choose,
    close_to_current_graph, form_key, form_with, graph_frame, graph_selection_after,
    identity, mouse, open_current_form, position, press, pump, selected_nodes, settings,
)
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_input import create_pane
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_tab_navigation import document, received, started
from smoke_terminal_viewer import fixture, login, query_session, resize, screen
from smoke_terminal_zoom import send_when_ready


def status(url, cookie, pane):
    code, _, result = fixture.http(url, 'GET', f'/api/v1/panes/{pane}/status', cookie=cookie)
    assert code == 200, (code, result)
    return result


def completed_graph(terminal, after, predicate, dimensions=DIMENSIONS):
    deadline = time.monotonic() + 8
    cursor = after
    while True:
        remaining = deadline - time.monotonic()
        assert remaining > 0, 'expected graph state was not displayed'
        end = terminal.until(GRAPH_HELP, cursor, timeout=remaining)
        lines = screen(terminal.data[:end], dimensions)['lines']
        if predicate(lines):
            return lines
        cursor = end


def completed_form(terminal, after, predicate):
    deadline = time.monotonic() + 8
    cursor = after
    while True:
        remaining = deadline - time.monotonic()
        assert remaining > 0, 'expected form state was not displayed'
        end = terminal.until(b'Tab/arrows move', cursor, timeout=remaining)
        lines = screen(terminal.data[:end], DIMENSIONS)['lines']
        if predicate(lines):
            return lines
        cursor = end


def receipt(terminal, after, phase):
    state = terminal.until(phase, after)
    return terminal.until(b'Tab move  Enter select  n new after completion  Esc', state)


def engine_failure_and_continue(terminal, url, cookie, ws, root, source, target_tab, supervisor):
    before = form_key(terminal, b'a')
    form_with(terminal, before, b'Choose fields, then review')
    # Select the second existing tab; options must be re-read for its anchor.
    after = form_key(terminal, b' ')
    completed_form(terminal, after, lambda lines:
        any('Tab:' in line and target_tab[:8] in line for line in lines)
        and any('Choose fields, then review' in line for line in lines))
    press(terminal, b'\t')
    press(terminal, b' ')  # only available engine is codex
    press(terminal, b'\t')
    press(terminal, b'GRAPH_ENGINE_RETRY')
    press(terminal, b'\t')
    press(terminal, b'\t')  # leave agent name automatic
    # Pane ordering follows the graph's workspace/tab ordering.
    press(terminal, b' ')
    press(terminal, b'\t')
    review_end = press(terminal, b'\r')
    review = screen(terminal.data[:review_end], DIMENSIONS)['lines']
    assert any(target_tab[:8] in line for line in review), review
    assert any('Codex' in line for line in review), review
    assert any(supervisor[:8] in line for line in review), review
    after = form_key(terminal, b'\r')
    end = receipt(terminal, after, b'Program start failed')
    lines = screen(terminal.data[:end], DIMENSIONS)['lines']
    assert any('attempt 1' in line for line in lines), lines
    assert any('run none' in line for line in lines), lines
    assert any('Continue failed stage' in line for line in lines), lines
    [workspace] = document(url, cookie)['workspaces']
    target = next(tab for tab in workspace['tabs'] if tab['id'] == target_tab)
    matches = [p for p in target['panes'] if p['label'] == 'GRAPH_ENGINE_RETRY']
    assert len(matches) == 1, matches
    child = matches[0]['id']
    assert any(child[:8] in line for line in lines), lines
    assert status(url, cookie, child)['run_id'] is None
    assert not (root / 'target' / 'launch-marker').exists()
    # The executable has always existed. Only its missing shebang interpreter
    # is installed after the server confirms a definite post-create failure.
    (root / 'engine-interpreter').symlink_to('/bin/sh')
    press(terminal, b'\t', b'Tab move  Enter select  n new after completion  Esc')
    after = form_key(terminal, b'\r')
    end = receipt(terminal, after, b'Ready (attempt 2)')
    lines = screen(terminal.data[:end], DIMENSIONS)['lines']
    assert any(child[:8] in line and 'run none' not in line for line in lines), lines
    marker_file = root / 'target' / 'launch-marker'
    fixture.until(marker_file.is_file)
    observed = marker_file.read_text().splitlines()
    child_status = status(url, cookie, child)
    assert observed == [str(root / 'target'), child, child_status['run_id'], str(child_status['pid']),
                        '0', 'unset', 'unset', 'xterm-256color', str(os.getuid()), 'tty'], observed
    [workspace] = document(url, cookie)['workspaces']
    target = next(tab for tab in workspace['tabs'] if tab['id'] == target_tab)
    assert [p['id'] for p in target['panes']].count(child) == 1
    assert sum(p['label'] == 'GRAPH_ENGINE_RETRY' for p in target['panes']) == 1
    links = settings(ws, 101)['links']
    assert len([l for l in links if l['rule']['kind'] == 'supervise'
                and l['from'] == child and l['to'] == supervisor]) == 1, links
    assert pane_run(url, cookie, source)
    print('ok isolated engine in real PTY: failed start then continue same pane, run and supervisor', flush=True)
    after = form_key(terminal, b'\x1b')
    return completed_graph(terminal, after, lambda lines: any('Current' in line for line in lines))


def local_drag_and_pan(terminal, ws, lines, source, target):
    settings_before = settings(ws, 102)
    arrangement = ws.request(103, 'graph_layout_get')['result']
    lines = choose(terminal, source, lines)
    original = position(lines, source[:8])
    other = position(lines, target[:8])
    after = len(terminal.data)
    mouse(terminal, 0, original[0] + 3, original[1])
    mouse(terminal, 32, original[0] + 5, original[1] + 1)
    mouse(terminal, 0, original[0] + 5, original[1] + 1, 'm')
    lines = completed_graph(terminal, after,
        lambda frame: position(frame, source[:8]) == (original[0] + 2, original[1] + 1))
    assert position(lines, target[:8]) == other
    before = selected_nodes(lines)
    after = form_key(terminal, b'\x1b')
    lines = graph_selection_after(terminal, after, before, empty=True)
    first, second = position(lines, source[:8]), position(lines, target[:8])
    after = form_key(terminal, b'\x1b[C')
    lines = completed_graph(terminal, after,
        lambda frame: position(frame, source[:8]) == (first[0] + 2, first[1]))
    assert position(lines, target[:8]) == (second[0] + 2, second[1])
    assert settings(ws, 104) == settings_before
    assert ws.request(105, 'graph_layout_get')['result'] == arrangement
    print('ok node drag and unselected pan keep shared settings and arrangement', flush=True)
    return lines


def resize_and_closed_origin(terminal, url, cookie, lines, source, origin_tab):
    original = position(lines, source[:8])
    prior = selected_nodes(lines)
    after = len(terminal.data)
    mouse(terminal, 0, original[0] + 3, original[1])
    lines = graph_selection_after(terminal, after, prior)
    assert source[:8] in selected_nodes(lines), 'mouse-down did not select the source node'
    after = len(terminal.data)
    resize(terminal.fd, 26, 10)
    end = terminal.until(b'Graph requires 27 columns ', after)
    assert screen(terminal.data[:end], (26, 10))['lines'][1].startswith('Graph requires 27 columns')
    after = len(terminal.data)
    resize(terminal.fd, *DIMENSIONS)
    lines = completed_graph(terminal, after, lambda frame: any('Current' in line for line in frame))
    before_release = len(terminal.data)
    mouse(terminal, 0, original[0] + 3, original[1], 'm')
    after = form_key(terminal, b'r')
    lines = completed_graph(terminal, after, lambda frame: any('Current' in line for line in frame))
    assert b'Live |' not in terminal.data[before_release:]
    # The mouse-down selected a node. One Escape only clears selection.
    assert selected_nodes(lines), 'mouse-down selection disappeared before staged Escape'
    after = form_key(terminal, b'\x1b')
    lines = graph_selection_after(terminal, after, selected_nodes(lines), empty=True)
    edit(url, cookie, {'op': 'close_tab', 'tab_id': origin_tab, 'expected_pane_ids': [source]})
    # Current graph stays alive after the originating tab is removed.
    after = len(terminal.data)
    lines = completed_graph(terminal, after,
        lambda frame: any('Current' in line for line in frame)
        and not any(source[:8] in line for line in frame))
    after = form_key(terminal, b'\x1b')
    completed_graph(terminal, after,
        lambda frame: any('Original tab unavailable; graph remains open' in line for line in frame))
    print('ok small graph recovery, stale release and closed origin stay in graph', flush=True)


def click_window(terminal, lines, target, receipts):
    x, y = position(lines, target[:8])
    after = len(terminal.data)
    mouse(terminal, 0, x + 3, y)
    mouse(terminal, 0, x + 3, y, 'm')
    terminal.until(b'Live |', after)
    body = terminal.until(marker(target), after)
    terminal.until(b'\x1b[?25h', body)
    send_when_ready(terminal, receipts / target, b'C')
    after = form_key(terminal, WINDOW_CLOSE)
    lines = completed_graph(terminal, after, lambda frame: any('Current' in line for line in frame))
    print('ok click opens the selected live PTY; drag only moves the node', flush=True)
    return lines


def approval_form(terminal, ws, source, target):
    before = open_current_form(terminal, b'l')
    press(terminal, b'\t')  # after the existing supervise link: Add link
    press(terminal, b'\r')
    press(terminal, b'\t')
    # The default destination is the second pane.
    press(terminal, b'\t')
    press(terminal, b' ')
    press(terminal, b' ')   # trigger -> supervise -> approval
    for _ in range(3):
        press(terminal, b'\t')
    press(terminal, b'40')  # approval output lines
    for _ in range(4):
        press(terminal, b'\t')
    press(terminal, b'\r')
    press(terminal, b'\r')
    fixture.until(lambda: len(settings(ws, 110)['links']) == 2)
    saved = terminal.until(b'Saved; reading current settings', before)
    links = settings(ws, 111)['links']
    [approval] = [link for link in links if link['rule']['kind'] == 'approval']
    assert (approval['from'], approval['to'], approval['rule']['mode'],
            approval['rule']['output_lines']) == (source, target, 'notify', 40), approval
    form_with(terminal, saved, approval['id'][:8].encode())
    lines = close_to_current_graph(terminal, '2 links')
    lines = choose(terminal, target, lines)
    assert any('Approval' in line and '0/1' in line for line in lines), lines
    before = open_current_form(terminal, b'l')
    press(terminal, b'\t')
    press(terminal, b'\r')
    for _ in range(7):
        press(terminal, b'\t')
    press(terminal, b' ')   # notify -> delegate
    press(terminal, b'\t')
    press(terminal, b'\x7f')
    press(terminal, b'2')
    press(terminal, b'\t')
    press(terminal, b'\r')
    press(terminal, b'\r')
    fixture.until(lambda: any(l['id'] == approval['id'] and l['limit'] == 2
                              and l['rule']['mode'] == 'delegate' for l in settings(ws, 112)['links']))
    saved = terminal.until(b'Saved; reading current settings', before)
    form_with(terminal, saved, b'Links: Enter edit')
    close_to_current_graph(terminal, 'Approval', '0/2')
    before = open_current_form(terminal, b'l')
    press(terminal, b'\t')
    press(terminal, b'd')
    press(terminal, b'\r')
    fixture.until(lambda: all(l['id'] != approval['id'] for l in settings(ws, 113)['links']))
    saved = terminal.until(b'Saved; reading current settings', before)
    form_with(terminal, saved, b'Links: Enter edit')
    # Selecting the second endpoint means a deleted approval disappears from
    # the selected-node detail, which now displays the one-link count.
    lines = close_to_current_graph(terminal, '1 links')
    print('ok approval create, edit mode and limit, delete through TUI forms', flush=True)
    return lines


def supervise_edit(terminal, ws, lines, source):
    lines = choose(terminal, source, lines)
    assert any('Supervise' in line and '0/10' in line for line in lines), lines
    before = open_current_form(terminal, b'l')
    press(terminal, b'\r')
    for _ in range(8):
        press(terminal, b'\t')
    press(terminal, b'\x7f')
    press(terminal, b'\x7f')
    press(terminal, b'3')
    press(terminal, b'\t')
    press(terminal, b'\r')
    press(terminal, b'\r')
    fixture.until(lambda: any(l['rule']['kind'] == 'supervise' and l['limit'] == 3
                              for l in settings(ws, 109)['links']))
    saved = terminal.until(b'Saved; reading current settings', before)
    form_with(terminal, saved, b'Links: Enter edit')
    lines = close_to_current_graph(terminal, 'Supervise', '0/3')
    after = form_key(terminal, b'\x1b')
    lines = graph_selection_after(terminal, after, selected_nodes(lines), empty=True)
    print('ok supervise edit and fresh graph limit', flush=True)
    return lines


def run(soda, root, pane_only=False):
    state, receipts = root / 'state', root / 'receipts'
    receipts.mkdir()
    for name in ('origin', 'target', 'bin'):
        (root / name).mkdir()
    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    engine = root / 'bin' / 'codex'
    engine.write_text(ENGINE.replace('#!/bin/sh', f'#!{root / "engine-interpreter"}', 1)
                      .replace('if test -t', '/usr/bin/id -u >> .launch-marker\nif test -t', 1))
    engine.chmod(0o700)
    env = {'PATH': f'{root / "bin"}:/usr/bin:/bin', 'HOME': str(root), 'LANG': 'C.UTF-8',
           'TERM': 'xterm-256color', 'SODA_FIXTURE_RECEIPTS': str(receipts),
           'TMPDIR': str(root), 'XDG_CONFIG_HOME': str(root / 'config'),
           'XDG_DATA_HOME': str(root / 'data'), 'XDG_CACHE_HOME': str(root / 'cache'),
           'XDG_STATE_HOME': str(root / 'xdg-state')}
    with ExitStack() as stack:
        _, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        source, source_run = create_pane(url, cookie, root / 'origin', program)
        [workspace] = document(url, cookie)['workspaces']
        origin_tab = workspace['tabs'][0]['id']
        added = edit(url, cookie, {'op': 'add_tab', 'workspace_id': workspace['id'],
                                   'cwd': str(root / 'target'), 'shell': str(program)})
        target, target_tab = added['pane_id'], added['tab_id']
        fixture.until((receipts / target / 'received').is_file)
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': source})
        ws = ObserverWebSocket(url, query_session(cookie))
        stack.callback(ws.socket.close)
        with outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env,
                   dimensions=DIMENSIONS) as (terminal, attrs), capture_failure(terminal, 'state'):
            os.write(terminal.fd, b'\n')
            baseline = started(terminal, marker(source))
            send_when_ready(terminal, receipts / source, b'O')
            _, lines = identity(terminal, (source, target))
            lines = engine_failure_and_continue(terminal, url, cookie, ws, root, source, target_tab, source)
            if pane_only:
                leave(terminal, baseline, attrs)
                return
            lines = supervise_edit(terminal, ws, lines, source)
            lines = approval_form(terminal, ws, source, target)
            lines = local_drag_and_pan(terminal, ws, lines, source, target)
            lines = click_window(terminal, lines, target, receipts)
            resize_and_closed_origin(terminal, url, cookie, lines, source, origin_tab)
            leave(terminal, baseline, attrs)


def usage(soda, root):
    root.mkdir()
    state = root / 'state'
    source_program, target_program, phase, capture = terminals(root)
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'LANG': 'C.UTF-8', 'TERM': 'xterm-256color'}
    with ExitStack() as stack:
        _, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        source, _ = create_pane(url, cookie, root, source_program)
        target, _ = create_pane(url, cookie, root, target_program)
        fixture.until(capture.exists)
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': source})
        ws = ObserverWebSocket(url, query_session(cookie))
        stack.callback(ws.socket.close)
        rule = {'kind': 'trigger', 'on': 'done', 'prompt': 'GRAPH_USAGE_DELIVERY',
                'output_lines': None, 'when_busy': 'wait'}
        reply = update(ws, 201, settings(ws, 200)['revision'],
                       [{**add(source, target, rule), 'limit': 2}])
        assert 'result' in reply, reply
        revision = reply['result']['revision']
        with outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env,
                   dimensions=DIMENSIONS) as (terminal, attrs), capture_failure(terminal, 'usage'):
            os.write(terminal.fd, b'\n')
            baseline = started(terminal, '›'.encode())
            terminal.until(f'input {source[:8]}'.encode(), baseline)
            _, lines = identity(terminal, (source, target))
            lines = choose(terminal, source, lines)
            assert any('Trigger' in line and '0/2' in line for line in lines), lines
            # Existing actual Codex-screen fixture needs stable samples on both
            # sides of its working-to-idle transition and debounce interval.
            pump(terminal, 3.2)
            change_screen(phase, 'working')
            pump(terminal, 1.2)
            after = len(terminal.data)
            change_screen(phase, 'idle')
            expected = b'\x1b[200~GRAPH_USAGE_DELIVERY\x1b[201~\r'
            deadline = time.monotonic() + 8
            while capture.read_bytes() != expected:
                remaining = deadline - time.monotonic()
                assert remaining > 0, 'expected graph delivery was not received'
                if select.select([terminal.fd], [], [], min(remaining, .1))[0]:
                    terminal.receive(min(remaining, .25), b'graph output')
            lines = completed_graph(terminal, after,
                lambda frame: any('Trigger' in line and '1/2' in line for line in frame))
            projection = ws.request(202, 'graph_screen_read')['result']
            assert projection['revision'] == revision
            assert projection['links'][0]['used'] == 1
            assert settings(ws, 203)['revision'] == revision
            print('ok real delivery changes graph 0/2 to 1/2 without settings revision', flush=True)
            leave(terminal, baseline, attrs)


def main(soda, usage_only=False):
    fixture.binary = soda
    if not usage_only:
        with tempfile.TemporaryDirectory(prefix='soda-tui-graph-state-') as directory:
            root = Path(directory)
            run(soda, root)
    with tempfile.TemporaryDirectory(prefix='soda-tui-graph-usage-') as directory:
        usage(soda, Path(directory) / 'case')


if __name__ == '__main__':
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    flags = sys.argv[2:]
    assert all(flag in ('--usage-only', '--isolated', '--pane-only') for flag in flags)
    usage_only = '--usage-only' in flags
    if '--pane-only' in flags:
        assert not usage_only and '--isolated' not in flags
        fixture.binary = binary
        with tempfile.TemporaryDirectory(prefix='soda-tui-graph-pane-') as directory:
            run(binary, Path(directory), pane_only=True)
    elif '--isolated' in flags:
        subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
        main(binary, usage_only)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
                        '--kill-child', '--mount-proc', '--propagation', 'private',
                        sys.executable, str(Path(__file__).resolve()), binary,
                        *(['--usage-only'] if usage_only else []), '--isolated'], check=True)
