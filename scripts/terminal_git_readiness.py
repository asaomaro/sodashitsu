"""Observe a private TUI's initial ACK and its actual pane-input fence."""
from contextlib import contextmanager
import os
from pathlib import Path
import select
import time
import uuid

from smoke_terminal_agent_fork import LocalTap
from smoke_terminal_default_launch import outer as default_outer
from smoke_terminal_viewer import fixture, management_tap, resize


@contextmanager
def outer(soda, arguments, pid_path, cwd, environment, *, origin):
    arguments = list(arguments)
    state_index = arguments.index('--state-dir') + 1
    state = Path(arguments[state_index])
    proxy_state = Path(cwd) / 'terminal-git-proxy-state'
    with management_tap(origin, lambda endpoint: LocalTap(endpoint, state, proxy_state)) as tap:
        arguments[state_index] = str(proxy_state)
        with default_outer(soda, arguments, pid_path, cwd, environment) as (tty, attrs):
            tty.git_tap = tap
            yield tty, attrs


def ready(tty, pane, columns, rows, *, received=None):
    # pane_ack is the client's request sent after painting, not its reply or
    # evidence that the target process has received any subsequent input.
    deadline = time.monotonic() + 20
    while not any(command.get('method') == 'pane_ack'
                  and command.get('params', {}).get('pane_id') == pane
                  for command in tty.git_tap.commands):
        remaining = deadline - time.monotonic()
        assert remaining > 0, 'selected pane initial ACK request not observed'
        if select.select([tty.fd], [], [], min(remaining, 0.05))[0]:
            tty.receive(remaining, b'initial pane ACK')
    ack = next(command for command in tty.git_tap.commands
               if command.get('method') == 'pane_ack'
               and command.get('params', {}).get('pane_id') == pane)
    print('READY initial pane_ack request', ack['params'], flush=True)
    resize_at = len(tty.data)
    resize(tty.fd, columns, rows)
    tty.until(('input ' + pane[:8]).encode(), resize_at, timeout=20)
    # The optional scrollback rail occupies one of the requested columns.
    widths = {columns, max(1, columns - 1)}
    erase = [f'\x1b[{width}X'.encode() for width in widths]
    deadline = time.monotonic() + 20
    while not any(tty.data.find(marker, resize_at) >= 0 for marker in erase):
        remaining = deadline - time.monotonic()
        assert remaining > 0, 'resize frame was not observed'
        tty.receive(remaining, b'resize frame')
    # Record all currently available bytes instead of allowing an unread old
    # screen to satisfy the fence's post-send observation.
    deadline = time.monotonic() + 5
    while select.select([tty.fd], [], [], 0)[0]:
        assert time.monotonic() < deadline, 'outer output did not drain'
        tty.receive(deadline - time.monotonic(), b'drain before input fence')
    fence_at = len(tty.data)
    if received is None:
        tag = uuid.uuid4().hex
        command = f"printf 'GIT_READY_%s\\n' {tag}\r".encode()
        assert os.write(tty.fd, command) == len(command)
        marker_end = tty.until(('GIT_READY_' + tag).encode(), fence_at, timeout=20)
        tty.until(b'$', marker_end, timeout=20)
        print('READY shell executed single fence', tag, 'and displayed a new prompt', flush=True)
        return None
    before = received.read_bytes()
    fence = ('GIT_READY_' + uuid.uuid4().hex).encode()
    assert os.write(tty.fd, fence) == len(fence)
    baseline = before + fence
    fixture.until(lambda: received.read_bytes() == baseline, timeout=20)
    print('READY raw PTY fence received', fence.decode(), 'baseline bytes', len(baseline), flush=True)
    return baseline
