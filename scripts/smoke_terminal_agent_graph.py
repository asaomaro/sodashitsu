#!/usr/bin/python3
"""Observe the local agent graph through ordinary soda and actual Linux PTYs.

The optional SODA_GRAPH_IDENTITY_ONLY=1 runs the same pane-identity assertion
without using the new graph RPCs. It is suitable for a saved old binary pair.
All server, state, processes and input recipients are private to this test.
"""
from contextlib import ExitStack, contextmanager
import hashlib
import os
from pathlib import Path
import re
import select
import subprocess
import sys
import tempfile
import time

from native_ws import WebSocket
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_input import BEGIN_PASTE, END_PASTE, create_pane
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_tab_navigation import received, started
from smoke_terminal_viewer import fixture, login, management_tap, query_session, resize, screen
from smoke_terminal_zoom import send_when_ready

GRAPH = b'\x02a'
WINDOW_CLOSE = b'\x02g'
WINDOW_TAB = b'\x02\r'
DIMENSIONS = (150, 32)
RESIZED = (100, 24)
FORM_HELP = b'Tab/arrows move'
GRAPH_HELP = b'Enter window Tab select'


def pump(terminal, seconds):
    deadline = time.monotonic() + seconds
    while (remaining := deadline - time.monotonic()) > 0:
        if not select.select([terminal.fd], [], [], remaining)[0]:
            return
        terminal.receive(min(remaining, .25), b'graph output')


def graph_frame(terminal, after, dimensions=DIMENSIONS):
    heading = terminal.until(b'Agent graph', after)
    end = terminal.until(GRAPH_HELP, heading)
    return end, screen(terminal.data[:end], dimensions)['lines']


def form_frame(terminal, after):
    terminal.until(b'Agent graph / settings', after)
    return terminal.until(FORM_HELP, after)


def form_with(terminal, after, marker):
    """Wait for the footer of the frame containing the required form state."""
    state = terminal.until(marker, after)
    return terminal.until(FORM_HELP, state)


def form_without_link(terminal, after, link_id):
    deadline = time.monotonic() + 8
    cursor = after
    while True:
        remaining = deadline - time.monotonic()
        assert remaining > 0, 'form did not display the current link list'
        end = terminal.until(FORM_HELP, cursor, timeout=remaining)
        lines = screen(terminal.data[:end], DIMENSIONS)['lines']
        if (any('Saved; reading current settings' in line for line in lines)
                and any('+ Add link' in line for line in lines)
                and not any(link_id[:8] in line for line in lines)):
            return end
        cursor = end


def form_key(terminal, key):
    # Rapid scripted form actions can generate more than the management
    # connection's 20 requests/second. Budget automated keystrokes; this is
    # not a readiness check, which still requires the completed frames below.
    delay = getattr(terminal, 'next_form_key', 0) - time.monotonic()
    if delay > 0:
        time.sleep(delay)
    terminal.next_form_key = time.monotonic() + .15
    after = len(terminal.data)
    os.write(terminal.fd, key)
    return after


def press(terminal, key, marker=FORM_HELP):
    after = form_key(terminal, key)
    return terminal.until(marker, after)


def position(lines, text):
    matches = [(line.index(text), y) for y, line in enumerate(lines[3:-1], 3) if text in line]
    assert len(matches) == 1, (text, matches)
    return matches[0]


def selected(lines, pane):
    x, y = position(lines, pane[:8])
    return y > 0 and lines[y - 1][x:x + 1] == '>'


def selected_nodes(lines):
    found = set()
    for y, line in enumerate(lines[3:-1], 3):
        for match in re.finditer(r'\b[0-9a-f]{8}\b', line):
            x = match.start()
            if lines[y - 1][x:x + 1] == '>':
                found.add(match.group())
    return found


def graph_selection_after(terminal, after, prior, *, empty=False, nonempty=False):
    deadline = time.monotonic() + 8
    cursor = after
    while True:
        remaining = deadline - time.monotonic()
        assert remaining > 0, ('graph selection did not change', prior)
        end = terminal.until(GRAPH_HELP, cursor, timeout=remaining)
        lines = screen(terminal.data[:end], DIMENSIONS)['lines']
        selection = selected_nodes(lines)
        if (not selection if empty else selection != prior and (selection or not nonempty)):
            return lines
        cursor = end


def choose(terminal, pane, lines):
    for _ in range(4):
        if selected(lines, pane):
            return lines
        prior = selected_nodes(lines)
        after = form_key(terminal, b'\t')
        lines = graph_selection_after(terminal, after, prior)
    if selected(lines, pane):
        return lines
    raise AssertionError(('node did not select', pane))


def mouse(terminal, code, x, y, final='M'):
    os.write(terminal.fd, f'\x1b[<{code};{x + 1};{y + 1}{final}'.encode())


def until_bytes(path, expected):
    fixture.until(lambda: path.is_file() and path.read_bytes() == expected)


def settings(ws, sequence):
    # The server limits each connection to 20 requests per second. Leave room
    # for other requests on this observer and avoid a 10 ms polling burst.
    delay = getattr(ws, 'next_settings_request', 0) - time.monotonic()
    if delay > 0:
        time.sleep(delay)
    ws.next_settings_request = time.monotonic() + .11
    reply = ws.request(sequence, 'graph_links_get', maximum=4 * 1024 * 1024)
    assert 'result' in reply, reply
    return reply['result']


class ObserverWebSocket(WebSocket):
    def frame(self):
        while True:
            opcode, data = super().frame()
            if opcode == 9:
                self.send(10, data)
            elif opcode == 10:
                continue
            elif opcode == 8:
                code = int.from_bytes(data[:2], 'big') if len(data) >= 2 else None
                raise AssertionError(f'observer websocket closed: code={code}, reason={data[2:]!r}')
            else:
                return opcode, data


def current_graph(terminal, after, *expected):
    """Observe a completed TUI graph frame reflecting the saved change."""
    deadline = time.monotonic() + 8
    cursor = after
    while True:
        remaining = deadline - time.monotonic()
        assert remaining > 0, ('graph did not catch up', expected)
        end = terminal.until(GRAPH_HELP, cursor, timeout=remaining)
        lines = screen(terminal.data[:end], DIMENSIONS)['lines']
        if all(any(value in line for line in lines) for value in ('Current', *expected)):
            print('ok TUI graph caught up:', ', '.join(expected), flush=True)
            return lines
        cursor = end


def close_to_current_graph(terminal, *expected):
    after = form_key(terminal, b'\x1b')
    return current_graph(terminal, after, *expected)


def open_current_form(terminal, key):
    after = form_key(terminal, key)
    form_frame(terminal, after)
    form_with(terminal, after, b'Current settings')
    return after


def edit_forms(terminal, ws, cookie, url):
    """Drive actual forms and check their effects in an independent WS."""
    before = form_key(terminal, b'p')
    form_frame(terminal, before)
    form_with(terminal, before, b'Current settings')
    press(terminal, b'\r')
    fixture.until(lambda: settings(ws, 40)['paused'])
    saved = terminal.until(b'Saved; reading current settings', before)
    # The resulting current settings may arrive after the save announcement.
    form_with(terminal, saved, b'Confirm resume all')
    close_to_current_graph(terminal, 'Current paused')
    resume = open_current_form(terminal, b'p')
    form_with(terminal, resume, b'Confirm resume all')
    press(terminal, b'\r')
    fixture.until(lambda: not settings(ws, 41)['paused'])
    form_with(terminal, resume, b'Confirm pause all')
    close_to_current_graph(terminal, 'Current active')

    before = form_key(terminal, b'l')
    form_frame(terminal, before)
    form_with(terminal, before, b'Current settings')
    press(terminal, b'\r')  # empty list: Add link
    for _ in range(4):
        press(terminal, b'\t')
    press(terminal, b'graph trigger')
    for _ in range(5):
        press(terminal, b'\t')
    press(terminal, b'\r')  # review
    press(terminal, b'\r')  # explicit save
    fixture.until(lambda: len(settings(ws, 42)['links']) == 1)
    added = settings(ws, 43)
    link = added['links'][0]
    assert link['rule']['kind'] == 'trigger' and link['rule']['prompt'] == 'graph trigger', link
    saved = terminal.until(b'Saved; reading current settings', before)
    form_with(terminal, saved, link['id'][:8].encode())
    lines = close_to_current_graph(terminal, '1 links')
    lines = choose(terminal, link['from'], lines)
    # Show the actual selected link and its limit before opening a fresh form.
    assert any('Trigger' in line and '0/1' in line for line in lines), lines
    open_current_form(terminal, b'l')
    press(terminal, b'\r')
    for _ in range(8):
        press(terminal, b'\t')
    press(terminal, b'\x7f')
    press(terminal, b'2')
    press(terminal, b'\t')
    press(terminal, b'\r')
    press(terminal, b'\r')
    fixture.until(lambda: settings(ws, 44)['links'][0]['limit'] == 2)
    edited = settings(ws, 45)['links'][0]
    assert (edited['id'], edited['from'], edited['to'], edited['rule']['kind']) == (link['id'], link['from'], link['to'], 'trigger')
    saved = terminal.until(b'Saved; reading current settings', saved)
    # Reopen after the edit so the next action is based on a completed fresh
    # graph_links_get, even though the list does not display the limit.
    form_with(terminal, saved, b'Links: Enter edit')
    close_to_current_graph(terminal, 'Trigger', '0/2')
    reopened = open_current_form(terminal, b'l')
    press(terminal, b'd')
    terminal.until(b'Delete link')
    press(terminal, b'\r')
    fixture.until(lambda: settings(ws, 46)['links'] == [])
    form_without_link(terminal, reopened, link['id'])
    close_to_current_graph(terminal, '0 links')

    observation = ws.request(47, 'graph_screen_read')['result']
    panes = observation['panes']
    supervisor = panes[0]['pane_id']
    first_tab = panes[0]['tab_id']
    before = form_key(terminal, b'a')
    form_frame(terminal, before)
    form_with(terminal, before, b'Choose fields, then review')
    press(terminal, b'\t')  # kind
    press(terminal, b'\t')  # name
    press(terminal, b'GRAPH_NEW_SHELL')
    press(terminal, b'\t')  # supervisor
    press(terminal, b' ')     # first terminal
    press(terminal, b'\t')  # review
    press(terminal, b'\r')
    after = form_key(terminal, b'\r')
    receipt = terminal.until(b'Pane operation', after)
    terminal.until(b'Tab move  Enter select  n new after completion  Esc', receipt)
    # The acknowledged server operation must complete after the form closes.
    press(terminal, b'\x1b', GRAPH_HELP)
    fixture.until(lambda: any(l['rule']['kind'] == 'supervise' and l['to'] == supervisor for l in settings(ws, 48)['links']))
    links = settings(ws, 49)['links']
    supervised = [l for l in links if l['rule']['kind'] == 'supervise' and l['to'] == supervisor]
    assert len(supervised) == 1
    created = supervised[0]['from']
    status, _, document = fixture.http(url, 'GET', '/api/v1/state', cookie=cookie)
    assert status == 200
    tabs = [tab for workspace in document['snapshot']['workspaces'] for tab in workspace['tabs']]
    target = next(tab for tab in tabs if tab['id'] == first_tab)
    assert sum(p['id'] == created and p['label'] == 'GRAPH_NEW_SHELL' for p in target['panes']) == 1
    assert pane_run(url, cookie, created)
    return created


def identity(terminal, panes):
    # No graph-specific RPC is needed for the old-binary negative control.
    offset = len(terminal.data)
    os.write(terminal.fd, GRAPH)
    if os.environ.get('SODA_GRAPH_IDENTITY_ONLY') == '1':
        pump(terminal, 1.5)
        completed = terminal.data.rfind(GRAPH_HELP, offset)
        end = completed + len(GRAPH_HELP) if completed >= 0 else len(terminal.data)
    else:
        current = terminal.until(b'Current', offset)
        end = terminal.until(GRAPH_HELP, current)
    lines = screen(terminal.data[:end], DIMENSIONS)['lines']
    for pane in panes:
        assert any(pane[:8] in line for line in lines), ('graph pane identity', pane)
    print('ok actual graph pane identity', flush=True)
    return offset, lines


@contextmanager
def capture_failure(terminal, scenario, tap=None):
    try:
        yield
    except BaseException:
        directory = os.environ.get('SODA_GRAPH_ARTIFACT_DIR')
        if directory:
            path = Path(directory)
            assert path.is_absolute() and path.is_dir(), 'artifact directory must be an existing absolute path'
            fd, name = tempfile.mkstemp(prefix=f'graph-{scenario}-', suffix='.tty', dir=path)
            try:
                with os.fdopen(fd, 'wb') as output:
                    output.write(terminal.data)
                digest = hashlib.sha256(terminal.data).hexdigest()
                print(f'{name} sha256={digest}', file=sys.stderr, flush=True)
                if tap is not None:
                    trace, trace_digest = tap.save_trace(path, scenario)
                    print(f'{trace} sha256={trace_digest} (trace-only proxy)', file=sys.stderr, flush=True)
            except BaseException:
                raise
        raise


def run_case(soda, root, explicit):
    root.mkdir()
    state = root / ('explicit-state' if explicit else 'sodashitsu-rust')
    receipts = root / 'receipts'
    receipts.mkdir()
    projects = [root / 'alpha', root / 'beta']
    for path in projects:
        path.mkdir()
    program = root / 'inner'
    # The input recorder is the existing real-PTY fixture. Enable bracketed
    # paste and SGR mouse in the actual child, and save its process identity.
    program.write_text(INNER.replace('tty.setraw(0)',
        '(record / "pid").write_text(str(os.getpid()))\ntty.setraw(0)\nos.write(1, b"\\x1b[?2004h\\x1b[?1000h\\x1b[?1006h")'))
    program.chmod(0o700)
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'LANG': 'C.UTF-8',
           'TERM': 'xterm-256color', 'XDG_STATE_HOME': str(root),
           'SODA_FIXTURE_RECEIPTS': str(receipts)}
    with ExitStack() as stack:
        _, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        first, first_run = create_pane(url, cookie, projects[0], program)
        second, second_run = create_pane(url, cookie, projects[1], program)
        for pane, label in [(first, 'GRAPH_ALPHA'), (second, 'GRAPH_BETA')]:
            edit(url, cookie, {'op': 'rename_pane', 'pane_id': pane, 'label': label})
            fixture.until((receipts / pane / 'received').is_file)
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': first})
        pids = {p: (receipts / p / 'pid').read_text() for p in (first, second)}
        assert pids[first] != pids[second]
        tap = None
        if os.environ.get('SODA_GRAPH_TRACE') == '1':
            from terminal_agent_graph_trace import GraphTraceTap
            proxy_state = root / 'trace-proxy-state'
            tap = stack.enter_context(management_tap(url, lambda origin: GraphTraceTap(origin, state, proxy_state)))
            args = ['--state-dir', str(proxy_state)]
            print(f'trace-only proxy for {root.name}; not an ordinary entry acceptance', flush=True)
        else:
            args = ['--state-dir', str(state)] if explicit else []
        with outer(soda, args, root / 'viewer.pid', root, env, dimensions=DIMENSIONS) as (terminal, attrs), capture_failure(terminal, root.name, tap):
            os.write(terminal.fd, b'\n')
            baseline = started(terminal, marker(first))
            send_when_ready(terminal, receipts / first, b'O')
            origin_before = received(receipts / first)
            graph_start, lines = identity(terminal, (first, second))
            assert any('GRAPH_ALPHA' in line for line in lines), 'GRAPH_ALPHA absent'
            assert any('GRAPH_BETA' in line for line in lines), 'GRAPH_BETA absent'
            if os.environ.get('SODA_GRAPH_IDENTITY_ONLY') == '1':
                return
            assert any('[p] [l] [a]' in line for line in lines), 'graph controls absent'
            assert received(receipts / first) == origin_before
            ws = ObserverWebSocket(url, query_session(cookie))
            stack.callback(ws.socket.close)
            edit_forms(terminal, ws, cookie, url)
            after = len(terminal.data)
            os.write(terminal.fd, b'r')
            _, lines = graph_frame(terminal, after)
            # A tab tag is a separate graph control; no input reaches the pane.
            tag_before = len(terminal.data)
            os.write(terminal.fd, b't')
            lines = graph_selection_after(terminal, tag_before, selected_nodes(lines), nonempty=True)
            assert received(receipts / first) == origin_before
            # The tag highlights its nodes using the same marker as selection.
            # Clear it before identifying the node selected by Tab.
            prior = selected_nodes(lines)
            after = form_key(terminal, b'\x1b')
            lines = graph_selection_after(terminal, after, prior, empty=True)
            # Move the selected node by keyboard and inspect actual cells.
            lines = choose(terminal, second, lines)
            before_position = position(lines, second[:8])
            after = len(terminal.data)
            os.write(terminal.fd, b'\x1b[C')
            _, lines = graph_frame(terminal, after)
            moved = position(lines, second[:8])
            assert moved == (before_position[0] + 2, before_position[1]), (before_position, moved)
            # Drag a background cell and verify both node positions move.
            first_before = position(lines, first[:8])
            second_before = position(lines, second[:8])
            after = len(terminal.data)
            mouse(terminal, 0, 145, 20)
            mouse(terminal, 32, 143, 21)
            mouse(terminal, 0, 143, 21, 'm')
            _, lines = graph_frame(terminal, after)
            assert position(lines, first[:8]) == (first_before[0] - 2, first_before[1] + 1)
            assert position(lines, second[:8]) == (second_before[0] - 2, second_before[1] + 1)
            lines = choose(terminal, second, lines)
            after = len(terminal.data)
            os.write(terminal.fd, b'\r')
            terminal.until(b'Live |', after)
            terminal.until(marker(second), after)
            # Raw input is asserted at the selected real PTY, not at a heading.
            target_file = receipts / second / 'received'
            previous = target_file.read_bytes()
            text = '日本'.encode()
            pasted = '貼付'.encode()
            os.write(terminal.fd, text + BEGIN_PASTE + pasted + END_PASTE)
            until_bytes(target_file, previous + text + BEGIN_PASTE + pasted + END_PASTE)
            assert received(receipts / first) == origin_before
            before_mouse = target_file.read_bytes()
            mouse(terminal, 0, 4, 4)
            mouse(terminal, 0, 4, 4, 'm')
            fixture.until(lambda: len(target_file.read_bytes()) > len(before_mouse))
            assert b'\x1b[<' in target_file.read_bytes()[len(before_mouse):]
            assert pane_run(url, cookie, second) == second_run
            assert (receipts / second / 'pid').read_text() == pids[second]
            # The first graph frame after closing a resized window must use the
            # current size. No 3-second graph refresh is allowed to repair it.
            resize(terminal.fd, *RESIZED)
            after_resize = len(terminal.data)
            terminal.until(b'Live |', after_resize)
            after = len(terminal.data)
            os.write(terminal.fd, WINDOW_CLOSE)
            first_graph = terminal.until(b'Agent graph', after)
            graph_end = terminal.until(GRAPH_HELP, first_graph)
            assert terminal.data[first_graph:graph_end].count(b'Agent graph') == 0
            lines = screen(terminal.data[:graph_end], RESIZED)['lines']
            assert '[p] [l] [a]' in lines[0], 'resized graph controls absent'
            assert lines[0].index('[p]') == RESIZED[0] - 18
            after = len(terminal.data)
            mouse(terminal, 0, RESIZED[0] - 18, 0)
            terminal.until(b'Pause or resume', after)
            form_with(terminal, after, b'Current settings')
            press(terminal, b'\x1b', GRAPH_HELP)
            # Same selected run can move from the graph window to ordinary tab.
            after = len(terminal.data)
            os.write(terminal.fd, b'\r')
            terminal.until(b'Live |', after)
            body = terminal.until(marker(second), after)
            terminal.until(b'\x1b[?25h', body)
            send_when_ready(terminal, receipts / second, b'W')
            after = len(terminal.data)
            os.write(terminal.fd, WINDOW_TAB)
            heading = terminal.until(f'input {second[:8]}'.encode(), after)
            terminal.until(marker(second), heading)
            previous = target_file.read_bytes()
            os.write(terminal.fd, b'T')
            until_bytes(target_file, previous + b'T')
            assert pane_run(url, cookie, second) == second_run
            assert (receipts / second / 'pid').read_text() == pids[second]
            assert pane_run(url, cookie, first) == first_run
            leave(terminal, baseline, attrs)
    label = 'trace-only proxy' if os.environ.get('SODA_GRAPH_TRACE') == '1' else 'ordinary entry'
    print(f'ok {label} graph identity, movement, window, input and resized first frame', flush=True)


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix='soda-tui-agent-graph-') as directory:
        root = Path(directory)
        run_case(soda, root / 'default', False)
        run_case(soda, root / 'explicit', True)


if __name__ == '__main__':
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    if len(sys.argv) == 3 and sys.argv[2] == '--isolated':
        subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
        main(binary)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
                        '--kill-child', '--mount-proc', '--propagation', 'private',
                        sys.executable, str(Path(__file__).resolve()), binary, '--isolated'], check=True)
