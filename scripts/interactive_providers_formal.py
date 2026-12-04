#!/usr/bin/env python3
"""Focused private real-PTY/TTY integration for interactive providers."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import shutil
import shlex
import subprocess
import sys
import tempfile
import time

from smoke_agent_graph_links import wait_for
from smoke_cli_agent_start import create
from smoke_cli_agent_names import cli, shell_ready
from smoke_operator_requests import call, login, server, setup_screen
from smoke_terminal_agent_names import main as name_tui
from smoke_terminal_agent_graph import (DIMENSIONS, ObserverWebSocket, capture_failure, form_key,
                                        form_with, identity, press, settings)
from smoke_terminal_agent_graph_state import completed_form, completed_graph, receipt, status
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import outer
from smoke_terminal_input import create_pane
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_tab_navigation import document, received, started
from smoke_terminal_viewer import fixture, query_session, screen
from smoke_terminal_zoom import send_when_ready

SODA = str(Path(sys.argv[1]).resolve(strict=True))
CLI = str(Path(sys.argv[2]).resolve(strict=True))
KINDS = ('pi claude codex gemini cursor devin agy cline opencode copilot kimi kiro droid amp grok '
         'hermes kilo qodercli qwen letta maki muse bob').split()


def executable(kind):
    return {'cursor': 'cursor-agent', 'kiro': 'kiro-cli'}.get(kind, kind)


def observe(url, cookie, target, kind):
    def current():
        code, value, _ = call(url, '/api/v1/agents/observe', target, cookie=cookie, expected=None)
        if code == 429:
            return False
        assert code == 200, (code, value)
        if value.get('agent') and value['agent']['kind'] == kind:
            assert set(value['agent']) <= {'id', 'kind', 'state', 'evidence', 'name'}, value
            assert not any(k in json.dumps(value).lower() for k in ('argv', 'pid', 'executable')), value
            return value
        return False
    found = []
    def capture():
        value = current()
        if value:
            found.append(value)
        return bool(value)
    wait_for(capture)
    return found[0]


def cli_cases(root):
    private_bin = root / 'bin'
    private_bin.mkdir()
    project = root / 'project'
    project.mkdir()
    for kind in KINDS:
        dest = private_bin / executable(kind)
        shutil.copyfile('/bin/cat', dest)
        dest.chmod(0o700)
    env = {'HOME': str(root), 'TMPDIR': str(root), 'XDG_CONFIG_HOME': str(root / 'config'),
           'XDG_DATA_HOME': str(root / 'data'), 'XDG_CACHE_HOME': str(root / 'cache')}
    with server(root, search_path=str(private_bin) + ':' + os.defpath,
                child_test_environment=env) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        ws = setup_screen(stack, url, cookie)
        for kind in KINDS:
            workspace, pane, run = create(url, cookie, project, private_bin / executable(kind))
            target = dict(workspace_id=workspace, pane_id=pane, run_id=run)
            value = observe(url, cookie, target, kind)
            assert value['agent']['state'] == 'unknown', (kind, value)
            # Finish this direct-image sample before replacing private images below.
            call(url, f'/api/v1/panes/{pane}/stop', cookie=cookie, method='POST',
                 connection=ws.connection, run=run)
        print('ok 23 private copied direct images: observed kind and unknown state', flush=True)
        # Replace only the private images with actors whose actual process image
        # bears the fixed executable name. Each records each invocation once.
        for kind in ('qwen', 'pi'):
            image = root / ('runtime-' + kind)
            image.mkdir()
            runtime = image / executable(kind)
            shutil.copyfile('/usr/bin/python3', runtime)
            runtime.chmod(0o700)
            actor = root / (kind + '.py')
            glyph = b"\x1b[2J\x1b[22;1H> type your message" if kind == 'qwen' else b''
            actor.write_text(
                'import json, os, sys, time\n'
                'from pathlib import Path\n'
                f'p = Path({str(root / (kind + ".jsonl"))!r})\n'
                'with p.open("a") as f:\n'
                '    f.write(json.dumps(sys.argv[1:]) + "\\n")\n'
                '    f.flush()\n'
                f'os.write(1, {glyph!r})\n'
                'while True: time.sleep(1)\n'
            )
            launcher = private_bin / executable(kind)
            launcher.unlink()
            launcher.write_text('#!/bin/sh\nexec ' + shlex.join([str(runtime), str(actor)]) + ' "$@"\n')
            launcher.chmod(0o700)
            workspace, pane, run = create(url, cookie, project, '/bin/bash')
            shell_ready(url, cookie, ws, pane, run)
            args = ['one arg', "a'b $literal"]
            child_env = {'PATH': os.defpath, 'LANG': 'C.UTF-8', 'SODA_SESSION': cookie.split('=', 1)[1]}
            result = subprocess.run([CLI, 'agent', 'start', pane, '--engine', kind, '--name', kind + 'worker',
                                     '--url', url, '--timeout', '6000', '--', *args], env=child_env,
                                    stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=18)
            assert result.returncode == (0 if kind == 'qwen' else 1) and not result.stderr, (result.returncode, result.stdout, result.stderr)
            output = json.loads(result.stdout)
            assert output['interrupt']['write'] == {'outcome': 'written', 'bytes': 1}, output
            assert output['command']['write']['outcome'] == 'written', output
            assert output['command']['write']['bytes'] == output['command']['expected_bytes'], output
            assert output['initial_name']['status'] == 'bound', output
            agent_id = output['initial_name']['agent_id']
            if kind == 'qwen':
                assert output['readiness']['status'] == 'ready', output
                assert output['readiness']['observation']['agent']['state'] == 'idle', output
            else:
                assert output['readiness'] == {'status': 'failed', 'error': 'AgentReadinessTimeout'}, output
            log = root / (kind + '.jsonl')
            assert [json.loads(line) for line in log.read_text().splitlines()] == [args]
            alias = '@' + kind + 'worker'
            # Respect the existing observation budget between CLI operations.
            time.sleep(.3)
            rows = cli(url, cookie, 'list')['agents']
            assert any(row['pane_id'] == pane and row['agent']['id'] == agent_id for row in rows), rows
            time.sleep(.3)
            read = cli(url, cookie, 'read', alias, '--lines', '3')
            assert read['agent_id'] == agent_id, read
            if kind == 'qwen':
                time.sleep(.3)
                waited = cli(url, cookie, 'wait', alias, '--until', 'idle', '--timeout', '5000')
                assert waited['agent']['id'] == agent_id, waited
            time.sleep(.3)
            renamed = cli(url, cookie, 'rename', alias, '--name', kind + 'renamed')
            assert renamed['target']['agent_id'] == agent_id and renamed['changed'], renamed
            assert [json.loads(line) for line in log.read_text().splitlines()] == [args]
        print('ok named Qwen idle and Pi unknown timeout: writes, alias operations, no resend', flush=True)


def graph_case(root):
    fixture.binary = SODA
    for name in ('origin', 'target', 'bin', 'receipts'):
        (root / name).mkdir()
    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    qwen = root / 'bin' / 'qwen'
    shutil.copyfile('/bin/cat', qwen)
    qwen.chmod(0o700)
    env = {'PATH': str(root / 'bin'), 'HOME': str(root), 'TMPDIR': str(root), 'LANG': 'C.UTF-8',
           'TERM': 'xterm-256color', 'XDG_CONFIG_HOME': str(root / 'config'),
           'XDG_DATA_HOME': str(root / 'data'), 'XDG_CACHE_HOME': str(root / 'cache'),
           'XDG_STATE_HOME': str(root / 'xdg-state'), 'SODA_FIXTURE_RECEIPTS': str(root / 'receipts')}
    state = root / 'state'
    with ExitStack() as stack:
        _, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        source, _ = create_pane(url, cookie, root / 'origin', program)
        [workspace] = document(url, cookie)['workspaces']
        added = edit(url, cookie, {'op': 'add_tab', 'workspace_id': workspace['id'],
                                   'cwd': str(root / 'target'), 'shell': str(program)})
        target, target_tab = added['pane_id'], added['tab_id']
        fixture.until((root / 'receipts' / target / 'received').is_file)
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': source})
        ws = ObserverWebSocket(url, query_session(cookie))
        stack.callback(ws.socket.close)
        terminal, _ = stack.enter_context(outer(SODA, ['--state-dir', str(state)], root / 'viewer.pid', root, env, dimensions=DIMENSIONS))
        stack.enter_context(capture_failure(terminal, 'interactive-providers'))
        os.write(terminal.fd, b'\n')
        started(terminal, marker(source))
        send_when_ready(terminal, root / 'receipts' / source, b'Z')
        _, lines = identity(terminal, (source, target))
        before = received(root / 'receipts' / source)
        snapshot = [[p["id"] for p in tab["panes"]] for tab in document(url, cookie)["workspaces"][0]["tabs"]]
        after = form_key(terminal, b'a')
        form_with(terminal, after, b'Choose fields, then review')
        after = form_key(terminal, b' ')
        completed_form(terminal, after, lambda lines: any('Tab:' in line and target_tab[:8] in line for line in lines) and any('Choose fields, then review' in line for line in lines))
        after = form_key(terminal, b'\x1b')
        completed_graph(terminal, after, lambda lines: any('Current' in line for line in lines))
        assert [[p["id"] for p in tab["panes"]] for tab in document(url, cookie)["workspaces"][0]["tabs"]] == snapshot
        assert received(root / 'receipts' / source) == before
        after = form_key(terminal, b'a')
        form_with(terminal, after, b'Choose fields, then review')
        after = form_key(terminal, b' ')
        completed_form(terminal, after, lambda lines: any('Tab:' in line and target_tab[:8] in line for line in lines) and any('Choose fields, then review' in line for line in lines))
        press(terminal, b'\t')
        press(terminal, b' ')
        press(terminal, b'\t')
        press(terminal, b'GRAPH_QWEN')
        press(terminal, b'\t')
        press(terminal, b'\t')  # leave agent name automatic
        press(terminal, b' ')  # select source as supervisor
        press(terminal, b'\t')
        end = press(terminal, b'\r')
        lines = screen(terminal.data[:end], DIMENSIONS)['lines']
        assert any(target_tab[:8] in line for line in lines) and any('qwen' in line.lower() for line in lines), lines
        assert any(source[:8] in line for line in lines), lines
        assert [[p["id"] for p in tab["panes"]] for tab in document(url, cookie)["workspaces"][0]["tabs"]] == snapshot
        after = form_key(terminal, b'\r')
        end = receipt(terminal, after, b'Ready (attempt 1)')
        [workspace] = document(url, cookie)['workspaces']
        tab = next(tab for tab in workspace['tabs'] if tab['id'] == target_tab)
        [child] = [pane for pane in tab['panes'] if pane['label'] == 'GRAPH_QWEN']
        child_run = status(url, cookie, child['id'])['run_id']
        assert child_run
        links = settings(ws, 101)['links']
        assert len([link for link in links if link['rule']['kind'] == 'supervise'
                    and link['from'] == child['id'] and link['to'] == source]) == 1, links
        value = observe(url, cookie, dict(workspace_id=workspace['id'], pane_id=child['id'], run_id=child_run), 'qwen')
        assert value['agent']['state'] == 'unknown', value
        assert received(root / 'receipts' / source) == before
        print('ok actual TUI cancel, target refresh, Qwen review, spawn, supervisor and observation', flush=True)


if __name__ == '__main__':
    assert len(sys.argv) in (3, 4) and (len(sys.argv) == 3 or sys.argv[3] == '--graph-only')
    if len(sys.argv) == 3:
        with tempfile.TemporaryDirectory(prefix='soda-interactive-cli-') as directory:
            cli_cases(Path(directory))
        name_tui(SODA, 'qwen')
    with tempfile.TemporaryDirectory(prefix='soda-interactive-graph-') as directory:
        graph_case(Path(directory))
