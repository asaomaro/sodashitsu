"""Move a selected notification's real pane from a second ordinary TUI."""
from contextlib import ExitStack
import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import threading
import time

from smoke_agent_extra_detection import output
from smoke_notification_state import begin_report, browser
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer
from smoke_terminal_notification_inbox import OPEN, READY, drawn
from smoke_terminal_pane_management import status
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_pane_transfer import choose, locate
from smoke_terminal_tab_management import frame, snapshot
from smoke_terminal_tab_input import observe_for
from smoke_terminal_tab_navigation import received, started
from smoke_terminal_viewer import fixture, login, screen
from smoke_terminal_waiting_notices import ready_tab
from smoke_terminal_workspace_management import one_outer_read
from smoke_terminal_zoom import send_when_ready
from smoke_web_preview_registration import pane


def start_drain(stack, terminal, label):
    stop = threading.Event()
    errors = []

    def run():
        try:
            while not stop.is_set():
                if select.select([terminal.fd], [], [], .05)[0]:
                    terminal.receive(.5, label)
        except BaseException as error:
            errors.append(error)

    thread = threading.Thread(target=run, daemon=True)
    thread.start()

    def finish():
        stop.set()
        thread.join(timeout=2)
        if thread.is_alive():
            raise RuntimeError(f'{label!r} drain did not stop')
        if errors:
            raise RuntimeError(f'{label!r} drain failed') from errors[0]

    stack.callback(finish)
    return finish


def main(soda, cli):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix='soda-inbox-membership-') as directory, ExitStack() as stack:
        root = Path(directory)
        alpha, beta, receipts, log = (root / name for name in ('alpha', 'beta', 'receipts', 'log'))
        for path in (alpha, beta, receipts, log):
            path.mkdir(mode=0o700)
        program = root / 'inner'
        program.write_text(INNER)
        program.chmod(0o700)
        state = root / 'sodashitsu-rust'
        env = {'PATH': '/usr/bin:/bin', 'HOME': directory, 'LANG': 'C.UTF-8',
               'TERM': 'xterm-256color', 'XDG_STATE_HOME': directory,
               'SODA_FIXTURE_RECEIPTS': str(receipts)}
        _, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        author, target = pane(stack, url, token, alpha)
        _, other = pane(stack, url, token, beta)
        _, displayed = ready_tab(url, cookie, other['workspace_id'], beta, program)
        _, probe = browser(stack, url, cookie)
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': target['pane_id']})
        second, second_attrs = stack.enter_context(outer(
            soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env, dimensions=(132, 43)))
        os.write(second.fd, b'\n')
        second_start = started(second, f"input {target['pane_id'][:8]}".encode())
        # Prove the second client's input fence has opened before creating the
        # notice; later shell input would itself retire the selected notice.
        second.until(b'\x1b[?25h', second_start)
        for _ in range(20):
            if (alpha / 'membership-ready').exists():
                break
            os.write(second.fd, b'printf ready > membership-ready\r')
            time.sleep(.1)
        fixture.until((alpha / 'membership-ready').exists)
        # Both live outer terminals must be read while they are displayed.
        # Otherwise a redraw can fill the idle PTY and hit the TUI write deadline.
        finish_second_drain = start_drain(stack, second, b'second terminal redraw')
        begin_report(cli, alpha, author, target, True, False)
        old_workspace, old_tab = locate(snapshot(url, cookie), target['pane_id'])
        original_status = status(url, cookie, target['pane_id'])
        assert original_status['run_id'] == target['run_id'] and original_status['pid']
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': displayed})
        with outer(soda, [], root / 'inbox.pid', root, env, dimensions=(90, 24)) as (first, first_attrs), ExitStack() as first_drains:
            os.write(first.fd, b'\n')
            first_start = started(first, marker(displayed))
            send_when_ready(first, receipts / displayed, b'A')
            os.write(first.fd, OPEN)
            end = drawn(first, first_start, 1)
            assert any('t ' + old_tab['id'][:8] in line for line in screen(first.data[:end], (90, 24))['lines'])
            before = probe('state', {})

            # The second TUI performs the actual product move, not a state edit.
            finish_second_drain()
            finish_first_drain = start_drain(first_drains, first, b'first terminal redraw')
            try:
                choose(second, root, log, old_workspace['id'])
            except AssertionError:
                print('second raw tail:', repr(bytes(second.data[-4096:])), file=sys.stderr)
                raise
            offset = len(second.data)
            one_outer_read(second, b'y', root, log, 'apply')
            fixture.until(lambda: locate(snapshot(url, cookie), target['pane_id'])[1]['id'] != old_tab['id'])
            new_workspace, new_tab = locate(snapshot(url, cookie), target['pane_id'])
            assert new_workspace['id'] == old_workspace['id']
            current_status = status(url, cookie, target['pane_id'])
            assert (current_status['run_id'], current_status['pid']) == (original_status['run_id'], original_status['pid'])
            frame(second, 'input ' + target['pane_id'][:8], log, 'moved', after=offset)
            leave(second, second_start, second_attrs)
            finish_first_drain()

            # Wait for the updated row; its old selection must have been cleared.
            deadline = time.monotonic() + 8
            while True:
                view = screen(first.data, (90, 24))['lines']
                rows = [line for line in view[1:-4]
                        if old_workspace['id'][:8] in line and target['pane_id'][:8] in line]
                if (view[0].startswith('Notifications (1)') and len(rows) == 1
                        and not rows[0].startswith('>')
                        and 'd defer r/Delete resolve Enter open Esc close' in view[-1]
                        and not any(line.startswith('t ' + old_tab['id'][:8]) for line in view[-4:-1])):
                    break
                remaining = deadline - time.monotonic()
                assert remaining > 0, f'updated inbox selection was not cleared: {view!r}'
                if select.select([first.fd], [], [], min(remaining, .1))[0]:
                    first.receive(remaining, b'updated inbox')
            end = len(first.data)
            os.write(first.fd, b'r\r')
            observe_for(first, .15)
            assert probe('state', {}) == before and received(receipts / displayed) == b'A'
            assert screen(first.data, (90, 24))['lines'][0].startswith('Notifications (1)')
            os.write(first.fd, b'\x1b[B')
            end = first.until(('t ' + new_tab['id'][:8]).encode(), end)
            end = first.until(READY, end)
            current = screen(first.data[:end], (90, 24))['lines']
            assert any('p ' + target['pane_id'][:8] in line for line in current), current
            os.write(first.fd, b'\r')
            end = first.until(f"input {target['pane_id'][:8]}".encode(), end)
            first.until(b'\x1b[?25h', end)
            result = alpha / 'membership-input'
            os.write(first.fd, b'printf same-run > membership-input\r')
            fixture.until(result.exists)
            assert result.read_text() == 'same-run'
            assert status(url, cookie, target['pane_id'])['pid'] == original_status['pid']
            assert received(receipts / displayed) == b'A' and probe('state', {}) == before
            leave(first, first_start, first_attrs)
        print('ok moved selected pane changed tab, invalidated old selection, and reopened same run', flush=True)


if __name__ == '__main__':
    paths = [str(Path(value).resolve(strict=True)) for value in sys.argv[1:3]]
    if '--isolated' in sys.argv[3:]:
        subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
        main(*paths)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
                        '--kill-child', '--mount-proc', '--propagation', 'private', sys.executable,
                        str(Path(__file__).resolve()), *paths, '--isolated'], check=True)
