#!/usr/bin/env python3
"""Exercise actual graph controls against a private server and real PTYs.

Run from the repository root: python3 scripts/smoke_graph_control_cli.py /abs/soda /abs/sodactl
"""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import uuid

from smoke_agent_graph_links import read, wait_for
from smoke_operator_requests import call, login, server, setup_screen

DEFAULT_TRIGGER = {'kind': 'trigger', 'on': 'done',
                   'prompt': '次の結果を確認して、続きの作業をしてください。\n\n{output}',
                   'output_lines': 80, 'when_busy': 'wait'}


def exercise(root, cli_binary):
    traces = [root / f'input-{i}' for i in range(3)]
    shells = []
    for i, trace in enumerate(traces):
        shell = root / f'receiver-{i}'
        shell.write_text('#!/bin/sh\n/usr/bin/stty -echo -icanon\nexec /usr/bin/tee '
                         + shlex.quote(str(trace)) + '\n')
        shell.chmod(0o700)
        shells.append(shell)

    with server(root) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        ws = setup_screen(stack, url, cookie)
        env = {'HOME': str(root), 'PATH': os.defpath, 'LANG': 'C.UTF-8',
               'SODA_SESSION': cookie.split('=', 1)[1]}

        def invoke(*args):
            result = subprocess.run([str(cli_binary), 'graph', *args, '--url', url],
                                    cwd=root, env=env, capture_output=True, timeout=22)
            # Never echo subprocess output: it could contain credentials or diagnostics.
            assert result.returncode == 0, f'graph {args[0]} failed ({result.returncode})'
            assert not result.stderr and result.stdout.count(b'\n') == 1
            return json.loads(result.stdout)

        panes = []
        for shell in shells:
            created = call(url, '/api/v1/workspaces', {'cwd': str(root), 'shell': str(shell)},
                           cookie=cookie, expected=201)[1]
            panes.append(created['pane_id'])
        a, b, c = panes
        assert len(set(panes)) == 3
        for trace in traces:
            wait_for(trace.exists)
        def status(pane):
            return call(url, f'/api/v1/panes/{pane}/status', cookie=cookie)[1]
        runs = [status(pane)['run_id'] for pane in panes]
        assert all(runs)
        current = read(ws, 1)
        assert current == {'revision': 0, 'paused': False, 'links': []}
        inquiry = 1

        def change(*args):
            nonlocal current, inquiry
            before = current
            reply = invoke(*args)
            assert set(reply) == {'phase', 'result'} and reply['phase'] == 'observed'
            current = reply['result']
            assert current['revision'] == before['revision'] + 1
            inquiry += 1
            assert current == read(ws, inquiry)
            return before, current

        def added(before, after, start, end, rule, limit):
            old = {link['id'] for link in before['links']}
            new = {link['id'] for link in after['links']}
            assert old < new and len(new - old) == 1
            link, = [link for link in after['links'] if link['id'] in new - old]
            assert uuid.UUID(link['id']).version == 4
            assert link == {'id': link['id'], 'from': start, 'to': end, 'rule': rule,
                            'limit': limit, 'paused': False, 'used': 0,
                            'user_paused': False, 'limit_reached': False}
            return link['id']

        before, after = change('link', 'add', a, b)
        first = added(before, after, a, b, DEFAULT_TRIGGER, 10)
        explicit = {'kind': 'trigger', 'on': 'blocked', 'prompt': '明示 prompt',
                    'output_lines': None, 'when_busy': 'skip'}
        before, after = change('link', 'add', b, a, '--kind', 'trigger', '--on', 'blocked',
                               '--prompt', explicit['prompt'], '--no-output', '--when-busy', 'skip',
                               '--limit', '7')
        second = added(before, after, b, a, explicit, 7)
        before, after = change('link', 'add', a, c, '--kind', 'supervise')
        supervisor = added(before, after, a, c, {'kind': 'supervise'}, 10)
        before, after = change('link', 'add', b, c, '--kind', 'supervise', '--limit', '8')
        supervisor_custom = added(before, after, b, c, {'kind': 'supervise'}, 8)

        call(url, f'/api/v1/panes/{c}/stop', cookie=cookie, connection=ws.connection,
             run=runs[2], method='POST')
        wait_for(lambda: status(c)['pid'] is None)
        projection = ws.request(1000, 'graph_read')['result']
        pane = next(pane for work in projection['workspaces'] for tab in work['tabs']
                    for pane in tab['panes'] if pane['pane_id'] == c)
        assert pane['kind'] == 'terminal' and pane['run_id'] is None
        before, after = change('link', 'add', c, a, '--kind', 'approval', '--mode', 'delegate',
                               '--lines', '22', '--limit', '6')
        approval = added(before, after, c, a,
                         {'kind': 'approval', 'mode': 'delegate', 'output_lines': 22}, 6)
        before, after = change('link', 'add', b, c, '--kind', 'approval')
        approval_default = added(before, after, b, c,
                                 {'kind': 'approval', 'mode': 'notify', 'output_lines': 40}, 10)

        def link(identifier):
            return next(row for row in current['links'] if row['id'] == identifier)

        original = link(first).copy()
        change('link', 'set', first[:8], '--limit', '11')
        assert link(first) == {**original, 'limit': 11}
        change('link', 'set', first, '--on', 'blocked', '--prompt', '変更後', '--output', '33',
               '--when-busy', 'skip', '--limit', '12')
        assert link(first) == {**original, 'limit': 12, 'rule': {'kind': 'trigger',
                               'on': 'blocked', 'prompt': '変更後', 'output_lines': 33,
                               'when_busy': 'skip'}}
        change('link', 'set', approval, '--mode', 'notify', '--lines', '44')
        assert link(approval)['rule'] == {'kind': 'approval', 'mode': 'notify', 'output_lines': 44}
        assert link(approval)['limit'] == 6
        change('link', 'pause', first)
        assert link(first)['paused']
        change('link', 'resume', first)
        assert not link(first)['paused']
        change('pause')
        assert current['paused']
        change('resume')
        assert not current['paused']
        change('link', 'rm', second)
        assert {row['id'] for row in current['links']} == {first, supervisor, supervisor_custom, approval, approval_default}
        show = invoke('show', '--json')
        assert {key: show[key] for key in ('revision', 'paused', 'links')} == current
        assert isinstance(invoke('history', '--json')['runs'], list)
        change('pause')
        assert current['paused']
        assert all(trace.read_bytes() == b'' for trace in traces)
        marker = b'normal input after graph configuration'
        assert ws.input(b, runs[1], marker)
        wait_for(lambda: traces[1].read_bytes() == marker)
        assert traces[0].read_bytes() == b'' and traces[2].read_bytes() == b''
    print('ok graph CLI controls, server revisions, stopped pane, JSON reads, and real PTY input')


if __name__ == '__main__':
    assert len(sys.argv) == 3, 'pass absolute paths to soda and sodactl'
    assert all(Path(arg).is_absolute() for arg in sys.argv[1:]), 'binary paths must be absolute'
    cli_binary = Path(sys.argv[2]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix='soda-graph-control-') as temporary:
        exercise(Path(temporary), cli_binary)
