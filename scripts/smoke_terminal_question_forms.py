"""Exercise the shared six-kind question through real CLI and normal TUI PTYs."""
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
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_tab_navigation import received, started
from smoke_terminal_viewer import fixture, login, resize
from smoke_terminal_zoom import send_when_ready
from smoke_web_preview_registration import pane
from smoke_terminal_questions import redraw, wait_for_pending
from smoke_terminal_tab_management import tapped_outer


def main(soda, cli):
    fixture.binary = soda
    shared = json.loads((Path(__file__).resolve().parent.parent / 'fixtures/questions/text-form.json').read_text())
    with tempfile.TemporaryDirectory(prefix='soda-text-forms-') as directory, ExitStack() as stack:
        root = Path(directory)
        project = root / 'project'
        receipts = root / 'receipts'
        project.mkdir()
        receipts.mkdir()
        program = root / 'inner'
        program.write_text(INNER)
        program.chmod(0o700)
        env = {'PATH': '/usr/bin:/bin', 'HOME': directory, 'LANG': 'C.UTF-8', 'TERM': 'xterm-256color',
               'XDG_STATE_HOME': directory, 'SODA_FIXTURE_RECEIPTS': str(receipts)}
        _, url, token = stack.enter_context(fixture.server(root / 'sodashitsu-rust', env, root))
        cookie = login(url, token)
        supervisor = with_socket(url, cookie)
        stack.callback(supervisor.close)
        assert supervisor.request(100, 'question_subscribe_text')['result']['questions'] == []
        author, origin = pane(stack, url, token, project)
        destination = edit(url, cookie, {'op': 'add_tab', 'workspace_id': origin['workspace_id'],
                                          'cwd': str(project), 'shell': str(program)})
        displayed = destination['pane_id']
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': displayed})
        record = receipts / displayed
        sequence = 0

        def submit(form):
            nonlocal sequence
            sequence += 1
            name = f'form-{sequence}'
            (project / f'{name}.json').write_text(json.dumps(form, ensure_ascii=False))
            result, status = project / f'{name}.result', project / f'{name}.status'
            command = shlex.join([cli, 'ask', '--timeout', '20000'])
            output(author, origin, f"{command} < {name}.json > {name}.tmp; "
                   f"printf '%s\\n' $? > {name}.status; mv {name}.tmp {name}.result\n")
            def finish(expected):
                fixture.until(result.exists)
                fixture.until(status.exists)
                assert status.read_text().strip() == '0', status.read_text()
                actual = json.loads(result.read_text())
                assert actual == expected, f"actual={actual!r} expected={expected!r}"
            return finish, result

        with tapped_outer(soda, ['--state-dir', str(root / 'sodashitsu-rust')], root / 'viewer.pid', root, env, origin=url) as (terminal, attrs):
            os.write(terminal.fd, b'\n')
            start = started(terminal, marker(displayed))
            end = start
            send_when_ready(terminal, record, b'A')
            resize(terminal.fd, 120, 50)
            # An accepted input must finish before the question can own input.
            gate = terminal.git_tap.hold_input_reply()
            os.write(terminal.fd, b'Z')
            assert gate.held.wait(8), 'pane input reply was not intercepted'
            fixture.until(lambda: received(record) == b'AZ')
            finish, result = submit(shared['form'])
            assert not result.exists()
            row = wait_for_pending(supervisor, 'Six kinds', 101)
            assert row['origin']['run_id'] == origin['run_id']
            gate.release.set()
            end = redraw(terminal, end, b'Six kinds')
            fixture.until(lambda: any(c.get('method') == 'question_read' and
                                      c.get('params', {}).get('id') == row['id']
                                      for c in terminal.git_tap.commands))
            print('six-kind identity:', json.dumps({'question_id': row['id'],
                  'run_id': row['origin']['run_id']}, sort_keys=True), flush=True)

            # Each edit is followed by a visible repaint before the next decision.
            def key(data):
                nonlocal end
                os.write(terminal.fd, data)
                end = redraw(terminal, end, b'Six kinds')

            # Mode: select Other and enter its value.  This reveals Text.
            key(b'\x1b[B'); key(b'\x1b[B'); key(b' '); key(b'\t')
            key(b' custom ')
            key(b'\t')  # mode comment
            key(b'\t')  # targets
            key(b'\x1b[B'); key(b'\x1b[B'); key(b' '); key(b'\t')
            key(b' extra '); key(b'\t'); key(b' comment ')
            key(b'\t')  # conditional text, default hello
            key(b'\t')  # edit
            # Replace initial text using Home and delete/backspace at its UTF-8 cursor.
            key(b'\x1b[H'); key(b'\x1b[3~' * len('before\n'))
            key(b'changed  \n')
            key(b'\t')  # edit comment
            key(b'\t')  # rank
            key(b'\x1b[1;5B')  # reorder the default
            key(b'\t')  # rank comment
            key(b'\t')  # table
            key(b'\x1b[C')  # change first row
            key(b'\t')  # table comment
            key(b'\t')  # note
            key(b' note ')
            assert not result.exists()
            os.write(terminal.fd, b'\x13')
            expected = json.loads(json.dumps(shared['outcome']))
            expected['answers']['rank'] = ['a', 'b']
            expected['answers']['table']['r1'] = 'a'
            finish(expected)
            end = redraw(terminal, end, marker(displayed))
            send_when_ready(terminal, record, b'B')
            assert received(record) == b'AZB', 'form input leaked into pane'

            # Hide and restore a draft, then hide it again before submitting.  The
            # unchanged edit must not appear in edited; submit by its focused row.
            form = {'title': 'HIDE_RETURN', 'questions': [
                {'id': 'mode', 'type': 'single', 'label': 'Mode', 'required': True,
                 'default': 'a', 'options': [{'value': 'a', 'label': 'A'}, {'value': 'b', 'label': 'B'}]},
                {'id': 'conditional', 'type': 'text', 'label': 'Conditional', 'required': True,
                 'show_if': {'mode': 'a'}},
                {'id': 'unchanged', 'type': 'edit', 'label': 'Unchanged', 'required': True, 'text': 'original'},
            ]}
            finish, result = submit(form)
            end = redraw(terminal, end, b'HIDE_RETURN')
            def move(data):
                nonlocal end
                os.write(terminal.fd, data)
                end = redraw(terminal, end, b'HIDE_RETURN')
            move(b'\t'); move(b'retained'); move(b'\r'); move(b'line')
            move(b'\x1b[Z'); move(b'\x1b[B'); move(b' ')
            move(b'\x1b[A'); move(b' ')
            end = terminal.until(b'retained', end)
            end = terminal.until(b'line', end)
            move(b'\x1b[B'); move(b' ')
            move(b'\t'); move(b'\t')  # unchanged edit, then submit
            os.write(terminal.fd, b'\r')
            finish({'status': 'answered', 'answers': {'mode': 'b', 'unchanged': 'original'}})
            end = redraw(terminal, end, marker(displayed))
            send_when_ready(terminal, record, b'D')
            assert received(record) == b'AZBD'

            # Required correction, wide Unicode paste, twelve questions and resize.
            form = {'title': 'TWELVE_FIELDS', 'questions': [
                {'id': f'q{i}', 'label': f'Field {i}', 'type': 'text',
                 'required': i == 0, **({'default': f'value{i}'} if i else {})}
                for i in range(12)]}
            finish, result = submit(form)
            end = redraw(terminal, end, b'TWELVE_FIELDS')
            os.write(terminal.fd, b'\x13')
            end = redraw(terminal, end, b'Required field missing')
            assert not result.exists()
            os.write(terminal.fd, b'\x1b[200~' + b'x' * 2050 + b'\x1b[201~')
            end = redraw(terminal, end, b'Text exceeds')
            resize(terminal.fd, 30, 6)
            payload = '日本語e\u0301' * 160
            os.write(terminal.fd, b'\x1b[200~' + payload.encode() + b'\x1b[201~')
            end = redraw(terminal, end, b'Question')
            # Traverse all 12 fields in the narrow terminal; the final edit
            # proves that scrolling followed the logical focus.
            for _ in range(11):
                os.write(terminal.fd, b'\t')
                end = redraw(terminal, end, b'Question')
            end = terminal.until(b'Field 11', end)
            os.write(terminal.fd, b'!')
            end = redraw(terminal, end, b'Question')
            resize(terminal.fd, 120, 50)
            end = redraw(terminal, end, b'TWELVE_FIELDS')
            os.write(terminal.fd, b'\x13')
            finish({'status': 'answered', 'answers': {'q0': payload, **{
                f'q{i}': f'value{i}' + ('!' if i == 11 else '') for i in range(1, 12)}}})
            end = redraw(terminal, end, marker(displayed))
            send_when_ready(terminal, record, b'C')
            assert received(record) == b'AZBDC', 'paste escaped the question overlay'
            resize(terminal.fd, 48, 12)
            leave(terminal, start, attrs)
    print('ok six-kind shared fixture over real CLI and TUI PTYs', flush=True)


if __name__ == '__main__':
    binaries = [str(Path(value).resolve(strict=True)) for value in sys.argv[1:3]]
    if len(sys.argv) == 4 and sys.argv[3] == '--isolated':
        subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
        main(*binaries)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', sys.executable,
                        str(Path(__file__).resolve()), *binaries, '--isolated'], check=True)
