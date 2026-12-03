#!/usr/bin/python3
"""Observe controlled fork origins and graph entry restrictions on real TTYs."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import uuid

from native_ws import WebSocket
import smoke_machine_ssh as ssh
from smoke_agent_fork import read_readiness, ready
from smoke_agent_fork_codex import current_preview, fixture as fork_fixture, guarded_input
from smoke_graph_lineage import attach
from smoke_operator_requests import call, login, server, setup_screen
from smoke_terminal_agent_graph import (
    DIMENSIONS, GRAPH, capture_failure, current_graph, form_key, form_with, identity, open_current_form,
)
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer
from smoke_terminal_input import create_pane, restored, start_probe
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_tab_navigation import started
from smoke_terminal_viewer import OPEN, fixture, management_tap, outer as fixed_outer, screen
from smoke_terminal_zoom import send_when_ready


def controlled_fork(soda, cli, root):
    place = root / 'project'
    place.mkdir()
    search, parent_command = fork_fixture(root, cli)
    session = str(uuid.uuid4())
    env = {'HOME': str(root), 'PATH': search, 'LANG': 'C.UTF-8', 'TERM': 'xterm-256color'}
    with server(root, search_path=search) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        created = call(url, '/api/v1/workspaces', {'cwd': str(place), 'shell': '/bin/sh'},
                       cookie=cookie, expected=201)[1]
        parent_id = created['pane_id']
        parent_run = call(url, f'/api/v1/panes/{parent_id}/status', cookie=cookie)[1]['run_id']
        source = {'workspace_id': created['workspace_id'], 'pane_id': parent_id, 'run_id': parent_run}
        parent = attach(stack, url, cookie, parent_id, parent_run)
        manager = setup_screen(stack, url, cookie)
        guarded_input(parent, parent_id, parent_run, parent_command(place, session))
        assert ready(root / 'parent.reported') == 'reported'
        preview = current_preview(manager, source)
        launch = manager.request(17, 'agent_fork_start', {**source, 'preview_id': preview['preview_id']})['result']
        assert launch['status'] == 'launched', launch
        child = launch['child']
        target = attach(stack, url, cookie, child['pane_id'], child['run_id'])
        while 'Would you like to run the following command?' not in target.text():
            target.event()
        query = {'operation_id': launch['operation_id'], **child}
        read_readiness(manager, query, 'awaiting_input')
        guarded_input(target, child['pane_id'], child['run_id'], 'ready')
        read_readiness(manager, query, 'ready')
        origins = manager.request(19, 'graph_fork_origins_get')['result']['origins']
        assert origins == [{'source_pane_id': parent_id, 'child_pane_id': child['pane_id']}], origins
        initial = manager.request(20, 'graph_links_get')['result']
        assert initial['links'] == [], initial
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': parent_id})
        with outer(soda, ['--state-dir', str(root / 'state')], root / 'viewer.pid', root, env,
                   dimensions=DIMENSIONS) as (terminal, attrs), capture_failure(terminal, 'fork-entry'):
            os.write(terminal.fd, b'\n')
            baseline = started(terminal, b'CODEX_FORK_ORIGIN')
            # A guarded, idempotent cwd report proves this exact parent PTY is
            # accepting TUI input before entering the graph.
            os.write(terminal.fd, (json.dumps({'cwd': str(place)}) + '\n').encode())
            assert json.loads(ready(root / 'parent.changed')) == {'cwd': str(place)}
            _, lines = identity(terminal, (parent_id, child['pane_id']))
            assert any('2 nodes 0 links / fork 1' in line for line in lines), lines
            assert sum('fork' in line for line in lines) >= 2, lines
            before = open_current_form(terminal, b'l')
            end = form_with(terminal, before, b'Current settings')
            lines = screen(terminal.data[:end], DIMENSIONS)['lines']
            assert any('+ Add link' in line for line in lines), lines
            assert not any('fork' in line.lower() for line in lines), lines
            assert manager.request(21, 'graph_links_get')['result'] == initial
            after = form_key(terminal, b'\x1b')
            current_graph(terminal, after, '2 nodes 0 links / fork 1')
            leave(terminal, baseline, attrs)
    print('ok controlled fork fixture: real origin drawn, excluded from editable links', flush=True)


def fixed_entry(soda, root):
    state, receipts = root / 'state', root / 'receipts'
    receipts.mkdir()
    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    env = {'HOME': str(root), 'XDG_STATE_HOME': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8', 'TERM': 'xterm-256color',
           'SODA_FIXTURE_RECEIPTS': str(receipts)}
    with fixture.server(state, env, root) as (_, url, token), management_tap(url) as tap:
        cookie = login(url, token)
        pane, _ = create_pane(url, cookie, root, program)
        fixture.until((receipts / pane / 'received').is_file)
        with fixed_outer(soda, tap.url, pane, cookie, root / 'fixed.pid', interactive=True, extra_env=env,
                         dimensions=DIMENSIONS) as (terminal, attrs), capture_failure(terminal, 'fixed-entry'):
            baseline = start_probe(terminal)
            terminal.until(OPEN, baseline)
            terminal.until(marker(pane), baseline)
            send_when_ready(terminal, receipts / pane, b'F')
            after = len(terminal.data)
            commands_before = len(tap.commands)
            os.write(terminal.fd, GRAPH)
            send_when_ready(terminal, receipts / pane, b'G')
            assert b'Agent graph' not in terminal.data[after:]
            assert not any(row.get('method', '').startswith('graph_') for row in tap.commands[commands_before:])
            os.write(terminal.fd, b'\x02q')
            restored(terminal, baseline, attrs, 0, owned=True)
    print('ok fixed-pane entry keeps real input and does not open graph', flush=True)


def remote_entry(soda, root):
    ssh.binary = soda
    astate, bstate, receipts = root / 'A', root / 'B', root / 'receipts'
    bstate.mkdir(mode=0o700)
    receipts.mkdir()
    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    env = {'HOME': str(root), 'TMPDIR': str(root), 'PATH': '/usr/bin:/bin',
           'LANG': 'C.UTF-8', 'TERM': 'xterm-256color', 'SODA_FIXTURE_RECEIPTS': str(receipts)}
    with ExitStack() as stack:
        _, burl, btoken = stack.enter_context(ssh.server(bstate, env, root))
        bcookie = login(burl, btoken)
        remote, remote_run = create_pane(burl, bcookie, root, program)
        fixture.until((receipts / remote / 'received').is_file)
        instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
        peer = ssh.Peer(root, bstate, instance)
        stack.callback(peer.close)
        catalog = json.loads(ssh.catalog(astate, bstate))
        aenv = ssh.ssh_environment(root, env, peer)
        _, aurl, atoken = stack.enter_context(ssh.server(astate, aenv, root))
        acookie = login(aurl, atoken)
        local, _ = create_pane(aurl, acookie, root, program)
        fixture.until((receipts / local / 'received').is_file)
        ssh.until(lambda: any(trace.roundtrip for trace in peer.traces) or peer.errors, 22)
        assert not peer.errors
        code, _, view = ssh.http(aurl, 'GET', '/api/v1/machines', cookie=acookie)
        assert code == 200
        [row] = view['machines']
        assert row['id'] == catalog['machines'][0]['id'] and row['status'] == 'online'
        request = {'machine_id': row['id'], 'expected_generation': row['profile_generation']}
        code, _, opened = ssh.http(aurl, 'POST', '/api/v1/machines/open', request, acookie)
        assert code == 200
        path = f"/api/v1/machine-channels/{opened['scope_id']}/ws/{opened['connection_id']}"
        scoped = WebSocket(aurl, acookie.split('=', 1)[1], path=path)
        try:
            scoped.send(1, json.dumps({'id': 91, 'method': 'graph_screen_read'}).encode())
            for _ in range(40):
                opcode, data = scoped.frame()
                if opcode == 8:
                    assert len(data) >= 2 and int.from_bytes(data[:2], 'big') in (1008, 1011), data
                    break
                assert opcode == 1
                reply = json.loads(data)
                if reply.get('id') == 91:
                    assert 'error' in reply and 'result' not in reply, reply
                    break
            else:
                raise AssertionError('machine-scoped graph request had no rejection')
        finally:
            scoped.socket.close()
        with outer(soda, ['--state-dir', str(astate)], root / 'remote.pid', root, aenv,
                   dimensions=DIMENSIONS) as (terminal, attrs), capture_failure(terminal, 'ssh-entry'):
            os.write(terminal.fd, b'\n')
            baseline = started(terminal, marker(local))
            send_when_ready(terminal, receipts / local, b'A')
            local_before = (receipts / local / 'received').read_bytes()

            def key(value, expected):
                after = form_key(terminal, value)
                terminal.until(expected, after, timeout=20)

            key(b'\x02m', b'Machine / arrows select')
            key(b'\x1b[B', b'> private native B')
            key(b'\r', b'Workspace / arrows select')
            key(b'\r', b'Tab / arrows select')
            key(b'\r', b'Pane / arrows select')
            key(b'\r', marker(remote))
            assert remote_run
            send_when_ready(terminal, receipts / remote, b'B')
            after = len(terminal.data)
            os.write(terminal.fd, GRAPH)
            send_when_ready(terminal, receipts / remote, b'R')
            assert b'Agent graph' not in terminal.data[after:]
            assert (receipts / local / 'received').read_bytes() == local_before
            assert not peer.errors
            leave(terminal, baseline, attrs)
    print('ok private OpenSSH remote entry denies graph and keeps input on B', flush=True)


def main(soda, cli):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix='soda-tui-graph-fork-entry-') as directory:
        controlled_fork(soda, cli, Path(directory))
    with tempfile.TemporaryDirectory(prefix='soda-tui-graph-fixed-entry-') as directory:
        fixed_entry(soda, Path(directory))
    with tempfile.TemporaryDirectory(prefix='soda-tui-graph-ssh-entry-') as directory:
        remote_entry(soda, Path(directory))


if __name__ == '__main__':
    soda, cli = (str(Path(arg).resolve(strict=True)) for arg in sys.argv[1:3])
    if len(sys.argv) == 4 and sys.argv[3] == '--isolated':
        subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
        main(soda, cli)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
                        '--kill-child', '--mount-proc', '--propagation', 'private',
                        sys.executable, str(Path(__file__).resolve()), soda, cli, '--isolated'], check=True)
