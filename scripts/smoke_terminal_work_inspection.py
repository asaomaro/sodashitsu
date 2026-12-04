#!/usr/bin/env python3
"""Normal local TUI and CLI inspection against a private real server and PTYs."""
from pathlib import Path
import sys
from contextlib import contextmanager, ExitStack
from types import SimpleNamespace
import hashlib
import json
import os
import socket
import select
import subprocess
import tempfile
import time
import termios

from smoke_terminal_workspace_management import (setup, fixture, login, create_pane,
    snapshot, tapped_outer, outer, launch, send, frame, normal, fence, leave,
    one_outer_read)
from smoke_terminal_tab_management import pane_run, receipt_for
from smoke_terminal_agent_fork import displayed_on
from smoke_terminal_viewer import resize, screen as parse_screen
from smoke_operator_requests import call as http_call, setup_screen


SKILL = '---\nname: example\ndescription: private reference\n---\n本文日本語\tREFERENCE_BODY\n'
RESOURCE = '資料日本語\tRESOURCE_BODY ' + '0123456789' * 30 + ' HORIZONTAL_TAIL\n' + ''.join('line %03d long Japanese 日本語\n' % i for i in range(100))
CLAUDE = '---\nname: claude-example\ndescription: private Claude reference\n---\nCLAUDE_BODY\n'

@contextmanager
def session(root, log, explicit=True):
    state, env, program = setup(root, log, explicit)
    env.update(CODEX_HOME=str(root / 'codex'), CLAUDE_CONFIG_DIR=str(root / 'claude'),
               XDG_CONFIG_HOME=str(root / 'config'), XDG_DATA_HOME=str(root / 'data'),
               XDG_CACHE_HOME=str(root / 'cache'))
    project = root / 'project'
    skill = project / '.agents/skills/example'
    skill.mkdir(parents=True)
    (project / '.git').mkdir()
    (project / 'AGENTS.md').write_text('PRIVATE_RULE_BODY\n')
    (skill / 'SKILL.md').write_text(SKILL)
    (skill / 'resource.txt').write_text(RESOURCE)
    invalid = project / '.agents/skills/invalid'
    invalid.mkdir()
    (invalid / 'SKILL.md').write_text('---\nname: 123\ndescription: data\n---\n')
    marker = root / 'candidate-executed'
    (skill / 'candidate.sh').write_text('#!/bin/sh\ntouch ' + str(marker) + '\n')
    (skill / 'candidate.sh').chmod(0o700)
    user = root / '.agents/skills/example'
    user.mkdir(parents=True)
    (user / 'SKILL.md').write_text('---\nname: example\ndescription: private user duplicate\n---\nUSER_BODY\n')
    codex = root / 'codex'
    codex.mkdir()
    (codex / 'AGENTS.md').write_text('PRIVATE_ENGINE_RULE\n')
    claude = root / 'claude/skills/claude-example'
    claude.mkdir(parents=True)
    (claude / 'SKILL.md').write_text(CLAUDE)
    def sources():
        out = {}
        for base in (project, root / '.agents', codex, root / 'claude'):
            for p in (base, *sorted(base.rglob('*'))):
                assert not p.is_symlink()
                out[str(p)] = (p.stat().st_mode & 0o7777, p.read_bytes() if p.is_file() else None)
        return out
    original = sources()
    fixture.binary = str(soda)
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, root, program)
        [workspace] = snapshot(url, cookie)['workspaces']
        wid = workspace['id']
        cli_env = {**env, 'SODA_SESSION': cookie.split('=', 1)[1]}
        def call(args):
            result = subprocess.run([str(cli), 'workspace', *args, '--url', url], cwd=root,
                                    env=cli_env, stdin=subprocess.DEVNULL, capture_output=True, timeout=20)
            assert result.returncode == 0 and not result.stderr, (args, result.returncode, result.stderr)
            return json.loads(result.stdout.decode('utf-8'))
        set_result = call(['project', 'set', '--workspace', wid, '--path', str(project)])
        assert set_result['project_dir'] == str(project)
        get_result = call(['project', 'get', '--workspace', wid])
        assert get_result['workspace_id'] == wid and get_result['project_dir'] == str(project)
        viewer = (tapped_outer(str(soda), ['--state-dir', str(state)], root / 'viewer.pid', root, env, origin=url)
                  if explicit else outer(str(soda), [], root / 'viewer.pid', root, env))
        with viewer as (tty, attrs):
            if explicit:
                tty.git_tap.capture_local_session = True
            try:
                start, receipt = launch(tty, pane, root, log, explicit)
                def key(data, text, name):
                    offset = len(tty.data)
                    send(tty, data, log)
                    return frame(tty, text, log, name, after=offset)
                yield SimpleNamespace(root=root, log=log, env=env, state=state, project=project,
                    skill=skill, marker=marker, sources=sources, original=original, url=url,
                    cookie=cookie, workspace=wid, pane=pane, run=run, tty=tty, attrs=attrs,
                    start=start, receipt=receipt, call=call, key=key, explicit=explicit)
            finally:
                (log / 'outer.bin').write_bytes(tty.data)


def assert_sources(s):
    assert s.sources() == s.original and not s.marker.exists()


def open_kind(s):
    screen = s.key(b'\x02i', 'Codex', 'kind-choice')
    assert str(s.project) in '\n'.join(screen['lines'])
    return screen


def codex_list(s):
    return s.key(b'\r', 'example', 'codex-list')


def choose_skill(s):
    # Filtering avoids assuming where rules and skills fall in the list.
    s.key(b'/', 'Filter', 'filter-open')
    s.key(b'\x7f' * len('example') + b'example', 'example', 'filter-text')
    return s.key(b'\r', 'example', 'filter-applied')


def restore(s, name, after_ready=None):
    offset = len(s.tty.data)
    before_ack = len(s.tty.git_tap.commands) if s.explicit else None
    send(s.tty, b'\x1b', s.log)
    normal(s.tty, s.pane, s.log, name + '-normal', after=offset)
    if s.explicit:
        fixture.until(lambda: any(row.get('method') == 'pane_ack' and
            row.get('params', {}).get('run_id') == s.run
            for row in s.tty.git_tap.commands[before_ack:]), timeout=10)
    fence(s.tty, s.receipt, s.log, name + '-ready')
    before = s.receipt.read_bytes()
    send(s.tty, b'FRESH_AFTER_REFERENCE', s.log)
    fixture.until(lambda: b'FRESH_AFTER_REFERENCE' in s.receipt.read_bytes()[len(before):], timeout=5)
    if after_ready is not None:
        after_ready()
    assert_sources(s)
    leave(s.tty, s.start, s.attrs)


def basic(s):
    # Same ordinary session and source are also observed by real CLI.
    c = s.call(['reference', 'list', '--workspace', s.workspace, '--kind', 'codex'])
    assert c['phase'] == 'observed'
    cat = c['result']
    assert cat['partial'] is True and any(d['code'] == 'invalid_metadata' for d in cat['diagnostics'])
    example = next(x for x in cat['skills'] if x['name'] == 'example' and x['source']['role'] == 'project')
    r = s.call(['reference', 'read', '--catalogue-id', cat['catalogue_id'], '--item-id', example['id']])
    assert r['result']['text'] == SKILL and r['result']['version'] == hashlib.sha256(SKILL.encode()).hexdigest()
    open_kind(s)
    listed = codex_list(s)
    lines = '\n'.join(listed['lines'])
    assert 'example' in lines and 'project' in lines.lower()
    assert 'partial=true' in lines and 'InvalidMetadata' in lines
    choose_skill(s)
    s.key(b'\r', 'REFERENCE_BODY', 'skill-body')
    s.key(b'\x1b', 'example', 'body-back-list')
    s.key(b'p', 'Path', 'resource-prompt')
    s.key(b'resource.txt', 'resource.txt', 'resource-path')
    s.key(b'\r', 'RESOURCE_BODY', 'resource-body')
    scroll_resource(s)
    s.key(b'\x1b', 'example', 'resource-back-list')
    if s.explicit:
        narrow_confirm(s)
    s.key(b't', 'Claude', 'kind-again')
    s.key(b'\x1b[B', 'Claude', 'select-claude')
    s.key(b'\r', 'claude-example', 'claude-list')
    s.key(b'\x12', 'claude-example', 'claude-refreshed')
    restore(s, 'basic-return')
    assert b'resource.txt' not in s.receipt.read_bytes()



def scroll_resource(s):
    # Each operation waits for a freshly rendered real outer terminal frame.
    s.key(b'\x1b[6~', 'line 038', 'resource-page-down')
    s.key(b'\x1b[F', 'line 099', 'resource-end')
    s.key(b'\x1b[H', 'RESOURCE_BODY', 'resource-home')
    columns = len(RESOURCE.split('\n', 1)[0]) - 1
    s.key(b'\x1b[C' * columns, 'HORIZONTAL_TAIL', 'resource-right')
    s.key(b'\x1b[D' * columns, 'RESOURCE_BODY', 'resource-left')


def narrow_confirm(s):
    # Stay on the selected list row. A narrow Enter must never issue a read;
    # use the existing outer-read fence rather than a sleep for input delivery.
    def sized(dims, text, name, after):
        deadline = time.monotonic() + 10
        while True:
            current = parse_screen(s.tty.data, dims)
            if len(s.tty.data) > after and text in '\n'.join(current['lines']):
                (s.log / (name + '.screen.json')).write_text(json.dumps(current, ensure_ascii=False, indent=2))
                return current
            remaining = deadline - time.monotonic()
            assert remaining > 0, (name, current['lines'])
            if select.select([s.tty.fd], [], [], min(.1, remaining))[0]:
                s.tty.receive(remaining, b'narrow reference frame')
    def reads():
        return len([x for x in s.tty.git_tap.starts if x.startswith(b'POST /api/v1/work/read ')])
    before = reads()
    offset = len(s.tty.data)
    resize(s.tty.fd, 8, 4)
    sized((8, 4), 'Resize', 'narrow-list', offset)
    one_outer_read(s.tty, b'\r', s.root, s.log, 'narrow-enter')
    offset = len(s.tty.data)
    resize(s.tty.fd, 132, 43)
    frame(s.tty, 'example', s.log, 'narrow-restored', after=offset)
    assert reads() == before, 'narrow Enter sent a read'
    s.key(b'\r', 'REFERENCE_BODY', 'narrow-explicit-read')
    assert reads() == before + 1
    s.key(b'\x1b', 'example', 'narrow-back-list')


def revision_only(s):
    # A held successful read, with only global source revision advanced:
    # no PJ, run, or underlying management connection changes.
    open_kind(s)
    codex_list(s)
    choose_skill(s)
    peer = displayed_on(s.tty.git_tap, s.pane)
    before = snapshot(s.url, s.cookie)
    previous = next(w for w in before['workspaces'] if w['id'] == s.workspace)
    gate = s.tty.git_tap.hold_http_response('POST /api/v1/work/read ')
    try:
        send(s.tty, b'\r', s.log)
        assert gate.held.wait(8), 'read response not held'
        renamed = s.call(['rename', '--workspace', s.workspace, '--label', 'revision-only-private'])
        assert renamed['workspace_id'] == s.workspace
        current = next(w for w in snapshot(s.url, s.cookie)['workspaces'] if w['id'] == s.workspace)
        assert current['label'] == 'revision-only-private'
        assert current['project_dir'] == previous['project_dir'] == str(s.project)
        assert pane_run(s.url, s.cookie, s.pane) == s.run
        assert displayed_on(s.tty.git_tap, s.pane) == peer
        offset = len(s.tty.data)
        gate.release.set()
        shown = frame(s.tty, 'Target changed', s.log, 'revision-only-invalid', after=offset)
        assert not any('REFERENCE_BODY' in x for x in shown['lines'])
        s.key(b'\x12', 'example', 'revision-refresh')
        choose_skill(s)
        s.key(b'\r', 'REFERENCE_BODY', 'revision-fresh-body')
        s.key(b'\x1b', 'example', 'revision-fresh-list')
        s.key(b't', 'Kind', 'revision-kind')
        restore(s, 'revision-return')
    finally:
        gate.release.set()


def cancel_read(s, action, name):
    open_kind(s)
    codex_list(s)
    choose_skill(s)
    gate = s.tty.git_tap.hold_http_response('POST /api/v1/work/read ')
    try:
        loading = len(s.tty.data)
        send(s.tty, b'\r', s.log)
        assert gate.held.wait(8), 'read response not held'
        frame(s.tty, 'Loading body', s.log, name + '-loading', after=loading, predicate=lambda f: 'Esc cancel' in f['lines'][-1])
        offset = len(s.tty.data)
        send(s.tty, action, s.log)
        expected = 'Kind' if action == b't' else 'List'
        shown = frame(s.tty, expected, s.log, name + '-cancel-confirmed', after=offset)
        assert not any('REFERENCE_BODY' in x for x in shown['lines'])
        gate.release.set()
        if action != b't':
            s.key(b't', 'Kind', name + '-kind')
        restore(s, name + '-return')
        assert b'REFERENCE_BODY' not in s.tty.data[offset:], 'cancelled read appeared on outer TTY'
    finally:
        gate.release.set()


def cancellation(s, action, name):
    assert s.explicit
    open_kind(s)
    gate = s.tty.git_tap.hold_http_response('POST /api/v1/work/inspect ')
    try:
        loading = len(s.tty.data)
        send(s.tty, b'\r', s.log)
        assert gate.held.wait(8), 'inspect response not held'
        frame(s.tty, 'Loading list', s.log, name + '-loading', after=loading, predicate=lambda f: 'Esc cancel' in f['lines'][-1])
        offset = len(s.tty.data)
        send(s.tty, action, s.log)
        # Confirm accepted cancellation while the old reply remains held.
        # In particular, Esc must pass the VT sequence-disambiguation deadline.
        shown = frame(s.tty, 'Kind | Choose kind' if action in (b'\x1b', b't') else 'example',
                      s.log, name + '-cancel-confirmed', after=offset)
        gate.release.set()
        if action in (b'\x1b', b't'):
            assert not any('PRIVATE_RULE_BODY' in x for x in shown['lines'])
        # t and Esc return to kind selection. Ctrl+R replaces the request and
        # reaches a fresh list, then t returns to kind selection.
        if action == b'\x12':
            s.key(b't', 'Codex', name + '-kind')
        restore(s, name)
    finally:
        gate.release.set()


def project_aba(s):
    open_kind(s)
    codex_list(s)
    choose_skill(s)
    gate = s.tty.git_tap.hold_http_response('POST /api/v1/work/read ')
    try:
        send(s.tty, b'\r', s.log)
        assert gate.held.wait(8), 'read response not held'
        other = s.root / 'other-project'
        other.mkdir()
        s.call(['project', 'set', '--workspace', s.workspace, '--path', str(other)])
        s.call(['project', 'set', '--workspace', s.workspace, '--path', str(s.project)])
        offset = len(s.tty.data)
        gate.release.set()
        shown = frame(s.tty, 'changed', s.log, 'aba-invalid', after=offset)
        assert not any('REFERENCE_BODY' in x for x in shown['lines'])
        restore(s, 'aba-return')
    finally:
        gate.release.set()


def run_change(s):
    open_kind(s)
    codex_list(s)
    choose_skill(s)
    gate = s.tty.git_tap.hold_http_response('POST /api/v1/work/read ')
    try:
        send(s.tty, b'\r', s.log)
        assert gate.held.wait(8)
        with ExitStack() as stack:
            control = setup_screen(stack, s.url, s.cookie)
            http_call(s.url, f'/api/v1/panes/{s.pane}/stop', cookie=s.cookie, method='POST', connection=control.connection, run=s.run)
            http_call(s.url, f'/api/v1/panes/{s.pane}/start', cookie=s.cookie, method='POST')
            new_run = pane_run(s.url, s.cookie, s.pane)
            assert new_run != s.run
            offset = len(s.tty.data)
            gate.release.set()
            shown = frame(s.tty, 'changed', s.log, 'run-invalid', after=offset)
            assert not any('REFERENCE_BODY' in x for x in shown['lines'])
            offset = len(s.tty.data)
            send(s.tty, b'\x1b', s.log)
            frame(s.tty, 'Ctrl+B Tab', s.log, 'run-reselect', after=offset)
            old_bytes = s.receipt.read_bytes()
            deadline = time.monotonic() + 8
            while True:
                assert time.monotonic() < deadline, 'new run never became selectable'
                offset = len(s.tty.data)
                send(s.tty, b'\x02\t', s.log)
                until = min(deadline, time.monotonic() + .3)
                while time.monotonic() < until:
                    if select.select([s.tty.fd], [], [], .05)[0]:
                        s.tty.receive(.1, b'new run selection')
                    shown = parse_screen(s.tty.data, (132, 43))
                    if len(s.tty.data) > offset and 'input ' + s.pane[:8] in shown['lines'][0]:
                        break
                if 'input ' + s.pane[:8] in shown['lines'][0]:
                    break
            fixture.until(lambda: any(row.get('method') == 'pane_ack' and row.get('params', {}).get('run_id') == new_run for row in s.tty.git_tap.commands), timeout=5)
            fresh = receipt_for(s.tty, s.root, s.log, 'new-run-child')
            assert fresh != s.receipt
            fence(s.tty, fresh, s.log, 'new-run-ready')
            before = fresh.read_bytes()
            send(s.tty, b'FRESH_NEW_RUN', s.log)
            fixture.until(lambda: b'FRESH_NEW_RUN' in fresh.read_bytes()[len(before):], timeout=5)
            assert s.receipt.read_bytes() == old_bytes
            assert_sources(s)
            leave(s.tty, s.start, s.attrs)
    finally:
        gate.release.set()


def transport(s):
    open_kind(s)
    codex_list(s)
    choose_skill(s)
    gate = s.tty.git_tap.hold_http_response('POST /api/v1/work/read ')
    try:
        send(s.tty, b'\r', s.log)
        assert gate.held.wait(8)
        peer = displayed_on(s.tty.git_tap, s.pane)
        old = set(s.tty.git_tap.connections)
        offset = len(s.tty.data)
        s.tty.git_tap.connections[peer].shutdown(socket.SHUT_RDWR)
        gate.release.set()
        normal(s.tty, s.pane, s.log, 'transport-normal', after=offset)
        fence(s.tty, s.receipt, s.log, 'transport-ready')
        assert any(owner not in old and row.get('method') == 'pane_ack' and
                   row.get('params', {}).get('run_id') == s.run
                   for owner, row in s.tty.git_tap.physical_commands)
        assert_sources(s)
        leave(s.tty, s.start, s.attrs)
    finally:
        gate.release.set()



def project_clear(s):
    open_kind(s)
    codex_list(s)
    choose_skill(s)
    gate = s.tty.git_tap.hold_http_response('POST /api/v1/work/read ')
    try:
        send(s.tty, b'\r', s.log)
        assert gate.held.wait(8)
        cleared = s.call(['project', 'clear', '--workspace', s.workspace])
        assert cleared['project_dir'] is None
        other = s.root / 'new-project'
        new_skill = other / '.agents/skills/replacement'
        new_skill.mkdir(parents=True)
        (other / '.git').mkdir()
        (new_skill / 'SKILL.md').write_text('---\nname: replacement\ndescription: new project\n---\nNEW_PROJECT_BODY\n')
        applied = s.call(['project', 'set', '--workspace', s.workspace, '--path', str(other)])
        assert applied['project_dir'] == str(other)
        offset = len(s.tty.data)
        gate.release.set()
        shown = frame(s.tty, 'changed', s.log, 'clear-invalid', after=offset)
        assert not any('REFERENCE_BODY' in line for line in shown['lines'])
        s.key(b'\x12', 'List | Codex', 'clear-new-list')
        s.key(b'/', 'Filter', 'clear-filter')
        s.key(b'\x7f' * len('example') + b'replacement', 'replacement', 'clear-filter-text')
        s.key(b'\r', 'replacement', 'clear-filter-applied')
        s.key(b'\r', 'NEW_PROJECT_BODY', 'clear-new-body')
        s.key(b'\x1b', 'replacement', 'clear-new-list-again')
        s.key(b't', 'Kind', 'clear-kind')
        restore(s, 'clear-return')
    finally:
        gate.release.set()


def logout(s):
    open_kind(s)
    codex_list(s)
    choose_skill(s)
    gate = s.tty.git_tap.hold_http_response('POST /api/v1/work/read ')
    try:
        send(s.tty, b'\r', s.log)
        assert gate.held.wait(8)
        fixture.until(lambda: s.tty.git_tap.local_session is not None, timeout=5)
        session_cookie = 'soda_rust_session=' + s.tty.git_tap.local_session
        offset = len(s.tty.data)
        assert fixture.http(s.url, 'POST', '/api/v1/logout', cookie=session_cookie)[0] == 200
        gate.release.set()
        s.tty.until(b'VIEWER_STATUS_', offset, timeout=20)
        assert termios.tcgetattr(s.tty.fd) == s.attrs
        assert b'REFERENCE_BODY' not in s.tty.data[offset:]
        assert_sources(s)
    finally:
        gate.release.set()


def input_fence(s, tail_after=False):
    before = s.receipt.read_bytes()
    # CSI-u prefix/i, bracketed paste, mouse and an unfinished UTF-8 sequence
    # share the same outer read; none should reach the pane on later restore.
    one_outer_read(s.tty, b'\x1b[98;5u\x1b[105uGHOST_INPUT\x1b[200~GHOST_PASTE\x1b[201~\x1b[<64;3;3M\xe6', s.root, s.log, 'joined-open')
    frame(s.tty, 'Codex', s.log, 'joined-kind')
    if not tail_after:
        one_outer_read(s.tty, b'\x97\xa5', s.root, s.log, 'split-utf8-overlay-tail')
    def after_ready():
        offset = len(s.receipt.read_bytes())
        send(s.tty, (b'\x97\xa5' if tail_after else b'') + b'AFTER_UTF8', s.log)
        fixture.until(lambda: b'AFTER_UTF8' in s.receipt.read_bytes()[offset:], timeout=5)
    restore(s, 'fence-return', after_ready=after_ready)
    added = s.receipt.read_bytes()[len(before):]
    assert b'GHOST_INPUT' not in added and b'GHOST_PASTE' not in added and b'\xe6' not in added and b'\x97\xa5' not in added


def main():
    global soda, cli, logdir
    assert len(sys.argv) == 4, 'absolute soda, sodactl, and existing log directory required'
    soda, cli, logdir = map(Path, sys.argv[1:])
    assert all(p.is_absolute() for p in (soda, cli, logdir))
    assert all(p.is_file() and os.access(p, os.X_OK) for p in (soda, cli))
    assert logdir.is_dir()
    assert not os.path.lexists('/etc/codex/skills'), 'private fixture requires absent system Codex skills root'
    cases = [('basic-default', False, basic), ('basic-explicit', True, basic),
             ('cancel-esc', True, lambda s: cancellation(s, b'\x1b', 'cancel-esc')),
             ('cancel-kind', True, lambda s: cancellation(s, b't', 'cancel-kind')),
             ('cancel-refresh', True, lambda s: cancellation(s, b'\x12', 'cancel-refresh')),
             ('revision-only', True, revision_only),
             ('read-cancel-esc', True, lambda s: cancel_read(s, b'\x1b', 'read-esc')),
             ('read-cancel-kind', True, lambda s: cancel_read(s, b't', 'read-kind')),
             ('read-cancel-refresh', True, lambda s: cancel_read(s, b'\x12', 'read-refresh')),
             ('project-aba', True, project_aba), ('project-clear', True, project_clear),
             ('logout', True, logout), ('run-change', True, run_change),
             ('transport', True, transport), ('input-fence', True, input_fence),
             ('input-fence-after-return', True, lambda s: input_fence(s, tail_after=True))]
    requested = os.environ.get('SODA_TEST_REFERENCE_CASES')
    if requested:
        names = set(requested.split(','))
        assert names <= {name for name, _, _ in cases}
        cases = [case for case in cases if case[0] in names]
    with tempfile.TemporaryDirectory(prefix='ref-') as tmp:
        for name, explicit, case in cases:
            with session(Path(tmp) / name, logdir / name, explicit) as s:
                case(s)
            (logdir / name / 'passed.json').write_text(json.dumps({'case': name, 'passed': True}) + '\n')
    print('normal TUI reference cases passed', flush=True)

if __name__ == '__main__':
    main()
