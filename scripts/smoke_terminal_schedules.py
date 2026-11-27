#!/usr/bin/env python3
"""Candidate T4 real TTY schedule smoke. Usage: python3 SCRIPT SODA SODACTL.

Run from repository root; requires current release, not the old T3 baseline.
"""
import os
from pathlib import Path
import sys
import tempfile
import time
from contextlib import ExitStack
from datetime import datetime, timezone

if len(sys.argv) != 3:
    raise SystemExit('usage: smoke SODA SODACTL')
soda = str(Path(sys.argv[1]).resolve(strict=True))
Path(sys.argv[2]).resolve(strict=True)
from smoke_operator_requests import server, login, call
from smoke_terminal_default_launch import outer
from smoke_terminal_tab_navigation import started
from smoke_terminal_viewer import resize


def document(url, cookie):
    return call(url, '/api/v1/schedules', cookie=cookie)[1]


def wait_document(url, cookie, predicate, description):
    deadline = time.monotonic() + 20
    while True:
        doc = document(url, cookie)
        if predicate(doc):
            return doc
        assert time.monotonic() < deadline, (description, doc)
        time.sleep(.05)  # polling backoff; progress is the observed document


def send_and_see(tty, key, visible):
    before = len(tty.data)
    os.write(tty.fd, key)
    return tty.until(visible, before, timeout=15)


def viewer(stack, root, created, suffix):
    env = {'PATH': os.defpath, 'HOME': str(root), 'LANG': 'C.UTF-8',
           'TERM': 'xterm-256color', 'XDG_STATE_HOME': str(root)}
    tty, _ = stack.enter_context(outer(soda, ['--state-dir', str(root / 'state')],
                                       root / (suffix + '.pid'), root, env))
    os.write(tty.fd, b'\n')
    at = started(tty, b'$')
    resize(tty.fd, 132, 40)
    tty.until(('input ' + created['pane_id'][:8]).encode(), at, timeout=15)
    tty.until(b'\x1b[?25h', at, timeout=15)
    return tty


def schedules(tty):
    send_and_see(tty, b'\x02S', b'n new')


def timestamp(ms):
    value = datetime.fromtimestamp(ms // 1000, timezone.utc).strftime("%Y-%m-%dT%H:%M:%S")
    fraction = f"{ms % 1000:03d}".rstrip("0")
    return value + ("." + fraction if fraction else "") + "Z"


def history(tty, run, label, body, output):
    run_id = run["id"]
    at = send_and_see(tty, b' ', b'History')
    # All of these must occur in the newly rendered history, not in old terminal output.
    for marker in (label.encode(), run_id.encode(),
                   ("Finished: " + timestamp(run["state"]["at_ms"])).encode(),
                   ("Started: " + timestamp(run["started_ms"])).encode(),
                   body[0].encode(),
                   body[1].encode(), output[0].encode(), output[1].encode()):
        tty.until(marker, at, timeout=15)


def main():
    with tempfile.TemporaryDirectory(prefix='soda-schedule-t4-') as directory:
        root = Path(directory)
        body = ("printf 'T4_RESULT_%s\\n' ONE", "printf 'T4_RESULT_%s\\n' TWO")
        command = '\n'.join(body)
        label = 'T4_ORIGINAL'
        with server(root) as (url, token):
            cookie = login(url, token)
            created = call(url, '/api/v1/workspaces',
                           {'cwd': str(root), 'shell': '/bin/sh'},
                           cookie=cookie, expected=201)[1]
            with ExitStack() as stack:
                tty = viewer(stack, root, created, 'first')
                schedules(tty)
                send_and_see(tty, b'n', b'> Name:')
                send_and_see(tty, label.encode(), label.encode())
                # Each new active field is observed before the next input.
                for field in (b'> Action:', b'> Trigger:', b'> At:',
                              b'> Every minutes:', b'> Timeout seconds:',
                              b'> Target:', b'> Body:'):
                    send_and_see(tty, b'\t', field)
                send_and_see(tty, b'\x1b[200~' + command.encode() + b'\x1b[201~',
                             body[1].encode())
                tty.until(b'Target: \x1b[', 0, timeout=15)
                send_and_see(tty, b'\x13', b'n new')
                doc = wait_document(url, cookie, lambda d: len(d['jobs']) == 1, 'create')
                job = doc['jobs'][0]
                assert job['draft']['label'] == label and job['draft']['action']['command'] == command
                assert job['draft']['action']['workspace_id'] == created['workspace_id']
                send_and_see(tty, b'x', b'History')
                doc = wait_document(url, cookie, lambda d: len(d['runs']) == 1 and
                                    d['runs'][0]['state']['phase'] == 'finished', 'run')
                run = doc['runs'][0]
                assert run['state']['kind'] == 'succeeded', run
                run_id = run['id']
                assert all(s in run['state']['output'] for s in ('T4_RESULT_ONE', 'T4_RESULT_TWO'))
                at = len(tty.data)
                # A fresh refresh while history is visible ensures the completed row arrived.
                tty.until(run_id.encode(), 0, timeout=15)
                send_and_see(tty, b'\x1b', b'n new')
                send_and_see(tty, b'\r', b'> Name:')
                send_and_see(tty, b'_EDITED', b'T4_ORIGINAL_EDITED')
                send_and_see(tty, b'\x13', b'T4_ORIGINAL_EDITED')
                wait_document(url, cookie, lambda d: d['jobs'][0]['draft']['label'] ==
                              'T4_ORIGINAL_EDITED', 'edit')
                send_and_see(tty, b'\x1b[3~', b'Press Delete again')
                send_and_see(tty, b'\x1b[3~', b'n new')
                wait_document(url, cookie, lambda d: not d['jobs'], 'delete')
                history(tty, run, label, body, ('T4_RESULT_ONE', 'T4_RESULT_TWO'))
                send_and_see(tty, b'\x1b', b'n new')
                at = send_and_see(tty, b'\x1b', b'input ' + created['pane_id'][:8].encode())
                tty.until(b'\x1b[?25h', at, timeout=15)
                # Output marker is split across shell source so echoed input cannot satisfy it.
                send_and_see(tty, b"printf 'T4_SHELL_%s\\n' RESTORED\r", b'T4_SHELL_RESTORED')
        # server context sends TERM and waits for clean normal shutdown.
        with server(root) as (url, _):
            cookie = login(url, token)
            doc = wait_document(url, cookie, lambda d: not d['jobs'] and len(d['runs']) == 1,
                                'restart')
            restored = doc['runs'][0]
            assert restored['id'] == run_id and restored['draft'] == run['draft']
            assert restored['state'] == run['state']
            # Session persistence may restore the pane; obtain the current workspace if needed.
            state = call(url, '/api/v1/state', cookie=cookie)[1]['snapshot']
            workspaces = state['workspaces']
            assert workspaces, 'restored workspace required for TUI history'
            # TUI uses its own persisted session and selects the restored pane.
            with ExitStack() as stack:
                tty = viewer(stack, root, created, 'restart')
                schedules(tty)
                history(tty, run, label, body, ('T4_RESULT_ONE', 'T4_RESULT_TWO'))
        print('ok TUI shell schedule: create/paste/run/id/edit/delete/restart/history/shell', run_id)


if __name__ == '__main__':
    main()
