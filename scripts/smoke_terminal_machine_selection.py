#!/usr/bin/python3
"""Normal soda TUI through OpenSSH and a real B, observed in Kitty/X11.

The Paramiko peer only authenticates and forwards to B's actual soda bridge.
Kitty's get-text reads its displayed screen; screenshots prove image pixels.
The test's other clients prepare state and inspect PTY ownership, never stand in
for the user's displayed screen. Evidence excludes authentication material.
SODA_TEST_TUI_MACHINE_RUN_ONLY=1 ends after the run-change case (negative control).
SODA_TEST_TUI_MACHINE_EMPTY_A=1 exercises empty/new local run selection.
SODA_TEST_TUI_MACHINE_FAULTS=1 exercises unknown input and disable/enable.
SODA_TEST_TUI_MACHINE_CANCEL=1 exercises cancellation with a held candidate.
SODA_TEST_TUI_MACHINE_CANCEL_RECONNECT=1 exercises recovery of the original
remote session after a physical disconnect while its picker is open.
SODA_TEST_TUI_MACHINE_STATE_DIR=1 uses the explicit normal state-dir entry.
SODA_TEST_TUI_MACHINE_SMOKE_ONLY=1 stops after the first real B selection and input.
"""
from contextlib import ExitStack
import ctypes as c
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import shlex
import struct
import subprocess
import sys
import tempfile
import threading
import time
import uuid

import smoke_machine_ssh as ssh
from native_ws import WebSocket
from smoke_desktop_webview_ime import run_isolated_ime
from smoke_terminal_clipboard import terminate, x11
from smoke_terminal_input import create_pane
from smoke_terminal_inline_images import (caller_wrapper, capture, focus_window, pixels, red_png,
                                          press, required_path, resize_window,
                                          terminal_environment)
from smoke_terminal_viewer import fixture, login, query_session, wait_for_panel

ROOT = Path(__file__).resolve().parents[1]
UP, DOWN, ENTER, ESC = 0xff52, 0xff54, 0xff0d, 0xff1b


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def websocket_json(data):
    """Read complete, standalone text frames; never infer split frames."""
    if len(data) < 2 or data[0] != 0x81:
        return None
    masked, length = bool(data[1] & 0x80), data[1] & 0x7f
    offset = 2
    if length == 126:
        if len(data) < 4:
            return None
        length, offset = struct.unpack('>H', data[2:4])[0], 4
    elif length == 127:
        if len(data) < 10:
            return None
        length, offset = struct.unpack('>Q', data[2:10])[0], 10
    if masked:
        if len(data) < offset + 4:
            return None
        mask = data[offset:offset + 4]
        offset += 4
    if len(data) != offset + length:
        return None
    body = data[offset:]
    if masked:
        body = bytes(value ^ mask[index % 4] for index, value in enumerate(body))
    try:
        result = json.loads(body)
        return result if isinstance(result, dict) else None
    except (ValueError, UnicodeDecodeError):
        return None


def type_unicode(character, received):
    """Send one actual XTest key event with a temporary Unicode keysym."""
    x, xt = c.CDLL('libX11.so.6'), c.CDLL('libXtst.so.6')
    x.XOpenDisplay.argtypes, x.XOpenDisplay.restype = [c.c_char_p], c.c_void_p
    x.XGetKeyboardMapping.argtypes = [c.c_void_p, c.c_ubyte, c.c_int, c.POINTER(c.c_int)]
    x.XGetKeyboardMapping.restype = c.POINTER(c.c_ulong)
    x.XChangeKeyboardMapping.argtypes = [c.c_void_p, c.c_int, c.c_int, c.POINTER(c.c_ulong), c.c_int]
    x.XFree.argtypes = [c.c_void_p]
    x.XSync.argtypes = [c.c_void_p, c.c_int]
    x.XCloseDisplay.argtypes = [c.c_void_p]
    xt.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
    display = x.XOpenDisplay(None)
    assert display
    code = 191
    width = c.c_int()
    saved = x.XGetKeyboardMapping(display, code, 1, c.byref(width))
    assert saved and width.value > 0
    try:
        value = (c.c_ulong * width.value)(0x01000000 | ord(character))
        x.XChangeKeyboardMapping(display, code, width.value, value, 1)
        x.XSync(display, 0)
        assert xt.XTestFakeKeyEvent(display, code, 1, 0)
        assert xt.XTestFakeKeyEvent(display, code, 0, 0)
        x.XSync(display, 0)
        fixture.until(received, timeout=10)
    finally:
        x.XChangeKeyboardMapping(display, code, width.value, saved, 1)
        x.XSync(display, 0)
        x.XFree(saved)
        x.XCloseDisplay(display)


def main(soda, sodactl):
    kitty = required_path('SODA_TEST_KITTY')
    required_path('SODA_TEST_XVFB')
    evidence_root = required_path('SODA_TEST_TUI_MACHINE_LOGDIR', directory=True)
    evidence = evidence_root / ('machine-' + secrets.token_hex(12))
    evidence.mkdir(mode=0o700)
    print('machine selection evidence:', evidence, flush=True)
    ssh.binary = fixture.binary = str(soda)
    ssh.cli_binary = str(sodactl)
    events = []
    metadata = {'soda_sha256': digest(soda), 'sodactl_sha256': digest(sodactl),
                'source_commit': subprocess.run(['git', 'rev-parse', 'HEAD'], cwd=ROOT,
                    text=True, capture_output=True, check=True).stdout.strip(),
                'source_diff_sha256': hashlib.sha256(subprocess.run(
                    ['git', 'diff', '--binary', 'HEAD'], cwd=ROOT, capture_output=True, check=True).stdout).hexdigest(),
                'driver_sha256': digest(Path(__file__).resolve()),
                'scope': 'system OpenSSH client, Paramiko authenticated forwarding, actual soda bridge',
                'credential_limit': 'no independent live A private-lease revocation in this GUI fixture; use server lease test and TUI Unauthorized fixture',
                'run_ids': 'generated by actual servers; full target equality is a separate unit fixture'}
    projects = []
    child = None
    try:
        with tempfile.TemporaryDirectory(prefix='soda-tui-machine-') as temporary, ExitStack() as stack:
            root = Path(temporary)
            display_root = root / 'display'
            display_root.mkdir()
            display = stack.enter_context(x11(display_root, screen='1280x900x24'))
            os.environ.update(display)
            env = {'HOME': str(root), 'TMPDIR': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
            bstate = root / 'B-state'
            bstate.mkdir(mode=0o700)
            aproject, bproject = root / 'A-project', root / 'B-project'
            projects = [aproject, bproject]
            def save_receipts():
                metadata['pty_input_hex'] = [(p / 'received').read_bytes().hex()
                                             if (p / 'received').exists() else None for p in projects]
            stack.callback(save_receipts)
            nonces = ['A' + secrets.token_hex(8), 'B' + secrets.token_hex(8)]
            for project, nonce, color in zip(projects, nonces, ('red', 'blue'), strict=True):
                project.mkdir()
                (project / 'nonce').write_text(nonce)
                (project / 'color').write_text(color)
            program = ROOT / 'scripts/terminal_inline_image_fixture.py'
            bserver, burl, btoken = stack.enter_context(ssh.server(bstate, env, root))
            bcookie = login(burl, btoken)
            pane, brun = create_pane(burl, bcookie, bproject, program)
            fixture.until(lambda: (bproject / 'received').exists())
            instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
            peer = ssh.Peer(root, bstate, instance)
            stack.callback(peer.close)
            aenv = ssh.ssh_environment(root, env, peer)
            xdg = root / 'xdg'
            xdg.mkdir()
            astate = xdg / 'sodashitsu-rust'
            catalog = json.loads(ssh.catalog(astate, bstate))
            for number in range(14):
                catalog['machines'].append({'id': str(uuid.uuid4()), 'label': f'disabled-{number:02d}',
                                            'target': 'fixture', 'remote_state_dir': str(bstate), 'enabled': False})
            (astate / 'machines.json').write_text(json.dumps(catalog))
            os.chmod(astate / 'machines.json', 0o600)
            # Make a real, current SessionDocument with the same pane UUID. A
            # starts its own random run; change only its isolated working dir.
            empty_local = os.environ.get('SODA_TEST_TUI_MACHINE_EMPTY_A') == '1'
            document = json.loads((bstate / 'session.json').read_text())
            encoded = json.dumps(document, ensure_ascii=False).replace(str(bproject), str(aproject))
            if empty_local:
                local_program = root / 'local-terminal-wrapper'
                local_program.write_text('#!/bin/sh\nexec ' + shlex.quote(str(program)) + '\n')
                local_program.chmod(0o600)
                encoded = encoded.replace(str(program), str(local_program))
            (astate / 'session.json').write_text(encoded)
            os.chmod(astate / 'session.json', 0o600)
            _, aurl, atoken = stack.enter_context(ssh.server(astate, aenv, root))
            acookie = login(aurl, atoken)
            status, _, current = ssh.http(aurl, 'GET', f'/api/v1/panes/{pane}/status', cookie=acookie)
            diagnostic = metadata['local_setup'] = {
                'pane_id': pane, 'status_http': status,
                'status': current.get('status') if isinstance(current, dict) else None,
                'run_id': current.get('run_id') if isinstance(current, dict) else None,
                'project_exists': aproject.is_dir(), 'program_executable': os.access(program, os.X_OK),
                'empty_local': empty_local,
                'local_wrapper_executable': os.access(local_program, os.X_OK) if empty_local else None,
                'session_contains_pane': pane in encoded,
                'session_contains_local_project': str(aproject) in encoded,
                'session_contains_remote_project': str(bproject) in encoded,
            }
            assert status == 200 and isinstance(current, dict), 'local saved pane status unavailable'
            if current.get('status') == 'not_running' and not empty_local:
                start_status, _, _ = ssh.http(aurl, 'POST', f'/api/v1/panes/{pane}/start', cookie=acookie)
                diagnostic['start_http'] = start_status
                assert start_status == 200, 'local saved pane could not be started'
                status, _, current = ssh.http(aurl, 'GET', f'/api/v1/panes/{pane}/status', cookie=acookie)
                diagnostic['after_start_http'] = status
                diagnostic['after_start_status'] = current.get('status') if isinstance(current, dict) else None
                diagnostic['after_start_run_id'] = current.get('run_id') if isinstance(current, dict) else None
            if empty_local:
                assert current.get('status') == 'not_running' and current.get('run_id') is None
                arun = None
            else:
                assert status == 200 and current.get('status') == 'running' and current.get('run_id') and current['run_id'] != brun
                try:
                    fixture.until(lambda: (aproject / 'received').exists())
                finally:
                    diagnostic['local_received_exists'] = (aproject / 'received').exists()
                    diagnostic['remote_received_exists'] = (bproject / 'received').exists()
                arun = current['run_id']
            metadata.update(pane=pane, local_run=arun, remote_run=brun, nonces=nonces,
                            machine=catalog['machines'][0]['id'])
            ssh.until(lambda: any(trace.roundtrip for trace in peer.traces) or peer.errors, 22)
            assert not peer.errors, peer.errors
            title = 'soda-machine-' + secrets.token_hex(8)
            wrapper = caller_wrapper(root, 'kitty', [str(soda), '--state-dir', str(astate)]
                                     if os.environ.get('SODA_TEST_TUI_MACHINE_STATE_DIR') == '1' else [str(soda)])
            wrapper_source = wrapper.read_text()
            assert wrapper_source.count('result=subprocess.run(') == 1
            assert wrapper_source.count("(root/'caller-exit').write_text") == 1
            wrapper_source = wrapper_source.replace('result=subprocess.run(',
                'import termios\ncaller_tty_before=termios.tcgetattr(0)\nresult=subprocess.run(', 1)
            wrapper_source = wrapper_source.replace("(root/'caller-exit').write_text",
                "(root/'caller-tty-restored').write_text(str(termios.tcgetattr(0) == caller_tty_before))\n"
                "(root/'caller-exit').write_text", 1)
            wrapper.write_text(wrapper_source)
            sock = root / 'kitty.sock'
            child_env = terminal_environment(display, root, XDG_STATE_HOME=str(xdg), TMPDIR=str(root),
                                             PATH=aenv['PATH'], SODA_TEST_SSH_CONFIG=str(peer.config))
            args = [str(kitty), '--config', 'NONE', '-o', 'linux_display_server=x11',
                    '-o', 'confirm_os_window_close=0', '-o', 'allow_remote_control=yes',
                    '--listen-on', 'unix:' + str(sock), '--title', title, str(wrapper)]
            with (evidence / 'kitty.log').open('wb') as log:
                child = subprocess.Popen(args, cwd=root, env=child_env, stdout=log, stderr=log)
                stack.callback(terminate, child)
                def save_terminal_end():
                    metadata['kitty_exit'] = child.poll()
                    if (root / 'caller-exit').exists():
                        metadata['soda_exit'] = (root / 'caller-exit').read_text().strip()
                    if (root / 'caller-tty-restored').exists():
                        metadata['tty_restored'] = (root / 'caller-tty-restored').read_text() == 'True'
                    try:
                        capture(evidence / 'last-screen.png')
                    except Exception as error:
                        metadata['last_screen_error'] = type(error).__name__
                stack.callback(save_terminal_end)
                fixture.until(lambda: (root / 'caller-ready').exists(), timeout=10)
                window = focus_window(title)
                geometry = subprocess.run(['xwininfo', '-id', hex(window)], env=child_env,
                                          capture_output=True, text=True, check=True).stdout
                width = re.search(r'^\s*Width:\s*(\d+)\s*$', geometry, re.MULTILINE)
                height = re.search(r'^\s*Height:\s*(\d+)\s*$', geometry, re.MULTILINE)
                assert width and height, 'initial Kitty window geometry unavailable'
                initial_size = (int(width.group(1)), int(height.group(1)))
                metadata['initial_window_size'] = initial_size
                (root / 'caller-go').touch()

                def screen():
                    result = subprocess.run([str(kitty), '@', '--to', 'unix:' + str(sock), 'get-text'],
                                            env=child_env, capture_output=True, text=True, timeout=5)
                    return result.stdout if result.returncode == 0 else ''

                def observed(label, predicate, timeout=20):
                    last = ['']
                    def ready():
                        last[0] = screen()
                        return predicate(last[0])
                    fixture.until(ready, timeout=timeout)
                    (evidence / (label + '.txt')).write_text(last[0])
                    capture(evidence / (label + '.png'))
                    events.append({'event': label, 'time': time.monotonic()})
                    return last[0]

                def fence(project, key, label):
                    path = project / 'received'
                    before = path.read_bytes()
                    deadline = time.monotonic() + 10
                    while time.monotonic() < deadline:
                        press(ord(key))
                        time.sleep(.05)
                        if path.read_bytes().count(key.encode()) > before.count(key.encode()):
                            events.append({'event': label, 'time': time.monotonic()})
                            return
                    raise AssertionError(label + ': PTY receipt fence timed out')

                def open_picker():
                    press(ord('b'), control=True)
                    press(ord('m'))
                    return observed('machine-list-' + str(len(events)), lambda s: 'Machine / arrows select / Enter / Esc' in s)

                def wait_b_online(previous_connection=None):
                    # Fixture readiness only; Kitty remains the UI oracle.
                    found = [None]
                    def online():
                        status, _, value = ssh.http(aurl, 'GET', '/api/v1/machines', cookie=acookie)
                        if status != 200 or not isinstance(value, dict):
                            return False
                        found[0] = next((row for row in value.get('machines', [])
                                         if row.get('id') == catalog['machines'][0]['id'] and
                                         row.get('status') == 'online' and row.get('connection_id') and
                                         row.get('connection_id') != previous_connection and
                                         row.get('peer_instance_id')), None)
                        return found[0] is not None
                    ssh.until(online, 22)
                    return found[0]

                def select_b():
                    wait_b_online()
                    open_picker()
                    press(DOWN)
                    observed('machine-B-selected-' + str(len(events)), lambda s: '> private native B' in s)
                    press(ENTER)
                    for stage in ('Workspace', 'Tab', 'Pane'):
                        observed(stage.lower() + '-' + str(len(events)), lambda s: stage + ' / arrows select / Enter / Esc' in s)
                        press(ENTER)
                    observed('remote-' + str(len(events)), lambda s: nonces[1] in s and 'private native B' in s)
                    pixels(evidence, 'remote-blue-' + str(len(events)), (0, 0, 255))
                    fence(bproject, 'g', 'remote-ready')

                def finish(expected_url, expected_cookie, expected_run):
                    press(ord('b'), control=True)
                    press(ord('q'))
                    fixture.until(lambda: (root / 'caller-exit').exists(), timeout=12)
                    assert (root / 'caller-exit').read_text() == '0'
                    metadata['tty_restored'] = (root / 'caller-tty-restored').read_text() == 'True'
                    assert metadata['tty_restored'], 'caller TTY settings were not restored'
                    pixels(evidence, 'caller-restored', (255, 0, 0))
                    pixels(evidence, 'caller-restored-green', (0, 255, 0))
                    status, _, current = ssh.http(expected_url, 'GET', f'/api/v1/panes/{pane}/status', cookie=expected_cookie)
                    assert status == 200 and current['run_id'] == expected_run
                    events.append({'event': 'caller-restored-and-B-running', 'time': time.monotonic()})

                if empty_local:
                    observed('empty-local', lambda s: 'no running pane' in s and 'Local' in s)
                    assert not (aproject / 'received').exists()
                    select_b()
                    open_picker()
                    press(ENTER)
                    observed('empty-local-restored', lambda s: 'no running pane' in s and 'Local' in s)
                    assert not (aproject / 'received').exists()
                    select_b()
                    local_program.chmod(0o700)
                    assert ssh.http(aurl, 'POST', f'/api/v1/panes/{pane}/start', cookie=acookie)[0] == 200
                    status, _, new_local = ssh.http(aurl, 'GET', f'/api/v1/panes/{pane}/status', cookie=acookie)
                    assert status == 200 and new_local['run_id'] != arun
                    metadata['new_local_run'] = new_local['run_id']
                    fixture.until(lambda: (aproject / 'received').exists())
                    local_before = (aproject / 'received').read_bytes()
                    open_picker()
                    press(ENTER)
                    # A changed since it was saved empty; it must not take
                    # input until the user explicitly chooses the new run.
                    observed('empty-local-changed', lambda s: 'Workspace / arrows select / Enter / Esc' in s)
                    press(ord('x'))
                    time.sleep(.5)
                    assert (aproject / 'received').read_bytes() == local_before
                    press(ENTER)
                    observed('new-local-tab', lambda s: 'Tab / arrows select / Enter / Esc' in s)
                    press(ENTER)
                    observed('new-local-pane', lambda s: 'Pane / arrows select / Enter / Esc' in s)
                    press(ENTER)
                    observed('new-local-selected', lambda s: nonces[0] in s)
                    fence(aproject, 'j', 'new-local-input')
                    finish(burl, bcookie, brun)
                    return

                observed('local-initial', lambda s: nonces[0] in s)
                pixels(evidence, 'local-red', (255, 0, 0))
                fence(aproject, 'g', 'local-ready')
                if os.environ.get('SODA_TEST_TUI_MACHINE_SMOKE_ONLY') == '1':
                    select_b()
                    finish(burl, bcookie, brun)
                    return
                before_a = (aproject / 'received').read_bytes()
                before_b = (bproject / 'received').read_bytes()
                clipboard_dir = astate / 'clipboard-images'
                clipboard_before = sorted(str(p.relative_to(astate)) for p in clipboard_dir.rglob('*')) if clipboard_dir.exists() else []
                open_picker()
                press(ord('x'))
                press(ESC)
                observed('cancel-local', lambda s: nonces[0] in s)
                fence(aproject, 'j', 'cancel-fence')
                assert b'x' not in (aproject / 'received').read_bytes()[len(before_a):]
                assert (bproject / 'received').read_bytes() == before_b
                open_picker()
                press(DOWN)
                press(DOWN)
                observed('disabled-row', lambda s: '> disabled-00' in s)
                press(ENTER)
                observed('disabled-rejected', lambda s: 'Enter / Esc / unavailable' in s)
                press(ESC)
                observed('disabled-cancel', lambda s: nonces[0] in s)
                fence(aproject, 'i', 'disabled-cancel-input')
                if os.environ.get('SODA_TEST_TUI_MACHINE_CANCEL') == '1':
                    open_picker()
                    press(DOWN)
                    observed('cancel-machine-B-selected', lambda s: '> private native B' in s)
                    press(ENTER)
                    for stage in ('Workspace', 'Tab'):
                        observed('cancel-' + stage, lambda s: stage + ' / arrows select / Enter / Esc' in s)
                        press(ENTER)
                    observed('cancel-Pane', lambda s: 'Pane / arrows select / Enter / Esc' in s)
                    waiting, release_candidate = threading.Event(), threading.Event()
                    def hold_candidate(direction, kind, channel, payload):
                        if direction == 'b' and kind == 11 and not waiting.is_set():
                            waiting.set()
                            if not release_candidate.wait(20):
                                raise AssertionError('candidate gate timeout')
                    local_before = (aproject / 'received').read_bytes()
                    remote_before = (bproject / 'received').read_bytes()
                    peer.frame_hook = hold_candidate
                    try:
                        press(ENTER)
                        assert waiting.wait(15), 'real candidate channel did not reach gate'
                        press(ord('x'))
                        press(ESC)
                        observed('cancel-accepted-while-held', lambda s: nonces[0] in s, 15)
                    finally:
                        release_candidate.set()
                        peer.frame_hook = None
                    observed('cancel-during-switch', lambda s: nonces[0] in s)
                    fence(aproject, 'u', 'cancel-switch-fence')
                    assert b'x' not in (aproject / 'received').read_bytes()[len(local_before):]
                    assert (bproject / 'received').read_bytes() == remote_before
                    finish(burl, bcookie, brun)
                    return
                select_b()
                assert (aproject / 'received').read_bytes().startswith(before_a)
                if os.environ.get('SODA_TEST_TUI_MACHINE_CANCEL_RECONNECT') == '1':
                    # Allow the completed PTY input fence to settle before
                    # cutting transport; no input reply is deliberately held.
                    time.sleep(.3)
                    before_row = wait_b_online()
                    local_before = (aproject / 'received').read_bytes()
                    remote_before = (bproject / 'received').read_bytes()
                    trace_count = len(peer.traces)
                    open_picker()
                    press(ord('x'))
                    peer.transports[-1].close()
                    ssh.until(lambda: len(peer.traces) > trace_count and peer.traces[-1].roundtrip, 22)
                    after_row = wait_b_online(before_row['connection_id'])
                    status, _, current = ssh.http(burl, 'GET', f'/api/v1/panes/{pane}/status', cookie=bcookie)
                    metadata['picker_transport_recovery'] = {
                        'before_peer': before_row['peer_instance_id'],
                        'after_peer': after_row['peer_instance_id'],
                        'before_connection': before_row['connection_id'],
                        'after_connection': after_row['connection_id'],
                        'before_run': brun,
                        'after_run': current.get('run_id') if isinstance(current, dict) else None,
                    }
                    assert before_row['peer_instance_id'] == after_row['peer_instance_id'] == instance
                    assert before_row['connection_id'] != after_row['connection_id']
                    assert status == 200 and current['run_id'] == brun
                    observed('picker-during-reconnect', lambda s: 'Machine / arrows select / Enter / Esc' in s)
                    assert (aproject / 'received').read_bytes() == local_before
                    assert (bproject / 'received').read_bytes() == remote_before
                    press(ESC)
                    observed('picker-reconnected-remote', lambda s: nonces[1] in s and 'private native B' in s, 25)
                    pixels(evidence, 'picker-reconnected-blue', (0, 0, 255))
                    fence(bproject, 'j', 'picker-reconnected-input')
                    assert (aproject / 'received').read_bytes() == local_before
                    assert b'x' not in (bproject / 'received').read_bytes()[len(remote_before):]
                    finish(burl, bcookie, brun)
                    return
                if os.environ.get('SODA_TEST_TUI_MACHINE_FAULTS') == '1':
                    # Delay a real B-to-A channel frame after submitting an
                    # input, then cut the transport once B's PTY confirms it.
                    # No reply is forged; the old queued input must not replay.
                    held, release_reply = threading.Event(), threading.Event()
                    request = {}
                    def hold_reply(direction, kind, channel, payload):
                        if kind != 11:
                            return
                        packet = websocket_json(payload)
                        if packet is None:
                            return
                        if direction == 'a' and packet.get('method') == 'pane_input':
                            request.update(id=packet.get('id'), channel=channel)
                        if (direction == 'b' and channel == request.get('channel') and
                                packet.get('id') == request.get('id') and 'id' in request and not held.is_set()):
                            held.set()
                            if not release_reply.wait(20):
                                raise AssertionError('input response gate timeout')
                    baseline = (bproject / 'received').read_bytes()
                    peer.frame_hook = hold_reply
                    try:
                        press(ord('y'))
                        fixture.until(lambda: (bproject / 'received').read_bytes().count(b'y') > baseline.count(b'y'), timeout=10)
                        assert held.wait(10), 'actual response was not held'
                        press(ord('x'))
                        peer.transports[-1].close()
                    finally:
                        release_reply.set()
                        peer.frame_hook = None
                    observed('input-result-unknown', lambda s: 'input outcome unknown; select again' in s, 25)
                    open_picker()
                    press(ENTER)
                    observed('unknown-return-local', lambda s: nonces[0] in s)
                    fence(aproject, 'k', 'unknown-local-input')
                    select_b()
                    fence(bproject, 'j', 'unknown-reselected')
                    received = (bproject / 'received').read_bytes()[len(baseline):]
                    assert received.count(b'y') == 1 and b'x' not in received, 'unknown or queued input was replayed'

                    def machine_command(*args):
                        return ssh.cli_command(aurl, acookie, ['machine', *args])
                    def update_machine(verb):
                        current_catalog = machine_command('list')
                        op = str(uuid.uuid4())
                        reference = ['--runtime-id', current_catalog['runtime_id'], '--operation-id', op]
                        machine_command(verb, catalog['machines'][0]['id'], *reference,
                                        '--expected-revision', current_catalog['revision'])
                        result = [None]
                        def done():
                            result[0] = machine_command('status', *reference)
                            return result[0]['status'] in ('succeeded', 'failed', 'cancelled', 'unknown')
                        ssh.until(done, 18)
                        assert result[0]['status'] == 'succeeded'
                    generation_before = next(row['profile_generation'] for row in machine_command('list')['machines']
                                             if row['id'] == catalog['machines'][0]['id'])
                    update_machine('disable')
                    observed('disabled-live-machine', lambda s: 'connection unavailable; select again' in s or 'machine changed; select again' in s, 25)
                    open_picker()
                    press(ENTER)
                    observed('disabled-return-local', lambda s: nonces[0] in s)
                    fence(aproject, 'l', 'disabled-return-input')
                    update_machine('enable')
                    enabled = next(row for row in machine_command('list')['machines']
                                   if row['id'] == catalog['machines'][0]['id'])
                    metadata['profile_generations'] = [generation_before, enabled['profile_generation']]
                    assert enabled['profile_generation'] != generation_before
                    select_b()
                    finish(burl, bcookie, brun)
                    return
                before_a = (aproject / 'received').read_bytes()
                before_b = (bproject / 'received').read_bytes()
                type_unicode('界', lambda: '界'.encode() in (bproject / 'received').read_bytes()[len(before_b):])
                fence(bproject, 'w', 'unicode-key-receipt')
                # X11 clipboard and Ctrl+Shift+V exercise Kitty's real paste
                # path, including UTF-8, rather than injecting PTY bytes.
                # Lowercase bytes trigger the PTY fixture's drawing commands.
                pasted = 'PASTE-日本語-' + secrets.token_hex(4).upper()
                subprocess.run(['xclip', '-selection', 'clipboard'], input=pasted.encode(),
                               env=child_env, check=True, timeout=5)
                press(ord('v'), control=True, shift=True)
                fixture.until(lambda: pasted.encode() in (bproject / 'received').read_bytes(), timeout=10)
                fence(bproject, 'u', 'paste-receipt')  # Receipt without changing the image.
                assert (aproject / 'received').read_bytes() == before_a
                events.append({'event': 'utf8-paste', 'value': pasted, 'time': time.monotonic()})
                before_b = (bproject / 'received').read_bytes()
                # Unsupported remote helpers must stop before touching A.
                press(ord('b'), control=True)
                press(ord('g'), shift=True)
                observed('remote-helper-rejected', lambda s: 'unavailable on remote machine' in s)
                subprocess.run(['xclip', '-selection', 'clipboard', '-t', 'image/png'], input=red_png(),
                               env=child_env, check=True, timeout=5)
                press(ord('v'), control=True)
                observed('remote-image-rejected', lambda s: 'image paste unavailable on remote machine' in s)
                fence(bproject, 'j', 'remote-after-unsupported')
                assert (aproject / 'received').read_bytes() == before_a
                assert b'/' not in (bproject / 'received').read_bytes()[len(before_b):]
                clipboard_after = sorted(str(p.relative_to(astate)) for p in clipboard_dir.rglob('*')) if clipboard_dir.exists() else []
                assert clipboard_after == clipboard_before, 'remote image paste changed local storage'

                # Hold B's next real Hello, leaving the physical link down
                # while the user returns to the original live A run.
                offline_seen, offline_release = threading.Event(), threading.Event()
                def hold_offline(direction, kind, channel, payload):
                    if direction == 'b' and kind == 3:
                        offline_seen.set()
                        if not offline_release.wait(20):
                            raise AssertionError('offline gate timeout')
                peer.frame_hook = hold_offline
                peer.transports[-1].close()
                try:
                    assert offline_seen.wait(20), 'offline reconnect did not reach real Hello'
                    open_picker()
                    press(ENTER)
                    observed('offline-return-local', lambda s: nonces[0] in s)
                    fence(aproject, 'k', 'offline-local-input')
                finally:
                    offline_release.set()
                    peer.frame_hook = None
                ssh.until(lambda: peer.traces[-1].roundtrip, 22)
                select_b()

                # Same peer and run: close only physical SSH transport.
                count = len(peer.traces)
                peer.transports[-1].close()
                ssh.until(lambda: len(peer.traces) > count and peer.traces[-1].roundtrip, 22)
                observed('same-run-reconnected', lambda s: nonces[1] in s, 25)
                fence(bproject, 'k', 'same-run-input')

                # Gate the new bridge Hello while only B's run is replaced.
                # It is still B's real Hello and the same server instance.
                hello_seen, release = threading.Event(), threading.Event()
                def gate(direction, kind, channel, payload):
                    if direction == 'b' and kind == 3:
                        hello_seen.set()
                        if not release.wait(20):
                            raise AssertionError('run-change gate timeout')
                peer.frame_hook = gate
                supervisor = WebSocket(burl, query_session(bcookie))
                stack.callback(supervisor.socket.close)
                supervisor.subscribe(pane, brun)
                # Drain and ACK the setup subscription, then fence ACK ordering
                # on the same WS. Kitty remains the UI oracle.
                wait_for_panel(supervisor, nonces[1] + '_AFTER')
                assert 'result' in supervisor.request(42, 'state_read'), 'supervisor ACK ordering fence failed'
                peer.transports[-1].close()
                try:
                    assert hello_seen.wait(20), 'new physical SSH did not reach Hello gate'
                    stop_status, _, stop_body = ssh.http(burl, 'POST', f'/api/v1/panes/{pane}/stop', cookie=bcookie,
                        extra_headers={'Soda-Connection-Id': supervisor.connection, 'Soda-Run-Id': brun})
                    error = stop_body.get('error') if isinstance(stop_body, dict) else None
                    code = error.get('code') if isinstance(error, dict) else None
                    metadata['remote_stop'] = {'http_status': stop_status,
                        'error_code': code if isinstance(code, str) and len(code) <= 80 and
                        all(ch.isascii() and (ch.isalnum() or ch == '_') for ch in code) else None}
                    assert stop_status == 200, 'remote pane stop failed'
                    assert ssh.http(burl, 'POST', f'/api/v1/panes/{pane}/start', cookie=bcookie)[0] == 200
                    status, _, new = ssh.http(burl, 'GET', f'/api/v1/panes/{pane}/status', cookie=bcookie)
                    assert status == 200 and new['run_id'] != brun
                    metadata['remote_replacement_run'] = new['run_id']
                    baseline = (bproject / 'received').read_bytes()
                finally:
                    release.set()
                    peer.frame_hook = None
                # Observe the disconnected/reselection screen before sending a
                # probe; it must not reach the new real PTY automatically.
                ssh.until(lambda: peer.traces[-1].roundtrip, 22)
                # The interval spans multiple normal reconnect attempts. On a
                # faulty binary accepting the replacement run, at least one
                # physical key reaches that run and invalidates this check.
                deadline = time.monotonic() + 5
                while time.monotonic() < deadline:
                    press(ord('x'))
                    time.sleep(.1)
                    assert (bproject / 'received').read_bytes() == baseline, 'new run received stale input'
                observed('run-changed', lambda s: 'run changed; select again' in s, 10)
                if os.environ.get('SODA_TEST_TUI_MACHINE_RUN_ONLY') != '1':
                    open_picker()
                    press(ENTER)  # local first row
                    observed('return-local', lambda s: nonces[0] in s)
                    pixels(evidence, 'returned-red', (255, 0, 0))
                    fence(aproject, 'k', 'returned-local-input')
                    select_b()
                    # Restart B itself, preserving its stored pane UUID but
                    # changing its server instance and naturally generated run.
                    replacement_seen, replacement_release = threading.Event(), threading.Event()
                    def hold_peer(direction, kind, channel, payload):
                        if direction == 'b' and kind == 3:
                            replacement_seen.set()
                            if not replacement_release.wait(25):
                                raise AssertionError('peer-change gate timeout')
                    peer.frame_hook = hold_peer
                    bserver.terminate()
                    bserver.wait(timeout=15)
                    try:
                        bserver2, burl2, _ = stack.enter_context(ssh.server(bstate, env, root))
                        bcookie2 = login(burl2, btoken)
                        new_instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
                        assert new_instance != instance
                        peer.instance = new_instance
                        metadata['replacement_peer'] = new_instance
                        status, _, after_restart = ssh.http(burl2, 'GET', f'/api/v1/panes/{pane}/status', cookie=bcookie2)
                        if status == 200 and after_restart.get('status') == 'not_running':
                            start_status, _, _ = ssh.http(burl2, 'POST', f'/api/v1/panes/{pane}/start', cookie=bcookie2)
                            metadata['replacement_peer_start_http'] = start_status
                            assert start_status == 200
                            status, _, after_restart = ssh.http(burl2, 'GET', f'/api/v1/panes/{pane}/status', cookie=bcookie2)
                        assert status == 200 and after_restart['status'] == 'running' and after_restart['run_id'] and after_restart['run_id'] != new['run_id']
                        metadata['restart_run'] = after_restart['run_id']
                        assert replacement_seen.wait(22), 'replacement peer did not reach Hello'
                        restarted_before = (bproject / 'received').read_bytes()
                    finally:
                        replacement_release.set()
                        peer.frame_hook = None
                    ssh.until(lambda: peer.traces[-1].roundtrip, 22)
                    for _ in range(30):
                        press(ord('x'))
                        time.sleep(.1)
                        assert (bproject / 'received').read_bytes() == restarted_before, 'replacement peer received input without selection'
                    observed('peer-changed', lambda s: 'machine changed; select again' in s)
                    open_picker()
                    press(ENTER)
                    observed('peer-changed-return-local', lambda s: nonces[0] in s)
                    fence(aproject, 'z', 'peer-changed-local-input')
                    burl, bcookie, new = burl2, bcookie2, after_restart
                    # Small viewport must remain navigable and Esc cancels.
                    resize_window(window, 400, 150)
                    open_picker()
                    for _ in range(15):
                        press(DOWN)
                    observed('small-page-last', lambda s: 'disabled-13' in s)
                    for _ in range(15):
                        press(UP)
                    press(ESC)
                    observed('small-cancel', lambda s: nonces[0] in s)
                    fence(aproject, 'l', 'small-cancel-input')
                    resize_window(window, *initial_size)
                    observed('restored-size-local', lambda s: nonces[0] in s)
                    fence(aproject, 'v', 'restored-size-local-input')
                finish(burl, bcookie, new['run_id'])
    except BaseException as error:
        metadata['failure'] = repr(error)
        raise
    finally:
        metadata['events'] = events
        metadata.setdefault('pty_input_hex', [])
        (evidence / 'observations.json').write_text(json.dumps(metadata, indent=2) + '\n')


if __name__ == '__main__':
    run_isolated_ime(main, 2)
