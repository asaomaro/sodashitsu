"""Real local TUI question ownership: stale decisions and lost reply are not replayed."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile

from smoke_agent_extra_detection import output, with_socket
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave
from smoke_terminal_input import restored
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_questions import redraw
from smoke_terminal_tab_management import tapped_outer
from smoke_terminal_workspace_management import one_outer_read
from smoke_terminal_tab_navigation import received, started, wait_tty_input_drained
from smoke_terminal_viewer import FrameGate, fixture, login, suspended_output
from smoke_terminal_zoom import send_when_ready
from smoke_web_preview_registration import pane


class ReplyGate(FrameGate):
    def __init__(self, commands, method='question_respond', cut=True):
        super().__init__(cut, False)
        self.method = method
        self.commands, self.first = commands, len(commands)

    def takes(self, packet):
        return any(request.get('method') == self.method and request.get('id') == packet.get('id')
                   for request in self.commands[self.first:])


def main(soda, cli):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix='soda-question-ownership-') as directory, ExitStack() as stack:
        root = Path(directory)
        project, receipts = root / 'project', root / 'receipts'
        project.mkdir(); receipts.mkdir()
        program = root / 'inner'
        program.write_text(INNER); program.chmod(0o700)
        state = root / 'state'
        env = {'PATH': '/usr/bin:/bin', 'HOME': directory, 'LANG': 'C.UTF-8', 'TERM': 'xterm-256color',
               'XDG_STATE_HOME': directory, 'SODA_FIXTURE_RECEIPTS': str(receipts)}
        _, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        author, origin = pane(stack, url, token, project)
        destination = edit(url, cookie, {'op': 'add_tab', 'workspace_id': origin['workspace_id'],
                                          'cwd': str(project), 'shell': str(program)})
        displayed = destination['pane_id']
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': displayed})
        record = receipts / displayed
        seq = 0

        def submit(title):
            nonlocal seq
            seq += 1
            name = f'owner-{seq}'
            form = {'title': title, 'questions': [{'id': 'text', 'label': 'Text', 'type': 'text', 'required': True}]}
            (project / f'{name}.json').write_text(json.dumps(form))
            result, status = project / f'{name}.result', project / f'{name}.status'
            command = shlex.join([cli, 'ask', '--timeout', '12000'])
            output(author, origin, f"{command} < {name}.json > {name}.tmp; "
                   f"printf '%s\\n' $? > {name}.status; mv {name}.tmp {name}.result\n")
            def finish(expected):
                fixture.until(result.exists)
                fixture.until(status.exists)
                assert status.read_text().strip() == '0'
                assert json.loads(result.read_text()) == expected
            return finish, result

        with tapped_outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env, origin=url) as (tty, attrs):
            os.write(tty.fd, b'\n')
            start = started(tty, marker(displayed))
            end = start
            send_when_ready(tty, record, b'A')
            # Intercept the actual read response before TUI can paint it.
            tap = tty.git_tap
            gate = ReplyGate(tap.commands, 'question_read', cut=False)
            tap.gate = gate
            finish, result = submit('SAME_READ')
            assert gate.held.wait(8), 'question read was not intercepted'
            with suspended_output(root / 'viewer.pid'):
                gate.release.set()
                assert gate.sent.wait(8)
                os.write(tty.fd, b'EARLY\x13')
            end = redraw(tty, end, b'SAME_READ')
            assert not result.exists()
            # Queue one read while the actual viewer process is stopped.
            log = root / 'one-read'
            log.mkdir()
            one_outer_read(tty, b'hello\x13', root, log, 'edit-decision')
            end = redraw(tty, end, b'hello')
            assert not result.exists()
            # A local edit during repaint is retained, while its co-read decision
            # remains fenced until the new draft has been drawn.
            with suspended_output(root / 'viewer.pid') as slave:
                os.write(tty.fd, b'!')
                wait_tty_input_drained(slave)
                os.write(tty.fd, b'tail\x13')
            end = redraw(tty, end, b'hello!tail')
            assert not result.exists()
            os.write(tty.fd, b'\x13')
            finish({'status': 'answered', 'answers': {'text': 'hello!tail'}})
            end = redraw(tty, end, marker(displayed))
            send_when_ready(tty, record, b'B')
            assert received(record) == b'AB'

            finish, result = submit('LOST_REPLY')
            end = redraw(tty, end, b'LOST_REPLY')
            os.write(tty.fd, b'unique')
            end = redraw(tty, end, b'unique')
            tap = tty.git_tap
            gate = ReplyGate(tap.commands)
            assert tap.gate is None
            tap.gate = gate
            os.write(tty.fd, b'\x13')
            assert gate.held.wait(8), 'question answer response was not intercepted'
            finish({'status': 'answered', 'answers': {'text': 'unique'}})
            gate.release.set()  # cut the actual management connection after server acceptance
            # A bounded inspection of the observed physical requests proves no automatic replay.
            # Reconnection is driven by the real TUI, not a synthetic WS client.
            try:
                end = tty.until(b'question response outcome unknown', end, timeout=20)
            except AssertionError:
                print('PTY tail:', repr(bytes(tty.data[-4000:])), flush=True)
                print('management commands:', repr(tap.commands[gate.first:]), flush=True)
                raise
            assert len([c for c in tap.commands[gate.first:] if c.get('method') == 'question_respond']) == 1
            restored(tty, start, attrs, 1, owned=True)

        # A fresh normal attachment may retrieve subsequent questions; the
        # previously accepted response must not be sent again.
        (root / 'second').mkdir()
        with tapped_outer(soda, ['--state-dir', str(state)], root / 'viewer2.pid', root / 'second', env, origin=url) as (tty, attrs):
            os.write(tty.fd, b'\n')
            start = started(tty, marker(displayed))
            send_when_ready(tty, record, b'C')
            finish, result = submit('AFTER_UNKNOWN')
            end = redraw(tty, start, b'AFTER_UNKNOWN')
            os.write(tty.fd, b'next')
            end = redraw(tty, end, b'next')
            os.write(tty.fd, b'\x13')
            finish({'status': 'answered', 'answers': {'text': 'next'}})
            assert received(record) == b'ABC'
            leave(tty, start, attrs)
    print('ok same-read decision fence and lost response with no replay', flush=True)


if __name__ == '__main__':
    binaries = [str(Path(value).resolve(strict=True)) for value in sys.argv[1:3]]
    if len(sys.argv) == 4 and sys.argv[3] == '--isolated':
        subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
        main(*binaries)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', sys.executable,
                        str(Path(__file__).resolve()), *binaries, '--isolated'], check=True)
