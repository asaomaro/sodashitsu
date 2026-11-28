#!/usr/bin/python3
"""Normal soda scrollback via real Kitty, PTYs, OpenSSH and soda bridge.

Kitty get-text and screenshots observe the user's display; xclip reads the
outer clipboard, and independent files record the actual inner PTY input.
STATE_DIR=1 chooses the explicit normal entry. DENY=1 tests denied OSC 52.
SIGNAL=1 tests caller restoration after SIGTERM. Prefix each with
SODA_TEST_TUI_SCROLLBACK_. Evidence excludes credentials.
"""
from contextlib import ExitStack
import ctypes as c
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import shlex
import signal
import struct
import subprocess
import sys
import tempfile
import termios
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
    evidence_root = required_path('SODA_TEST_TUI_SCROLLBACK_LOGDIR', directory=True)
    evidence = evidence_root / ('scrollback-' + secrets.token_hex(12))
    evidence.mkdir(mode=0o700)
    print('scrollback evidence:', evidence, flush=True)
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
            program = ROOT / 'scripts/terminal_scrollback_fixture.py'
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
            empty_local = False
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
                                     if os.environ.get('SODA_TEST_TUI_SCROLLBACK_STATE_DIR') == '1' else [str(soda)])
            wrapper_source = wrapper.read_text()
            assert wrapper_source.count('result=subprocess.run(') == 1
            assert wrapper_source.count("(root/'caller-exit').write_text") == 1
            probe = '''import select, termios, tty, time
def modes():
    before=termios.tcgetattr(0)
    try:
        tty.setraw(0)
        os.write(1, b''.join(('\\x1b[?%d$p' % n).encode() for n in (9,1000,1001,1002,1003,1005,1006,1015,1016)))
        data=b''
        end=time.monotonic()+2
        while time.monotonic()<end and data.count(b'$y')<9:
            if select.select([0],[],[],.05)[0]: data+=os.read(0,1024)
        return data
    finally: termios.tcsetattr(0, termios.TCSANOW, before)
os.write(1,b'\\x1b[?1002h\\x1b[?1016h')
(root/'modes-before').write_bytes(modes())
'''
            proxy = '''import errno, fcntl, json, pty, sys, types
sys.path.insert(0, __SCRIPT_ROOT__)
from terminal_return_fence import ReturnTrace

def proxy(command):
    master, slave=pty.openpty()
    original=termios.tcgetattr(0)
    termios.tcsetattr(slave, termios.TCSANOW, original)
    def size():
        fcntl.ioctl(slave, termios.TIOCSWINSZ, fcntl.ioctl(0, termios.TIOCGWINSZ, bytes(8)))
    size()
    import signal
    signal.signal(signal.SIGWINCH, lambda *_: size())
    def controlling_tty():
        os.setsid()
        fcntl.ioctl(slave, termios.TIOCSCTTY, 0)
    child=subprocess.Popen(command, stdin=slave, stdout=slave, stderr=slave,
                           close_fds=True, preexec_fn=controlling_tty)
    (root/'soda-pid').write_text(str(child.pid))
    tty.setraw(0)
    os.set_blocking(master, False)
    os.set_blocking(slave, False)
    trace=None
    trace_requested=False
    reported_armed=False
    try:
        while True:
            # The tracer alone owns waitpid while attached. In particular,
            # never let Popen.poll() consume one of its ptrace stops.
            if trace is None or not trace.active:
                if child.poll() is not None:
                    break
            if (trace is None or not trace.active) and (root/'query-active').exists():
                (root/'active-modes').write_bytes(modes())
                (root/'query-active').unlink()
            if (root/'trace-request').exists() and trace is None:
                trace_requested=True
                request=json.loads((root/'trace-request').read_text())
                (root/'trace-request').unlink()
                trace=ReturnTrace(child,master,slave,bytes.fromhex(request['old_hex']),
                                  bytes.fromhex(request['fresh_hex']),Path(command[0]),
                                  Path(__TRACE_EVIDENCE__))
                trace.start()
            if trace is not None and trace.active:
                trace.tick()
            if trace is not None:
                if trace.error:
                    (root/'trace-error').write_text(str(trace.error))
                    raise RuntimeError('return trace failed: '+str(trace.error))
                if trace.armed and not reported_armed:
                    (root/'trace-armed').touch()
                    reported_armed=True
                if trace.done and not (root/'trace-done').exists():
                    (root/'trace-done').touch()
            ready,_,_=select.select([0,master],[],[],0 if trace is not None and trace.active else .01)
            if 0 in ready:
                data=os.read(0,8192)
                if data: os.write(master,data)
            if master in ready:
                try: data=os.read(master,65536)
                except (BlockingIOError,OSError): data=b''
                if data: os.write(1,data)
        code=child.wait()
        (root/'product-tty-restored').write_text(str(termios.tcgetattr(slave) == original))
        os.close(slave)
        slave=None
        deadline=time.monotonic()+3
        while time.monotonic()<deadline:
            if not select.select([master],[],[],.05)[0]: continue
            try: data=os.read(master,65536)
            except BlockingIOError: continue
            except OSError as error:
                if error.errno == errno.EIO: break
                raise
            if not data: break
            os.write(1,data)
        else:
            raise RuntimeError('outer PTY did not reach EOF after child exit')
        return types.SimpleNamespace(returncode=code)
    except BaseException as error:
        if trace_requested and not (root/'trace-error').exists():
            (root/'trace-error').write_text(str(error))
        raise
    finally:
        try:
            if trace is not None: trace.close()
        finally:
            termios.tcsetattr(0,termios.TCSANOW,original)
            os.close(master)
            if slave is not None: os.close(slave)
'''.replace('__SCRIPT_ROOT__', repr(str(ROOT / 'scripts'))).replace(
                '__TRACE_EVIDENCE__', repr(str(evidence / 'return-trace.json')))
            wrapper_source = wrapper_source.replace('result=subprocess.run(',
                probe + proxy + 'caller_tty_before=termios.tcgetattr(0)\nresult=proxy(', 1)
            wrapper_source = wrapper_source.replace("(root/'caller-exit').write_text",
                "(root/'caller-tty-restored').write_text(str(termios.tcgetattr(0) == caller_tty_before))\n"
                "(root/'modes-after').write_bytes(modes())\n"
                "(root/'caller-exit').write_text", 1)
            wrapper.write_text(wrapper_source)
            sock = root / 'kitty.sock'
            child_env = terminal_environment(display, root, XDG_STATE_HOME=str(xdg), TMPDIR=str(root),
                                             PATH=aenv['PATH'], SODA_TEST_SSH_CONFIG=str(peer.config))
            args = [str(kitty), '--config', 'NONE', '-o', 'linux_display_server=x11',
                    '-o', 'confirm_os_window_close=0', '-o', 'allow_remote_control=yes',
                    '-o', 'font_size=10',
                    '-o', ('clipboard_control=read-clipboard' if os.environ.get('SODA_TEST_TUI_SCROLLBACK_DENY') == '1'
                           else 'clipboard_control=write-clipboard write-primary'),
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
                    if (root / 'product-tty-restored').exists():
                        metadata['product_tty_restored'] = (root / 'product-tty-restored').read_text() == 'True'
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

                def ansi_screen():
                    return subprocess.run([str(kitty), '@', '--to', 'unix:' + str(sock), 'get-text', '--ansi'],
                                          env=child_env, capture_output=True, check=True, timeout=5).stdout

                def ansi_changed(previous, label):
                    current = [b'']
                    def changed():
                        current[0] = ansi_screen()
                        return current[0] != previous and 'COPY' in screen()
                    fixture.until(changed, timeout=10)
                    (evidence / (label + '.ansi')).write_bytes(current[0])
                    events.append({'event': label, 'time': time.monotonic()})
                    return current[0]

                def inverted_text(data):
                    text = data.decode('utf-8')
                    inverse = False
                    selected = []
                    offset = 0
                    for match in re.finditer(r'\x1b\[([0-9;:]*)m', text):
                        if inverse:
                            selected.append(text[offset:match.start()])
                        params = match.group(1).split(';')
                        for param in params:
                            if param in ('', '0', '27'):
                                inverse = False
                            elif param == '7':
                                inverse = True
                        offset = match.end()
                    if inverse:
                        selected.append(text[offset:])
                    return ''.join(selected)

                def selected_history(target, label):
                    browse()
                    press(ord('/'))
                    text_keys(target)
                    observed(label + '-search-draft', lambda s: ' /' + target in s)
                    press(ENTER)
                    selected = [b'']
                    def highlighted():
                        selected[0] = ansi_screen()
                        return target[1:-1] in inverted_text(selected[0])
                    fixture.until(highlighted, timeout=10)
                    (evidence / (label + '-selection.ansi')).write_bytes(selected[0])
                    capture(evidence / (label + '-selection.png'))

                def quit_browse(label):
                    press(ord('q'))
                    observed(label, lambda s: 'COPY' not in s)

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
                    metadata['product_tty_restored'] = (root / 'product-tty-restored').read_text() == 'True'
                    assert metadata['product_tty_restored'], 'product TTY settings were not restored'
                    before_modes = (root / 'modes-before').read_bytes()
                    after_modes = (root / 'modes-after').read_bytes()
                    def mode_set(data):
                        return {int(n): int(v) for n, v in re.findall(rb'\x1b\[\?(\d+);(\d+)\$y', data)}
                    assert len(mode_set(before_modes)) == 9, 'incomplete Kitty mode baseline'
                    assert mode_set(before_modes).get(1002) == 1 and mode_set(before_modes).get(1016) == 1, 'Kitty baseline mouse modes unavailable'
                    assert mode_set(before_modes) == mode_set(after_modes), 'Kitty mouse mode set was not restored'
                    metadata['mouse_modes_before'] = mode_set(before_modes)
                    metadata['mouse_modes_after'] = mode_set(after_modes)
                    pixels(evidence, 'caller-restored', (255, 0, 0))
                    pixels(evidence, 'caller-restored-green', (0, 255, 0))
                    status, _, current = ssh.http(expected_url, 'GET', f'/api/v1/panes/{pane}/status', cookie=expected_cookie)
                    assert status == 200 and current['run_id'] == expected_run
                    events.append({'event': 'caller-restored-and-B-running', 'time': time.monotonic()})

                def issue(project, name):
                    completed = project / 'completed'
                    if completed.exists():
                        completed.unlink()
                    temporary = project / 'command.tmp'
                    temporary.write_text(name)
                    temporary.replace(project / 'command')
                    fixture.until(lambda: completed.exists() and completed.read_text() == name, timeout=30)

                def clipboard(value=None):
                    args = ['xclip', '-selection', 'clipboard']
                    if value is None:
                        return subprocess.run(args + ['-o'], env=child_env, capture_output=True, check=True, timeout=5).stdout
                    subprocess.run(args + ['-i'], env=child_env, input=value, check=True, timeout=5)
                    fixture.until(lambda: clipboard() == value, timeout=5)

                def text_keys(value):
                    for character in value:
                        if character == '_':
                            press(ord('-'), shift=True)
                        elif character.isupper():
                            press(ord(character.lower()), shift=True)
                        else:
                            press(ord(character))
                        time.sleep(.015)

                def browse():
                    press(ord('b'), control=True)
                    press(ord('['))
                    observed('browse-' + str(len(events)), lambda s: 'COPY' in s)

                def mouse(button, x_fraction, y_fraction, end=None,
                          after_down=None, after_move=None, after_release=None):
                    geometry = subprocess.run(['xwininfo', '-id', hex(window)], env=child_env,
                                              capture_output=True, text=True, check=True).stdout
                    def number(label):
                        match = re.search(r'^\s*' + re.escape(label) + r':\s*(-?\d+)', geometry, re.MULTILINE)
                        assert match, label
                        return int(match.group(1))
                    left, top = number('Absolute upper-left X'), number('Absolute upper-left Y')
                    width, height = number('Width'), number('Height')
                    x, xt = c.CDLL('libX11.so.6'), c.CDLL('libXtst.so.6')
                    x.XOpenDisplay.argtypes, x.XOpenDisplay.restype = [c.c_char_p], c.c_void_p
                    x.XSync.argtypes, x.XCloseDisplay.argtypes = [c.c_void_p, c.c_int], [c.c_void_p]
                    xt.XTestFakeMotionEvent.argtypes = [c.c_void_p, c.c_int, c.c_int, c.c_int, c.c_ulong]
                    xt.XTestFakeButtonEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
                    display_ptr = x.XOpenDisplay(None)
                    assert display_ptr
                    try:
                        def move(pos):
                            assert xt.XTestFakeMotionEvent(display_ptr, -1, left + int(width * pos[0]), top + int(height * pos[1]), 0)
                            x.XSync(display_ptr, 0)
                        move((x_fraction, y_fraction))
                        assert xt.XTestFakeButtonEvent(display_ptr, button, 1, 0)
                        x.XSync(display_ptr, 0)
                        if after_down:
                            after_down()
                        if end:
                            move(end)
                            if after_move:
                                after_move()
                        assert xt.XTestFakeButtonEvent(display_ptr, button, 0, 0)
                        x.XSync(display_ptr, 0)
                        if after_release:
                            after_release()
                    finally:
                        x.XCloseDisplay(display_ptr)

                def copied(expected, label):
                    try:
                        fixture.until(lambda: clipboard() == expected, timeout=8)
                    except Exception as error:
                        for suffix, get in (('.txt', lambda: screen().encode()), ('.ansi', ansi_screen)):
                            try:
                                (evidence / (label + '-failure' + suffix)).write_bytes(get())
                            except Exception:
                                pass
                        try:
                            capture(evidence / (label + '-failure.png'))
                        except Exception:
                            pass
                        try:
                            actual = clipboard()
                        except Exception:
                            actual = b'<clipboard unavailable>'
                        raise AssertionError(f'{label}: clipboard bytes mismatch: expected {expected!r}, got {actual!r}') from error
                    events.append({'event': label, 'clipboard_hex': expected.hex(), 'time': time.monotonic()})

                def search_copy(project, nonce, label):
                    sentinel = b'PRIVATE-SENTINEL'
                    clipboard(sentinel)
                    before = (project / 'received').read_bytes()
                    browse()
                    press(ord('/'))
                    text_keys(nonce + '_HISTORY_010')
                    press(ENTER)
                    observed(label + '-match', lambda s: nonce + '_HISTORY_010' in s)
                    press(ord('n'))
                    press(ord('n'), shift=True)
                    press(ord('y'))
                    if os.environ.get('SODA_TEST_TUI_SCROLLBACK_DENY') == '1':
                        time.sleep(.3)
                        assert clipboard() == sentinel, label + ': denied clipboard changed'
                        events.append({'event': label + '-denied', 'time': time.monotonic()})
                    else:
                        copied((nonce + '_HISTORY_010').encode(), label)
                    assert (project / 'received').read_bytes() == before, label + ': browsing leaked PTY input'
                    fence(project, 'z', label + '-live')

                observed('local-initial', lambda s: nonces[0] in s)
                pixels(evidence, 'local-image', (255, 0, 0))
                fence(aproject, 'g', 'local-ready')
                (root / 'query-active').touch()
                fixture.until(lambda: (root / 'active-modes').exists() and
                              (root / 'active-modes').read_bytes().count(b'$y') >= 9, timeout=5)
                active_modes = {int(n): int(v) for n, v in re.findall(
                    rb'\x1b\[\?(\d+);(\d+)\$y', (root / 'active-modes').read_bytes())}
                assert active_modes.get(1003) == 1 and active_modes.get(1006) == 1, 'Kitty active mouse modes not acquired'
                metadata['mouse_modes_active'] = active_modes
                if os.environ.get('SODA_TEST_TUI_SCROLLBACK_SIGNAL') == '1':
                    browse()
                    os.kill(int((root / 'soda-pid').read_text()), signal.SIGTERM)
                    fixture.until(lambda: (root / 'caller-exit').exists(), timeout=12)
                    assert (root / 'caller-tty-restored').read_text() == 'True', 'signal did not restore termios'
                    assert (root / 'product-tty-restored').read_text() == 'True', 'signal did not restore product termios'
                    def parsed_modes(path):
                        return {int(n): int(v) for n, v in re.findall(rb'\x1b\[\?(\d+);(\d+)\$y', path.read_bytes())}
                    assert len(parsed_modes(root / 'modes-before')) == 9
                    assert parsed_modes(root / 'modes-before') == parsed_modes(root / 'modes-after'), 'signal did not restore mouse modes'
                    status, _, current = ssh.http(aurl, 'GET', f'/api/v1/panes/{pane}/status', cookie=acookie)
                    assert status == 200 and current['run_id'] == arun and current['status'] == 'running'
                    return
                search_copy(aproject, nonces[0], 'local-search-copy')
                if os.environ.get('SODA_TEST_TUI_SCROLLBACK_DENY') == '1':
                    finish(aurl, acookie, arun)
                    return
                clipboard(b'PRIVATE-SENTINEL')
                browse()
                press(ord('y'))
                time.sleep(.2)
                assert clipboard() == b'PRIVATE-SENTINEL', 'empty selection changed clipboard'
                before_selection = ansi_screen()
                press(ord('v'))
                anchor = ansi_changed(before_selection, 'cancel-selection-start')
                press(ord('l'))
                selected = ansi_changed(anchor, 'cancel-selection-extended')
                press(ESC)
                ansi_changed(selected, 'cancel-selection-cleared')
                quit_browse('cancel-browse-closed')
                assert clipboard() == b'PRIVATE-SENTINEL', 'cancelled selection changed clipboard'
                fence(aproject, 'a', 'cancel-return')
                browse()
                press(ord('g'))
                observed('local-oldest', lambda s: nonces[0] + '_HISTORY_000' in s)
                press(0xff56)  # Page Down
                press(0xff55)  # Page Up
                press(ord('q'))
                fence(aproject, 'j', 'local-quit')
                before_mouse = (aproject / 'received').read_bytes()
                mouse(4, .5, .5)
                observed('local-wheel-browse', lambda s: 'COPY' in s)
                lines = screen().splitlines()
                local_row = next(i for i, line in enumerate(lines) if nonces[0] + '_HISTORY_' in line)
                local_col = lines[local_row].index(nonces[0])
                with open(f'/proc/{int((root / "soda-pid").read_text())}/fd/1', 'rb', buffering=0) as tty_fd:
                    local_rows, local_cols, _, _ = struct.unpack('HHHH', fcntl.ioctl(tty_fd, termios.TIOCGWINSZ, bytes(8)))
                local_start = ((local_col + .5) / local_cols, (local_row + .5) / local_rows)
                local_end = ((local_col + len(nonces[0]) - .5) / local_cols, (local_row + .5) / local_rows)
                def local_down():
                    observed('wheel-drag-anchor', lambda s: 'COPY' in s and nonces[0] + '_HISTORY_' in s)
                def local_move():
                    def selected():
                        data = ansi_screen()
                        if nonces[0][:-1] in inverted_text(data):
                            (evidence / 'wheel-drag-selected.ansi').write_bytes(data)
                            return True
                        return False
                    fixture.until(selected, timeout=10)
                    capture(evidence / 'wheel-drag-selected.png')
                def local_release():
                    observed('wheel-drag-released', lambda s: 'COPY' in s and nonces[0] + '_HISTORY_' in s)
                    (evidence / 'wheel-drag-released.ansi').write_bytes(ansi_screen())
                mouse(1, *local_start, end=local_end, after_down=local_down,
                      after_move=local_move, after_release=local_release)
                press(ESC)
                def local_cleared():
                    data = ansi_screen()
                    if nonces[0][:-1] not in inverted_text(data) and 'COPY' in screen():
                        (evidence / 'wheel-drag-cleared.ansi').write_bytes(data)
                        return True
                    return False
                fixture.until(local_cleared, timeout=10)
                quit_browse('wheel-browse-closed')
                fence(aproject, 'p', 'wheel-return')
                assert (aproject / 'received').read_bytes()[len(before_mouse):] == b'p', 'mouse browse leaked PTY input'
                resize_window(window, 640, 480)
                browse()
                press(0xff50)  # Home
                press(0xff57)  # End
                press(ord('q'))
                resize_window(window, *initial_size)
                fence(aproject, 'i', 'resize-return')
                clipboard(b'PRIVATE-SENTINEL')
                selected_history(nonces[0] + '_HISTORY_010', 'machine-origin')
                select_b()
                browse()
                press(ord('y'))
                observed('machine-selection-empty', lambda s: '選択がありません' in s)
                assert clipboard() == b'PRIVATE-SENTINEL', 'selection crossed machine boundary'
                quit_browse('machine-selection-browse-closed')
                fence(bproject, 'o', 'machine-selection-cleared')
                # Double click the displayed marker itself, using the actual
                # outer terminal cell dimensions instead of a WS projection.
                lines = screen().splitlines()
                marker_row = next(i for i, line in enumerate(lines) if nonces[1] + '_IMAGE' in line)
                marker_col = lines[marker_row].index(nonces[1] + '_IMAGE') + 2
                with open(f'/proc/{int((root / "soda-pid").read_text())}/fd/1', 'rb', buffering=0) as tty_fd:
                    rows, columns, _, _ = struct.unpack('HHHH', fcntl.ioctl(tty_fd, termios.TIOCGWINSZ, bytes(8)))
                clipboard(b'PRIVATE-SENTINEL')
                pos = ((marker_col + .5) / columns, (marker_row + .5) / rows)
                browse()
                first_click_at = time.monotonic()
                mouse(1, *pos)
                time.sleep(.05)  # User double-click interval, not a read-boundary assertion.
                second_click_at = time.monotonic()
                assert second_click_at - first_click_at < .35, 'double-click interval exceeded 350 ms'
                mouse(1, *pos)
                events.append({'event': 'remote-double-click-input', 'first': first_click_at,
                               'second': second_click_at})
                def double_selected():
                    data = ansi_screen()
                    # The browse cursor reverses the selected final cell a
                    # second time. Check the rest of the word and the full
                    # visible text separately.
                    if nonces[1] + '_IMAG' in inverted_text(data) and nonces[1] + '_IMAGE' in screen():
                        (evidence / 'remote-double-click-selected.ansi').write_bytes(data)
                        return True
                    return False
                fixture.until(double_selected, timeout=10)
                capture(evidence / 'remote-double-click-selected.png')
                press(ord('y'))
                copied((nonces[1] + '_IMAGE').encode(), 'remote-double-click')
                fence(bproject, 'e', 'double-click-return')
                start_col = lines[marker_row].index(nonces[1] + '_IMAGE')
                start = ((start_col + .5) / columns, (marker_row + .5) / rows)
                end = ((start_col + len(nonces[1] + '_IMAGE') - .5) / columns, (marker_row + .5) / rows)
                clipboard(b'PRIVATE-SENTINEL')
                drag_anchor = [None]
                def drag_down():
                    observed('remote-drag-start', lambda s: 'COPY' in s)
                    drag_anchor[0] = ansi_screen()
                def drag_move():
                    ansi_changed(drag_anchor[0], 'remote-drag-moved')
                    def drag_selected():
                        data = ansi_screen()
                        if '_IMAG' in inverted_text(data):
                            (evidence / 'remote-drag-selected.ansi').write_bytes(data)
                            return True
                        return False
                    fixture.until(drag_selected, timeout=10)
                def drag_release():
                    observed('remote-drag-released', lambda s: 'COPY' in s)
                    (evidence / 'remote-drag-released.ansi').write_bytes(ansi_screen())
                mouse(1, *start, end=end, after_down=drag_down,
                      after_move=drag_move, after_release=drag_release)
                press(ord('y'))
                copied((nonces[1] + '_IMAGE').encode(), 'remote-drag')
                fence(bproject, 'c', 'drag-return')
                browse()
                before_rail = screen()
                heading = re.search(r'COPY (\d+)/(\d+)', before_rail)
                assert heading, 'rail baseline position unavailable'
                old_top, total = map(int, heading.groups())
                assert old_top > 1, 'rail baseline is already at the oldest row'
                with open(f'/proc/{int((root / "soda-pid").read_text())}/fd/1', 'rb', buffering=0) as tty_fd:
                    rail_rows, rail_cols, _, _ = struct.unpack('HHHH', fcntl.ioctl(tty_fd, termios.TIOCGWINSZ, bytes(8)))
                assert rail_rows > 4 and rail_cols > 1
                # The rail occupies the final outer cell, independent of the
                # inner snapshot width. Aim at that cell's centre.
                mouse(1, (rail_cols - .5) / rail_cols, .2)
                def rail_scrolled(s):
                    position = re.search(r'COPY (\d+)/(\d+)', s)
                    return (position is not None and int(position.group(2)) == total and
                            int(position.group(1)) < old_top and nonce_history(s))
                def nonce_history(s):
                    return nonces[1] + '_HISTORY_' in s
                observed('remote-rail-scrolled', rail_scrolled)
                quit_browse('remote-rail-closed')
                fence(bproject, 'h', 'rail-return')
                search_copy(bproject, nonces[1], 'remote-search-copy')
                issue(bproject, 'mouse-on')
                time.sleep(.3)  # Allow the mode-only PTY update to be painted.
                before_mouse = (bproject / 'received').read_bytes()
                mouse(1, .5, .5)
                fixture.until(lambda: re.search(rb'\x1b\[<0;\d+;\d+M',
                    (bproject / 'received').read_bytes()[len(before_mouse):]) is not None, timeout=8)
                browse()
                before_mouse = (bproject / 'received').read_bytes()
                issue(bproject, 'mouse-off')
                mouse(4, .5, .5)
                mouse(1, .3, .5, end=(.5, .5))
                time.sleep(.2)
                assert (bproject / 'received').read_bytes() == before_mouse, 'mouse escaped browse ownership'
                press(ord('q'))
                fence(bproject, 'f', 'mouse-mode-return')
                clipboard(b'PRIVATE-SENTINEL')
                selected_history(nonces[1] + '_HISTORY_010', 'alternate-origin')
                issue(bproject, 'alternate')
                observed('remote-alternate', lambda s: nonces[1] + '_ALT' in s)
                browse()
                press(ord('y'))
                observed('alternate-selection-empty', lambda s: '選択がありません' in s)
                assert clipboard() == b'PRIVATE-SENTINEL', 'selection crossed buffer boundary'
                quit_browse('alternate-browse-closed')
                issue(bproject, 'normal')
                observed('remote-normal', lambda s: nonces[1] + '_NORMAL' in s)
                fence(bproject, 'd', 'alternate-return')
                # The row choice uses cursor movement alone, so a regression in
                # pad extraction cannot also hide the row from search.
                def copy_wrapped(name, marker, label, real_space):
                    issue(bproject, name)
                    observed(label + '-visible', lambda s: nonces[1] + marker in s and '界' in s)
                    columns = int((bproject / 'wrap-columns').read_text())
                    clipboard(b'PRIVATE-SENTINEL')
                    browse()
                    press(ord('g'))
                    observed(label + '-oldest', lambda s: re.search(r'COPY 1/\d+', s) is not None)
                    press(ord('g'), shift=True)
                    observed(label + '-bottom', lambda s: nonces[1] + marker in s and '界' in s and 'COPY' in s)
                    before = ansi_screen()
                    (evidence / (label + '-bottom.ansi')).write_bytes(before)
                    press(ord('k'))
                    last_line = ansi_changed(before, label + '-last-line')
                    press(ord('v'), shift=True)
                    ansi_changed(last_line, label + '-line-anchor')
                    press(ord('k'))
                    def both_lines_selected():
                        data = ansi_screen()
                        highlighted = inverted_text(data)
                        if 'xxxx' in highlighted and '界' in highlighted:
                            (evidence / (label + '-selected.ansi')).write_bytes(data)
                            return True
                        return False
                    fixture.until(both_lines_selected, timeout=10)
                    capture(evidence / (label + '-selected.png'))
                    press(ord('y'))
                    copied(b'x' * (columns - 1) + (b' ' if real_space else b'') + '界'.encode(), label)

                copy_wrapped('wrap', '_WRAP_PAD', 'wide-wrap-clipboard', False)
                fence(bproject, 'u', 'wide-wrap-live')
                copy_wrapped('wrap-space', '_WRAP_SPACE', 'wide-wrap-space-clipboard', True)
                fence(bproject, 't', 'wide-wrap-space-live')
                # The helper stops the latest return draw at its TTY write
                # entry, reusing the existing ACK. Only q is sent through XTest;
                # old and fresh tagged bytes use the same private master.
                browse()
                before_a = (aproject / 'received').read_bytes()
                before_b = (bproject / 'received').read_bytes()
                old_key = ('OLDKEY' + secrets.token_hex(8)).encode()
                old_paste = ('OLDPASTE' + secrets.token_hex(8)).encode()
                fresh = ('FRESH' + secrets.token_hex(8)).encode()
                old = old_key + b'\x1b[200~' + old_paste + b'\x1b[201~'
                request = {'old_hex': old.hex(), 'fresh_hex': fresh.hex()}
                request_tmp = root / 'trace-request.tmp'
                request_tmp.write_text(json.dumps(request))
                request_tmp.replace(root / 'trace-request')
                def trace_ready():
                    if (root / 'trace-error').exists():
                        raise AssertionError('return trace failed: ' + (root / 'trace-error').read_text())
                    return (root / 'trace-armed').exists()
                fixture.until(trace_ready, timeout=12)
                press(ord('q'))
                def trace_finished():
                    if (root / 'trace-error').exists():
                        raise AssertionError('return trace failed: ' + (root / 'trace-error').read_text())
                    return (root / 'trace-done').exists()
                fixture.until(trace_finished, timeout=12)
                observed('return-frame', lambda s: nonces[1] in s and 'private native B' in s and 'COPY' not in s)
                def fresh_received():
                    current = (bproject / 'received').read_bytes()
                    assert current.startswith(before_b), 'return-fence PTY log was replaced'
                    return fresh in current[len(before_b):]
                try:
                    fixture.until(fresh_received, timeout=10)
                except AssertionError as error:
                    if str(error) != 'private fixture deadline':
                        raise
                    raise AssertionError('return-fence fresh input not received') from error
                current = (bproject / 'received').read_bytes()
                assert current.startswith(before_b), 'return-fence PTY log was replaced'
                delta = current[len(before_b):]
                status, _, target = ssh.http(burl, 'GET', f'/api/v1/panes/{pane}/status', cookie=bcookie)
                same_run = status == 200 and target.get('run_id') == brun
                local_unchanged = (aproject / 'received').read_bytes() == before_a
                metadata['return_fence_observation'] = {
                    'delta_hex': delta.hex(), 'fresh_hex': fresh.hex(), 'fresh_count': delta.count(fresh),
                    'old_key_count': delta.count(old_key), 'old_paste_count': delta.count(old_paste),
                    'local_unchanged': local_unchanged, 'same_run': same_run,
                    'expected_run': brun, 'observed_run': target.get('run_id') if status == 200 else None,
                }
                events.append({'event': 'return-fence-fresh-received', 'time': time.monotonic(),
                               'fresh_hex': fresh.hex()})
                assert delta.count(fresh) == 1, 'return-fence fresh input count differs from one'
                assert same_run, 'return-fence target run changed'
                assert local_unchanged, 'return-fence input reached old machine'
                if old_key in delta or old_paste in delta:
                    raise AssertionError('return-fence input leaked into PTY')
                assert delta == fresh, 'return-fence PTY received unexpected additional bytes'
                issue(bproject, 'trim')
                observed('trim-newest', lambda s: nonces[1] + '_TRIM_11999' in s, timeout=30)
                clipboard(b'PRIVATE-SENTINEL')
                browse()
                press(ord('g'), shift=True)
                observed('trim-bottom', lambda s: nonces[1] + '_TRIM_11999' in s and 'COPY' in s)
                bottom = ansi_screen()
                press(ord('v'), shift=True)
                ansi_changed(bottom, 'trim-selection-anchor')
                press(ord('g'))
                observed('trim-selection-limit', lambda s: '選択範囲の上限' in s)
                press(ord('y'))
                observed('trim-copy-limit', lambda s: 'コピーの上限' in s)
                assert clipboard() == b'PRIVATE-SENTINEL', 'oversized selection changed clipboard'
                press(ord('q'))
                fence(bproject, 's', 'trim-return')
                clipboard(b'PRIVATE-SENTINEL')
                selected_history(nonces[1] + '_TRIM_11900', 'reconnect-origin')
                count = len(peer.traces)
                peer.transports[-1].close()
                issue(bproject, 'reconnect-marker')
                ssh.until(lambda: len(peer.traces) > count and peer.traces[-1].roundtrip, 22)
                observed('same-run-reconnected', lambda s: nonces[1] + '_RECONNECTED_NEW' in s, 25)
                browse()
                press(ord('y'))
                observed('reconnect-selection-empty', lambda s: '選択がありません' in s)
                assert clipboard() == b'PRIVATE-SENTINEL', 'selection crossed physical reconnect'
                quit_browse('reconnect-browse-closed')
                fence(bproject, 'k', 'same-run-reconnected-input')
                hello_seen, release = threading.Event(), threading.Event()
                def hold_hello(direction, kind, channel, payload):
                    if direction == 'b' and kind == 3:
                        hello_seen.set()
                        if not release.wait(20):
                            raise AssertionError('replacement run hello timeout')
                peer.frame_hook = hold_hello
                supervisor = WebSocket(burl, query_session(bcookie))
                stack.callback(supervisor.socket.close)
                supervisor.subscribe(pane, brun)
                wait_for_panel(supervisor, nonces[1] + '_RECONNECTED_NEW')
                assert 'result' in supervisor.request(42, 'state_read')
                selected_history(nonces[1] + '_TRIM_11900', 'run-origin')
                peer.transports[-1].close()
                try:
                    assert hello_seen.wait(20), 'replacement run did not reach hello gate'
                    status, _, _ = ssh.http(burl, 'POST', f'/api/v1/panes/{pane}/stop', cookie=bcookie,
                        extra_headers={'Soda-Connection-Id': supervisor.connection, 'Soda-Run-Id': brun})
                    assert status == 200
                    assert ssh.http(burl, 'POST', f'/api/v1/panes/{pane}/start', cookie=bcookie)[0] == 200
                    status, _, current = ssh.http(burl, 'GET', f'/api/v1/panes/{pane}/status', cookie=bcookie)
                    assert status == 200 and current['run_id'] != brun
                    new_run = current['run_id']
                    before_replacement = (bproject / 'received').read_bytes()
                finally:
                    release.set()
                    peer.frame_hook = None
                ssh.until(lambda: peer.traces[-1].roundtrip, 22)
                observed('run-changed', lambda s: 'run changed; select again' in s, 20)
                for _ in range(10):
                    press(ord('x'))
                    time.sleep(.1)
                assert (bproject / 'received').read_bytes() == before_replacement, 'new run received stale input'
                assert clipboard() == b'PRIVATE-SENTINEL', 'run change copied stale selection'
                open_picker()
                press(ENTER)
                observed('run-change-local', lambda s: nonces[0] in s)
                select_b()
                brun = new_run
                finish(burl, bcookie, brun)
    except BaseException as error:
        metadata['failure'] = repr(error)
        raise
    finally:
        metadata['events'] = events
        metadata.setdefault('pty_input_hex', [])
        (evidence / 'observations.json').write_text(json.dumps(metadata, indent=2) + '\n')


if __name__ == '__main__':
    run_isolated_ime(main, 2)
