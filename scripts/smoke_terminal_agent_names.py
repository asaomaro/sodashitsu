#!/usr/bin/env python3
"""Observe a real named agent and its expiry in the actual TUI graph.

The server and copied fake executable are private to this fixture. SIGSTOP only
holds this fixture's own server after a named graph frame; it prevents the TUI's
existing refresh from extending that frame while the local expiry timer runs.
"""
from contextlib import ExitStack
import os
from pathlib import Path
import shutil
import signal
import sys
import tempfile
import time

from native_ws import WebSocket
from smoke_terminal_agent_graph import DIMENSIONS, GRAPH, GRAPH_HELP, capture_failure, pump
from smoke_terminal_default_launch import outer
from smoke_terminal_input import create_pane, start_probe
from smoke_terminal_viewer import OPEN, fixture, login, query_session, screen


def main(soda, kind="codex"):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix='soda-tui-agent-name-') as directory, ExitStack() as stack:
        root = Path(directory)
        project = root / 'project'
        project.mkdir()
        codex = root / kind
        shutil.copyfile('/bin/cat', codex)
        codex.chmod(0o700)
        env = {'HOME': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8',
               'TERM': 'xterm-256color', 'XDG_STATE_HOME': str(root),
               'CODEX_HOME': str(root / 'codex-home'), 'CLAUDE_CONFIG_DIR': str(root / 'claude'),
               'XDG_CONFIG_HOME': str(root / 'config'), 'XDG_DATA_HOME': str(root / 'data'),
               'XDG_CACHE_HOME': str(root / 'cache'), 'TMPDIR': str(root)}
        state_dir = root / 'state'
        server, url, token = stack.enter_context(fixture.server(state_dir, env, root))
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, project, codex)
        code, _, doc = fixture.http(url, 'GET', '/api/v1/state', cookie=cookie)
        assert code == 200
        workspace = doc['snapshot']['workspaces'][0]['id']
        target = {'workspace_id': workspace, 'pane_id': pane, 'run_id': run}

        deadline = time.monotonic() + 8
        while True:
            code, _, value = fixture.http(url, 'POST', '/api/v1/agents/observe', target, cookie)
            agent = value.get('agent') if code == 200 else None
            if agent and agent.get('kind') == kind:
                break
            assert time.monotonic() < deadline, f'private {kind} image was not observed'
            time.sleep(.26)
        ws = WebSocket(url, query_session(cookie))
        stack.callback(ws.socket.close)
        reply = ws.request(1, 'agent_name_set', {**target, 'agent_id': agent['id'], 'name': 'zed'})
        assert reply.get('result', {}).get('name') == 'zed', reply
        terminal, _ = stack.enter_context(outer(soda, ['--state-dir', str(state_dir)], root / 'viewer.pid', root, env, dimensions=DIMENSIONS))
        stack.enter_context(capture_failure(terminal, 'agent-names'))
        os.write(terminal.fd, b'\n')
        start = start_probe(terminal)
        terminal.until(OPEN, start)
        terminal.until(f'input {pane[:8]}'.encode(), start)
        # The first header precedes input admission. Use a harmless marker in
        # this private cat PTY to confirm that the viewer is accepting keys.
        ready = b'TUI_NAME_READY'
        ready_start = len(terminal.data)
        for _ in range(20):
            os.write(terminal.fd, ready + b'\r')
            pump(terminal, .2)
            if ready in terminal.data[ready_start:]:
                break
        else:
            raise AssertionError('private TUI input did not become ready')
        offset = len(terminal.data)
        os.write(terminal.fd, GRAPH)

        def frame_with_name(cursor, present, timeout=8):
            deadline = time.monotonic() + timeout
            while True:
                remaining = deadline - time.monotonic()
                assert remaining > 0, ('TUI name state not drawn', present)
                end = terminal.until(GRAPH_HELP, cursor, timeout=remaining)
                lines = screen(terminal.data[:end], DIMENSIONS)['lines']
                index = next((i for i, line in enumerate(lines) if pane[:8] in line), None)
                row = lines[index + 1] if index is not None and index + 1 < len(lines) else ''
                if index is not None and index + 1 < len(lines) and (('zed' in row) == present):
                    if present:
                        assert kind in row.lower(), row
                    return end
                cursor = end

        end = frame_with_name(offset, True)
        # Stop only this private server; the UI must discard the cached name
        # from its own finite monotonic deadline without waiting for a reply.
        server.send_signal(signal.SIGSTOP)
        try:
            frame_with_name(end, False, timeout=8)
        finally:
            server.send_signal(signal.SIGCONT)
        print('ok actual TUI graph named agent and finite expiry', flush=True)


if __name__ == '__main__':
    assert len(sys.argv) == 2, 'usage: smoke_terminal_agent_names.py /absolute/path/to/soda'
    main(str(Path(sys.argv[1]).resolve(strict=True)))
