"""Real local TUI inbox against isolated ordinary binaries and private PTYs."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from smoke_agent_extra_detection import output
from smoke_notification_state import begin_report, browser
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_tab_input import observe_for
from smoke_terminal_tab_navigation import document, received, started
from smoke_terminal_viewer import fixture, login, resize, screen
from smoke_terminal_waiting_notices import ready_tab
from smoke_terminal_zoom import send_when_ready
from smoke_web_preview_registration import pane

OPEN = b'\x02O'
HEADING = b'Notifications ('
READY = b'd defer r/Delete resolve Enter open Esc close'


def drawn(terminal, after, count):
    end = terminal.until(HEADING + str(count).encode() + b')', after)
    return terminal.until(READY, end)


def focus(url, cookie):
    return document(url, cookie)['focus']['pane_id']


def browser_command(child, action, notice):
    child.stdin.write(json.dumps({'action': action, 'id': notice}) + '\n')
    child.stdin.flush()
    reply = json.loads(child.stdout.readline())
    assert reply['ok'], reply
    assert reply['ownWatch'] and reply['ownData'], reply


def stop_browser(child):
    if child.poll() is None:
        child.kill()
    child.wait(timeout=10)


def main(soda, cli, basic):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix='soda-inbox-') as directory, ExitStack() as stack:
        root = Path(directory)
        alpha, beta, receipts = (root / name for name in ('alpha', 'beta', 'receipts'))
        for path in (alpha, beta, receipts):
            path.mkdir(mode=0o700)
        program = root / 'inner'
        program.write_text(INNER)
        program.chmod(0o700)
        env = {'PATH': '/usr/bin:/bin', 'HOME': directory, 'LANG': 'C.UTF-8',
               'TERM': 'xterm-256color', 'XDG_STATE_HOME': directory,
               'SODA_FIXTURE_RECEIPTS': str(receipts)}
        state = root / 'sodashitsu-rust'
        server, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        a, target = pane(stack, url, token, alpha)
        b, other = pane(stack, url, token, beta)
        _, displayed = ready_tab(url, cookie, other['workspace_id'], beta, program)
        for target_id in (target['pane_id'], other['pane_id']):
            edit(url, cookie, {'op': 'rename_pane', 'pane_id': target_id, 'label': 'SAME_PANE'})
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': displayed})
        _, probe = browser(stack, url, cookie)
        output(a, target, 'printf "%s" "$$" > alpha-shell-pid\n')
        fixture.until((alpha / 'alpha-shell-pid').exists)
        original_pid = (alpha / 'alpha-shell-pid').read_text()
        assert original_pid.isdigit()
        begin_report(cli, alpha, a, target, True, False)
        notice = probe('current', target)['notice']['notice_id']
        before = probe('state', {})
        with outer(soda, [], root / 'tui.pid', root, env, dimensions=(90, 24)) as (terminal, attrs):
            os.write(terminal.fd, b'\n')
            start = started(terminal, marker(displayed))
            send_when_ready(terminal, receipts / displayed, b'A')
            offset = len(terminal.data)
            os.write(terminal.fd, OPEN)
            # Both UIs show this help prefix. The negative control must fail on
            # the absent cross-workspace target, not on the renamed heading.
            end = terminal.until(b'd defer r', offset)
            frame = screen(terminal.data[:end], (90, 24))['lines']
            assert any('SAME_PANE' in line and target['workspace_id'][:8] in line for line in frame), frame
            assert any('w ' + target['workspace_id'][:8] in line for line in frame), frame
            assert any('p ' + target['pane_id'][:8] in line for line in frame), frame
            assert any('Notifications (1)' in line for line in frame), frame
            assert focus(url, cookie) == displayed
            end = terminal.until(READY, offset)
            frame = screen(terminal.data[:end], (90, 24))['lines']
            assert any(line.startswith('>') and target['workspace_id'][:8] in line for line in frame), frame
            assert any(line.startswith('t ') for line in frame), frame
            # Actual SGR mouse reports must not change the selection or leak to the active pane.
            os.write(terminal.fd, b'\x1b[<0;5;2M\x1b[<0;5;2m\x1b[<64;5;2M')
            observe_for(terminal, .15)
            frame = screen(terminal.data, (90, 24))['lines']
            assert any(line.startswith('>') and target['workspace_id'][:8] in line for line in frame), frame
            assert any('w ' + target['workspace_id'][:8] in line for line in frame), frame
            assert any(line.startswith('t ') for line in frame), frame
            assert any('p ' + target['pane_id'][:8] in line for line in frame), frame
            assert frame[-1].startswith(READY.decode()), frame
            assert focus(url, cookie) == displayed and probe('state', {}) == before
            assert received(receipts / displayed) == b'A'
            end = len(terminal.data)
            os.write(terminal.fd, b'\r')
            end = terminal.until(f"input {target['pane_id'][:8]}".encode(), end)
            fixture.until(lambda: focus(url, cookie) == target['pane_id'])
            assert pane_run(url, cookie, target['pane_id']) == target['run_id']
            assert probe('state', {}) == before
            terminal.until(b'\x1b[?25h', end)
            result = alpha / 'inbox-input'
            os.write(terminal.fd, b'printf "%s" "$$" > inbox-pid; printf inbox-ok > inbox-input\r')
            fixture.until(result.exists)
            assert result.read_text() == 'inbox-ok'
            assert (alpha / 'inbox-pid').read_text() == original_pid
            assert received(receipts / displayed) == b'A'
            print('ok cross-workspace visible identity, Enter unchanged decision and input on the same run', flush=True)
            if not basic:
                node = os.environ.get('SODA_TEST_NODE', '/usr/bin/node')
                browser_env = {'HOME': directory, 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
                if os.environ.get('PLAYWRIGHT_BROWSERS_PATH'):
                    browser_env['PLAYWRIGHT_BROWSERS_PATH'] = os.environ['PLAYWRIGHT_BROWSERS_PATH']
                child = subprocess.Popen([node, str(Path(__file__).with_name('notification_inbox_browser.mjs'))],
                                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env=browser_env)
                stack.callback(stop_browser, child)
                child.stdin.write(json.dumps({'url': url, 'token': token}) + '\n')
                child.stdin.flush()
                assert json.loads(child.stdout.readline()) == {'ready': True}
                fixture.until(lambda: probe('current', target)['notice'] is None)
                begin_report(cli, alpha, a, target, False, False)
                renewed = probe('current', target)['notice']['notice_id']
                assert renewed != notice
                browser_command(child, 'live', renewed)
                begin_report(cli, beta, b, other, True, False)
                beta_notice = probe('current', other)['notice']['notice_id']
                offset = len(terminal.data)
                os.write(terminal.fd, OPEN)
                end = drawn(terminal, offset, 2)
                frame = screen(terminal.data[:end], (90, 24))['lines']
                rows = [line for line in frame if 'SAME_PANE' in line]
                assert len(rows) == 2 and other['workspace_id'][:8] in rows[0], frame
                assert target['workspace_id'][:8] in rows[1], frame
                assert any('p ' + other['pane_id'][:8] in line for line in frame), frame

                # A six-line terminal has room for only one notification row.
                saved = probe('state', {})
                offset = len(terminal.data)
                resize(terminal.fd, 90, 6)
                end = terminal.until(HEADING + b'2)', offset)
                end = terminal.until(('p ' + other['pane_id'][:8]).encode(), end)
                end = terminal.until(READY, end)
                frame = screen(terminal.data[:end], (90, 6))['lines']
                assert frame[1].startswith('>') and other['workspace_id'][:8] in frame[1], frame
                assert frame[2].startswith('w ') and frame[3].startswith('t '), frame
                assert 'p ' + other['pane_id'][:8] in frame[4] and frame[5].startswith(READY.decode()), frame
                os.write(terminal.fd, b'\x1b[6~')
                end = terminal.until(('p ' + target['pane_id'][:8]).encode(), end)
                end = terminal.until(READY, end)
                frame = screen(terminal.data[:end], (90, 6))['lines']
                assert frame[1].startswith('>') and target['workspace_id'][:8] in frame[1], frame
                assert frame[2].startswith('w ') and frame[3].startswith('t '), frame
                assert 'p ' + target['pane_id'][:8] in frame[4] and frame[5].startswith(READY.decode()), frame
                os.write(terminal.fd, b'\x1b[5~')
                end = terminal.until(('p ' + other['pane_id'][:8]).encode(), end)
                end = terminal.until(READY, end)
                frame = screen(terminal.data[:end], (90, 6))['lines']
                assert frame[1].startswith('>') and other['workspace_id'][:8] in frame[1], frame
                assert frame[2].startswith('w ') and frame[3].startswith('t '), frame
                assert 'p ' + other['pane_id'][:8] in frame[4] and frame[5].startswith(READY.decode()), frame
                os.write(terminal.fd, b'\x1b')
                end = terminal.until(f"input {target['pane_id'][:8]}".encode(), end)
                end = terminal.until(b'\x1b[?25h', end)
                assert probe('state', {}) == saved and received(receipts / displayed) == b'A'
                assert pane_run(url, cookie, target['pane_id']) == target['run_id']
                offset = len(terminal.data)
                resize(terminal.fd, 90, 24)
                end = terminal.until(f"input {target['pane_id'][:8]}".encode(), offset)
                terminal.until(b'\x1b[?25h', end)
                offset = len(terminal.data)
                os.write(terminal.fd, OPEN)
                end = drawn(terminal, offset, 2)
                frame = screen(terminal.data[:end], (90, 24))['lines']
                assert any(line.startswith('>') and other['workspace_id'][:8] in line for line in frame), frame
                os.write(terminal.fd, b'd')
                fixture.until(lambda: any(n['notice_id'] == beta_notice and n['status'] == 'deferred'
                                          for n in probe('state', {})['notices']))
                end = terminal.until(b'> WD', end)
                resize(terminal.fd, 23, 8)
                end = terminal.until(b'Widen or resize', end)
                saved = probe('state', {})
                os.write(terminal.fd, b'r\r\x1b[200~d\x1b[201~')
                time.sleep(.15)
                assert probe('state', {}) == saved
                resize(terminal.fd, 90, 24)
                end = terminal.until(READY, end)
                os.write(terminal.fd, b'\x1b[3~')
                fixture.until(lambda: any(n['notice_id'] == beta_notice and n['status'] == 'resolved'
                                          for n in probe('state', {})['notices']))
                end = terminal.until(HEADING + b'1)', end)
                os.write(terminal.fd, b'\x1b[B')
                end = terminal.until(('p ' + target['pane_id'][:8]).encode(), end)
                os.write(terminal.fd, b'd')
                browser_command(child, 'deferred', renewed)
                browser_command(child, 'resolve', renewed)
                end = terminal.until(HEADING + b'0)', end)
                output(a, target, ':\n')
                fixture.until(lambda: probe('current', target)['notice'] is None)
                begin_report(cli, alpha, a, target, False, False)
                next_notice = probe('current', target)['notice']['notice_id']
                assert next_notice != renewed
                browser_command(child, 'live', next_notice)
                browser_command(child, 'defer', next_notice)
                end = terminal.until(b' WD ', end)
                os.write(terminal.fd, b'\x1b[B')
                end = terminal.until(('p ' + target['pane_id'][:8]).encode(), end)
                os.write(terminal.fd, b'r')
                browser_command(child, 'absent', next_notice)
                end = terminal.until(HEADING + b'0)', end)
                child.stdin.write(json.dumps({'action': 'close'}) + '\n')
                child.stdin.flush()
                child.stdin.close()
                assert child.wait(timeout=10) == 0
                assert pane_run(url, cookie, target['pane_id']) == target['run_id']
                os.write(terminal.fd, b'\x1b')
                restored = terminal.until(f"input {target['pane_id'][:8]}".encode(), end)
                terminal.until(b'\x1b[?25h', restored)
                ready_file = alpha / 'before-reopen-ready'
                for _ in range(8):
                    if ready_file.exists():
                        break
                    os.write(terminal.fd, b'printf ready > before-reopen-ready\r')
                    try:
                        fixture.until(ready_file.exists, timeout=.30)
                    except AssertionError:
                        pass
                assert ready_file.exists(), 'ordinary shell input did not resume after inbox close'
                output(a, target, ':\n')
                fixture.until(lambda: probe('current', target)['notice'] is None)
                begin_report(cli, alpha, a, target, False, False)
                restart_notice = probe('current', target)['notice']['notice_id']
                offset = len(terminal.data)
                os.write(terminal.fd, OPEN)
                try:
                    end = drawn(terminal, offset, 1)
                except AssertionError:
                    print('reopen screen:', screen(terminal.data, (90, 24))['lines'], file=sys.stderr)
                    print('reopen raw tail:', repr(bytes(terminal.data[-4096:])), file=sys.stderr)
                    raise
                output(b, other, ':\n')
                fixture.until(lambda: probe('current', other)['notice'] is None)
                begin_report(cli, beta, b, other, False, False)
                end = drawn(terminal, end, 2)
                frame = screen(terminal.data[:end], (90, 24))['lines']
                assert any('p ' + target['pane_id'][:8] in line for line in frame), frame
                os.write(terminal.fd, b'\x1b[A')
                end = terminal.until(('p ' + other['pane_id'][:8]).encode(), end)
                frame = screen(terminal.data[:end], (90, 24))['lines']
                assert any('p ' + other['pane_id'][:8] in line for line in frame), frame
                output(b, other, ':\n')
                end = terminal.until(HEADING + b'1)', end)
                fixture.until(lambda: probe('current', other)['notice'] is None)
                unchanged = probe('state', {})
                os.write(terminal.fd, b'r\r')
                time.sleep(.15)
                assert focus(url, cookie) == target['pane_id'] and probe('state', {}) == unchanged
                os.write(terminal.fd, b'\x1b[B')
                end = terminal.until(('p ' + target['pane_id'][:8]).encode(), end)
                os.write(terminal.fd, b'd')
                fixture.until(lambda: any(n['notice_id'] == restart_notice and n['status'] == 'deferred'
                                          for n in probe('state', {})['notices']))
                end = terminal.until(b'> WD', end)
                os.write(terminal.fd, b'\x1b')
                terminal.until(f"input {target['pane_id'][:8]}".encode(), end)
                print('ok ordered same-name rows, defer, resize guard, paste fence and Delete', flush=True)
            leave(terminal, start, attrs)
        if not basic:
            edit(url, cookie, {'op': 'focus_pane', 'pane_id': displayed})
            with outer(soda, [], root / 'again.pid', root, env, dimensions=(90, 24)) as (terminal, attrs):
                os.write(terminal.fd, b'\n')
                start = started(terminal, marker(displayed))
                send_when_ready(terminal, receipts / displayed, b'Z')
                ready_at = len(terminal.data)
                os.write(terminal.fd, OPEN)
                end = drawn(terminal, ready_at, 1)
                frame = screen(terminal.data[:end], (90, 24))['lines']
                assert any('> WD' in line for line in frame), frame
                assert any('p ' + target['pane_id'][:8] in line for line in frame), frame
                os.write(terminal.fd, b'\x1b')
                terminal.until(marker(displayed), end)
                leave(terminal, start, attrs)
            saved = probe('state', {})
            fixture.stop_a(server)
            _, new_url, _ = stack.enter_context(fixture.server(state, env, root))
            new_cookie = login(new_url, token)
            restarted_socket, restarted = browser(stack, new_url, new_cookie)
            assert restarted('state', {}) == saved
            status_code, _, new_status = fixture.http(new_url, 'GET', f"/api/v1/panes/{target['pane_id']}/status", cookie=new_cookie)
            assert status_code == 200
            if new_status['status'] != 'running':
                assert fixture.http(new_url, 'POST', f"/api/v1/panes/{target['pane_id']}/start", cookie=new_cookie)[0] == 200
                status_code, _, new_status = fixture.http(new_url, 'GET', f"/api/v1/panes/{target['pane_id']}/status", cookie=new_cookie)
                assert status_code == 200
            new_target = dict(target, run_id=new_status['run_id'])
            assert new_target['run_id'] and new_target['run_id'] != target['run_id']
            assert restarted('current', new_target)['notice'] is None
            stale = restarted_socket.request(900001, 'notification_current', target)
            assert stale.get('error', {}).get('code') in ('notification_changed', 'notification_not_found') and 'result' not in stale, stale
            print('ok TUI restart restored the deferred row; server restart did not revive the old run', flush=True)


if __name__ == '__main__':
    paths = [str(Path(value).resolve(strict=True)) for value in sys.argv[1:3]]
    basic = '--basic' in sys.argv[3:]
    if '--isolated' in sys.argv[3:]:
        subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
        main(*paths, basic)
    else:
        args = ['--basic'] if basic else []
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
                        '--kill-child', '--mount-proc', '--propagation', 'private', sys.executable,
                        str(Path(__file__).resolve()), *paths, *args, '--isolated'], check=True)
