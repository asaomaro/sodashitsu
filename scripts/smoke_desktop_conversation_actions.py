"""Exercise dedicated conversation in real GTK against ordinary native binaries.

All servers, settings, records, displays, sockets and fixture processes are private.
The AT-SPI tree is the user-visible oracle; the tap and PTY files prove side effects.
"""
from contextlib import ExitStack, contextmanager
import ctypes as c
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
import uuid
import urllib.parse

import desktop_accessibility as gui
import smoke_machine_ssh as fixture
from smoke_agent_extra_detection import output
from smoke_desktop_conversation import (HoldResponse, calls, observe_text, window as fixed_window,
                                        verify_progress, replace_source, disconnect_and_revoke)
from smoke_desktop_reminders import wait_sensitive, wait_focus, press_key
from smoke_desktop_webview import physical_type, trace_browser
from smoke_operator_requests import server, login, call
from smoke_terminal_clipboard import x11
from native_ws import WebSocket
from smoke_web_preview_registration import pane

REPO = Path(__file__).resolve().parents[1]
WINDOW = '操舵室の会話'

# The fixture remains the foreground native ELF. A short-lived child receives the
# ambient pane capability and reports an actual Codex session via ordinary sodactl.
REPORT_HELPER = r'''
#include <stdlib.h>
#include <sys/wait.h>
static void maybe_report(void) {
    char session[64] = {0};
    int f = open("report", O_RDONLY | O_CLOEXEC | O_NOFOLLOW);
    if (f < 0) return;
    ssize_t n = read(f, session, sizeof session - 1);
    close(f);
    if (n != 36) { unlink("report"); return; }
    int p[2];
    if (pipe(p)) return;
    pid_t child = fork();
    if (child == 0) {
        close(p[1]);
        if (dup2(p[0], STDIN_FILENO) < 0) _exit(121);
        close(p[0]);
        execl(SODA_FIXTURE_CLI, SODA_FIXTURE_CLI, "agent", "report-hook", "--engine", "codex", (char *)NULL);
        _exit(122);
    }
    close(p[0]);
    if (child < 0) { close(p[1]); return; }
    char event[256];
    int count = snprintf(event, sizeof event, "{\"hook_event_name\":\"SessionStart\",\"session_id\":\"%s\",\"source\":\"startup\"}", session);
    if (count > 0 && count < (int)sizeof event) (void)write_all(p[1], event, (size_t)count);
    close(p[1]);
    int status = 0;
    while (waitpid(child, &status, 0) < 0 && errno == EINTR) {}
    if (WIFEXITED(status) && WEXITSTATUS(status) == 0) {
        unlink("report");
        int done = open("reported", O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0600);
        if (done >= 0) { (void)write_all(done, session, 36); close(done); }
    }
}
'''


def compile_fixture(root, cli):
    source = (REPO / 'crates/server/src/runtime/desktop_conversation/tests/fixture.rs').read_text()
    source = source.split('const SOURCE: &str = r#"', 1)[1].split('"#;', 1)[0]
    source = source.replace('static int show(', REPORT_HELPER + '\nstatic int show(', 1)
    source = source.replace('    while (!stopping) {\n        char next',
                            '    while (!stopping) {\n        maybe_report();\n        char next', 1)
    source = '#define SODA_FIXTURE_CLI ' + json.dumps(str(cli)) + '\n' + source
    folder = root / 'bin'
    folder.mkdir(mode=0o700)
    path = folder / 'codex.c'
    path.write_text(source)
    subprocess.run(['/usr/bin/cc', '-std=c11', '-O2', '-Wall', '-Wextra', '-o',
                    str(folder / 'codex'), str(path)], check=True, capture_output=True)
    return folder


@contextmanager
def dedicated(binary, env, url, cookie):
    with subprocess.Popen([binary, 'conversation', '--url', url],
                          env={**env, 'SODA_SESSION': cookie.split('=', 1)[1]},
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
        try:
            yield child
        finally:
            if child.poll() is None:
                child.terminate()
                child.wait(timeout=5)


def click(screen, child, name):
    node = screen.observe(child.pid, name)[name]
    assert node.get_n_actions() and node.do_action(0), name


def text(screen, child, name):
    try:
        node = screen.tree(child.pid).get(name)
        return screen.atspi.Text.get_text(node.get_text_iface(), 0, -1) if node else None
    except (RuntimeError, AttributeError):
        return None


def wait_text(screen, child, name, expected):
    fixture.until(lambda: text(screen, child, name) == expected)


def control_enter():
    x = c.CDLL('libX11.so.6')
    xt = c.CDLL('libXtst.so.6')
    x.XOpenDisplay.argtypes = [c.c_char_p]
    x.XOpenDisplay.restype = c.c_void_p
    x.XKeysymToKeycode.argtypes = [c.c_void_p, c.c_ulong]
    x.XKeysymToKeycode.restype = c.c_ubyte
    x.XSync.argtypes = [c.c_void_p, c.c_int]
    x.XCloseDisplay.argtypes = [c.c_void_p]
    xt.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
    display = x.XOpenDisplay(None)
    assert display
    try:
        ctrl = x.XKeysymToKeycode(display, 0xffe3)
        enter = x.XKeysymToKeycode(display, 0xff0d)
        assert ctrl and enter
        for key, down in ((ctrl, 1), (enter, 1), (enter, 0), (ctrl, 0)):
            assert xt.XTestFakeKeyEvent(display, key, down, 0)
        x.XSync(display, 0)
    finally:
        x.XCloseDisplay(display)


def change_calls(tap, action=None):
    return [row for row in calls(tap, 'desktop_conversation_change')
            if action is None or row['params']['action'] == action]


def keyboard_activate(screen, child, target):
    """Use Tab and Return to reach a control from the currently focused widget."""
    for _ in range(30):
        tree = screen.tree(child.pid)
        node = tree.get(target)
        if node and node.get_state_set().contains(screen.atspi.StateType.FOCUSED):
            press_key(0xff0d)
            return
        press_key(0xff09)
        time.sleep(.04)
    raise AssertionError(f'keyboard navigation could not focus {target!r}: {list(screen.tree(child.pid))!r}')


def arm_gate(tap, gate, identifying_method):
    addresses = [address for address, command in tap.physical_commands
                 if command.get('method') == identifying_method]
    assert addresses, f'no real {identifying_method} connection available for gate'
    gate.connection = addresses[-1]
    assert tap.gate is None
    tap.gate = gate


def record(home, session, messages):
    parent = home / '.codex/sessions/2026/11/20'
    parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    path = parent / f'rollout-2026-11-20T00-00-00-{session}.jsonl'
    rows = [{'type': 'session_meta', 'payload': {'id': session}}]
    for role, content in messages:
        rows.append({'type': 'response_item', 'payload': {'role': role, 'content': [
            {'type': 'input_text' if role == 'user' else 'output_text', 'text': content}]}})
    path.write_text(''.join(json.dumps(row, ensure_ascii=False) + '\n' for row in rows))
    return path


def report(actor, session):
    (actor / 'reported').unlink(missing_ok=True)
    (actor / 'report').write_text(session)
    fixture.until(lambda: (actor / 'reported').exists() and (actor / 'reported').read_text() == session)


def device(config):
    return json.loads((config / 'sodashitsu/desktop-device.json').read_text())['device_id']


def saved(root):
    return json.loads((root / 'state/session.json').read_text())


def current_binding(root, identifier):
    return next((b for b in saved(root).get('desktop_bindings', []) if b['device_id'] == identifier), None)


def expected_input(actor, expected):
    fixture.until(lambda: (actor / 'input').exists() and (actor / 'input').read_bytes() == expected)


def focus_send(screen, child, body, *, keyboard=False):
    wait_sensitive(screen, child, '本文を編集')
    click(screen, child, '本文を編集')
    wait_focus(screen, child, '送信本文')
    editor = screen.observe(child.pid, '送信本文')['送信本文']
    if keyboard:
        physical_type(body, editor)
    else:
        assert editor.get_editable_text_iface().set_text_contents(body)
    wait_text(screen, child, '送信本文', body)
    # Activate the X11 window, preserve the editor focus and submit by key.
    physical_type('', editor)
    control_enter()
    screen.observe(child.pid, '送信しました。')
    wait_sensitive(screen, child, '本文を編集')
    try:
        wait_focus(screen, child, '本文を編集')
    except AssertionError as error:
        raise AssertionError('FOCUS_AFTER_SENT: expected focus on 本文を編集 after confirmed send') from error


def delayed_focus_send(screen, child, tap, actor, expected, move_focus, url, cookie, device_id):
    wait_sensitive(screen, child, '本文を編集')
    click(screen, child, '本文を編集')
    wait_focus(screen, child, '送信本文')
    editor = screen.observe(child.pid, '送信本文')['送信本文']
    body = 'delayed focus' if not move_focus else 'other focus'
    assert editor.get_editable_text_iface().set_text_contents(body)
    physical_type('', editor)
    gate = HoldResponse(tap, 'desktop_conversation_change')
    arm_gate(tap, gate, 'desktop_conversation_get')
    control_enter()
    try:
        assert gate.held.wait(8), 'delayed focus: change response not held'
        expected += b'\x1b[200~' + body.encode() + b'\x1b[201~\r'
        expected_input(actor, expected)
        (actor / 'screen').write_text('busy')
        # Observe the real server's screen classification before releasing.
        observer = WebSocket(url, cookie.split('=', 1)[1])
        try:
            deadline = time.monotonic() + 8
            response = None
            while time.monotonic() < deadline:
                response = observer.request(99, 'desktop_conversation_get', {'device_id': device_id}, maximum=32768)
                assert 'error' not in response, response
                if response['result']['state'] == 'unavailable':
                    break
                time.sleep(.26)
            else:
                raise AssertionError(f'busy screen was not observed: {response!r}')
        finally:
            observer.socket.close()
    finally:
        gate.release.set()
    screen.observe(child.pid, '送信しました。')
    wait_sensitive(screen, child, '本文を編集', expected=False)
    if move_focus:
        refresh = screen.observe(child.pid, '更新')['更新']
        assert refresh.get_component_iface().grab_focus()
        wait_focus(screen, child, '更新')
    (actor / 'screen').write_text('idle')
    wait_sensitive(screen, child, '本文を編集')
    if move_focus:
        wait_focus(screen, child, '更新')
    else:
        try:
            wait_focus(screen, child, '本文を編集')
        except AssertionError as error:
            raise AssertionError('FOCUS_AFTER_UNAVAILABLE: expected 本文を編集 after Ready') from error
    return expected


def lost_reply_send(screen, child, tap, actor, expected):
    wait_sensitive(screen, child, '本文を編集')
    click(screen, child, '本文を編集')
    wait_focus(screen, child, '送信本文')
    editor = screen.observe(child.pid, '送信本文')['送信本文']
    body = 'reply lost'
    assert editor.get_editable_text_iface().set_text_contents(body)
    physical_type('', editor)
    gate = HoldResponse(tap, 'desktop_conversation_change')
    gate.cut = True
    arm_gate(tap, gate, 'desktop_conversation_get')
    before = len(change_calls(tap, 'send'))
    receipt_offset = len(calls(tap, 'desktop_conversation_receipt'))
    control_enter()
    try:
        assert gate.held.wait(8), 'lost reply: change response not held'
        operation = change_calls(tap, 'send')[-1]['params']['operation_id']
        expected += b'\x1b[200~' + body.encode() + b'\x1b[201~\r'
        expected_input(actor, expected)
    finally:
        gate.release.set()
    screen.observe(child.pid, '送信しました。')
    wait_sensitive(screen, child, '本文を編集')
    assert len(change_calls(tap, 'send')) == before + 1, 'lost reply replayed send'
    assert any(row['params']['operation_id'] == operation for row in
               calls(tap, 'desktop_conversation_receipt')[receipt_offset:]), 'lost reply was not reconciled'
    assert (actor / 'input').read_bytes() == expected
    return expected



def newer_draft_send(screen, child, tap, actor, expected):
    wait_sensitive(screen, child, '本文を編集')
    click(screen, child, '本文を編集')
    wait_focus(screen, child, '送信本文')
    editor = screen.observe(child.pid, '送信本文')['送信本文']
    body, newer = '送信する版', '送信中に作った新しい下書き'
    assert editor.get_editable_text_iface().set_text_contents(body)
    physical_type('', editor)
    before = len(change_calls(tap, 'send'))
    gate = HoldResponse(tap, 'desktop_conversation_change')
    arm_gate(tap, gate, 'desktop_conversation_get')
    control_enter()
    try:
        assert gate.held.wait(8), 'new draft: change response not held'
        expected += b'\x1b[200~' + body.encode() + b'\x1b[201~\r'
        expected_input(actor, expected)
        assert editor.get_editable_text_iface().set_text_contents(newer)
        wait_text(screen, child, '送信本文', newer)
        assert editor.get_state_set().contains(screen.atspi.StateType.SHOWING)
    finally:
        gate.release.set()
    screen.observe(child.pid, '送信しました。')
    wait_sensitive(screen, child, '編集を取り消す')
    wait_text(screen, child, '送信本文', newer)
    editor = screen.observe(child.pid, '送信本文')['送信本文']
    assert editor.get_state_set().contains(screen.atspi.StateType.SHOWING)
    assert len(change_calls(tap, 'send')) == before + 1, 'new draft caused another send'
    assert (actor / 'input').read_bytes() == expected
    wait_sensitive(screen, child, '編集を取り消す')
    click(screen, child, '編集を取り消す')
    wait_focus(screen, child, '本文を編集')
    assert len(change_calls(tap, 'send')) == before + 1
    return expected


def partial_send(screen, child, tap, actor, expected, url, cookie, binding):
    # Establish the independent authenticated management connection before
    # sending, so manual input can enter within the real one-second split.
    manual = WebSocket(url, cookie.split('=', 1)[1])
    try:
        wait_sensitive(screen, child, '本文を編集')
        click(screen, child, '本文を編集')
        wait_focus(screen, child, '送信本文')
        editor = screen.observe(child.pid, '送信本文')['送信本文']
        body = '部分送信の本文'
        assert editor.get_editable_text_iface().set_text_contents(body)
        physical_type('', editor)
        before = len(change_calls(tap, 'send'))
        gate = HoldResponse(tap, 'desktop_conversation_change')
        arm_gate(tap, gate, 'desktop_conversation_get')
        control_enter()
        try:
            assert gate.held.wait(8), 'partial: change response not held'
            body_only = expected + b'\x1b[200~' + body.encode() + b'\x1b[201~'
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                raw = (actor / 'input').read_bytes()
                if raw == body_only:
                    break
                assert raw != body_only + b'\r', 'partial: Enter arrived before manual input'
                time.sleep(.005)
            else:
                raise AssertionError(f'partial: body without Enter not observed: {raw!r}')
            result = manual.input(binding['pane_id'], binding['run_id'], b'X')
            assert result.get('accepted_bytes') == 1, result
            expected = body_only + b'X'
            expected_input(actor, expected)
        finally:
            gate.release.set()
        screen.observe(child.pid, '一部が書き込まれました。端末で確認してください。')
        wait_sensitive(screen, child, '編集を取り消す')
        wait_text(screen, child, '送信本文', body)
        editor = screen.observe(child.pid, '送信本文')['送信本文']
        assert editor.get_state_set().contains(screen.atspi.StateType.SHOWING)
        assert (actor / 'input').read_bytes() == expected, 'partial: unexpected Enter or duplicate input'
        assert len(change_calls(tap, 'send')) == before + 1, 'partial send was replayed'
        wait_sensitive(screen, child, '編集を取り消す')
        click(screen, child, '編集を取り消す')
        assert len(change_calls(tap, 'send')) == before + 1
        return expected
    finally:
        manual.socket.close()


def unknown_after_restart(screen, child, tap, actor, root, stack, search_path, server_process):
    wait_sensitive(screen, child, '本文を編集')
    click(screen, child, '本文を編集')
    wait_focus(screen, child, '送信本文')
    editor = screen.observe(child.pid, '送信本文')['送信本文']
    assert editor.get_editable_text_iface().set_text_contents('unknown after restart')
    physical_type('', editor)
    gate = HoldResponse(tap, 'desktop_conversation_change')
    gate.cut = True
    arm_gate(tap, gate, 'desktop_conversation_get')
    before = len(change_calls(tap, 'send'))
    receipt_offset = len(calls(tap, 'desktop_conversation_receipt'))
    control_enter()
    try:
        assert gate.held.wait(8), 'unknown: change response not held'
        operation = change_calls(tap, 'send')[-1]['params']['operation_id']
        expected_input(actor, b'\x1b[200~unknown after restart\x1b[201~\r')
        server_process.terminate()
        server_process.wait(timeout=12)
        url, token, replacement = stack.enter_context(
            server(root, search_path=search_path, observe_disconnect=True))
        assert token is None, 'existing private login was not retained'
        tap.origin = urllib.parse.urlsplit(url)
    finally:
        gate.release.set()
    wait_sensitive(screen, child, '結果不明のまま戻る')
    assert any(row['params']['operation_id'] == operation for row in
               calls(tap, 'desktop_conversation_receipt')[receipt_offset:]), 'unknown operation was not queried'
    assert len(change_calls(tap, 'send')) == before + 1, 'unknown send was replayed'
    click(screen, child, '結果不明のまま戻る')
    wait_sensitive(screen, child, '開始')
    assert len(change_calls(tap, 'send')) == before + 1
    return url, replacement


def main(soda, cli, desktop):
    gui.WINDOW = WINDOW
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix='soda-dedicated-gtk-') as temporary, ExitStack() as stack:
        root = Path(temporary)
        display = root / 'display'
        display.mkdir(mode=0o700)
        bin_dir = compile_fixture(root, cli)
        xdisplay = stack.enter_context(x11(display))
        os.environ.update(xdisplay)
        os.environ.update({'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'})
        screen = gui.Screen()
        search_path = str(bin_dir) + ':/usr/bin:/bin'
        url, token, server_process = stack.enter_context(server(root, search_path=search_path, observe_disconnect=True))
        cookie = login(url, token)
        configs = [root / 'config-a', root / 'config-b']
        for config in configs:
            config.mkdir(mode=0o700)
        def env(config):
            return {**xdisplay, 'HOME': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8',
                    'XDG_CONFIG_HOME': str(config), 'TMPDIR': str(root),
                    'DBUS_SESSION_BUS_ADDRESS': os.environ['DBUS_SESSION_BUS_ADDRESS'],
                    'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'}
        with trace_browser(url, track_sessions=True) as tap:
            tap.idle_timeout = 25
            with dedicated(desktop, env(configs[0]), tap.url, cookie) as child:
                wait_sensitive(screen, child, '開始')
                first_device = device(configs[0])
                click(screen, child, '開始')
                screen.observe(child.pid, '開始しました。')
                wait_sensitive(screen, child, '本文を編集')
                fixture.until(lambda: current_binding(root, first_device) is not None)
                binding = current_binding(root, first_device)
                actor = root / 'state/desktop-work' / first_device
                fixture.until(lambda: (actor / 'started').exists())
                first_pid = int((actor / 'started').read_text())
                project = root / 'ordinary-project'
                project.mkdir(mode=0o700)
                terminal, ordinary = pane(stack, url, token, project)
                sentinel = project / 'ordinary-alive'
                output(terminal, ordinary, 'echo ordinary > ordinary-alive\n')
                fixture.until(lambda: sentinel.exists() and sentinel.read_text() == 'ordinary\n')
                a, b = str(uuid.uuid4()), str(uuid.uuid4())
                record(root, a, [('user', '最初の質問'), ('assistant', '最初の回答')])
                report(actor, a)
                observe_text(screen, child, 'あなた\n最初の質問\n\nエージェント\n最初の回答')
                # Hold a real old-source response while the fixture reports a new one.
                gate = HoldResponse(tap, 'agent_conversation')
                arm_gate(tap, gate, 'agent_conversation')
                click(screen, child, '更新')
                assert gate.held.wait(4), 'old source page was not held'
                record(root, b, [('user', '次の会話'), ('assistant', '次の回答')])
                try:
                    report(actor, b)
                finally:
                    gate.release.set()
                observe_text(screen, child, 'あなた\n次の会話\n\nエージェント\n次の回答')
                body = '日本語の質問\n次の行'
                focus_send(screen, child, body)
                expected = b'\x1b[200~' + body.encode() + b'\x1b[201~\r'
                expected_input(actor, expected)
                # Cancel editing and confirm the dialog default without a change.
                before = len(change_calls(tap))
                click(screen, child, '本文を編集')
                click(screen, child, '編集を取り消す')
                fixture.until(lambda: not screen.tree(child.pid)['送信本文'].get_state_set().contains(screen.atspi.StateType.SHOWING))
                wait_focus(screen, child, '本文を編集')
                click(screen, child, '停止')
                gui.WINDOW = 'エージェントを停止'
                screen.observe(child.pid, 'キャンセル')
                press_key(0xff1b)
                gui.WINDOW = WINDOW
                wait_focus(screen, child, '停止')
                assert len(change_calls(tap)) == before
                (actor / 'screen').write_text('approval')
                wait_sensitive(screen, child, '本文を編集', expected=False)
                assert (actor / 'input').read_bytes() == expected
                (actor / 'screen').write_text('idle')
                wait_sensitive(screen, child, '本文を編集')
                expected = delayed_focus_send(screen, child, tap, actor, expected, False, url, cookie, first_device)
                expected = delayed_focus_send(screen, child, tap, actor, expected, True, url, cookie, first_device)
                expected = lost_reply_send(screen, child, tap, actor, expected)
                expected = newer_draft_send(screen, child, tap, actor, expected)
                # A second multiline message is typed with actual keyboard events.
                focus_send(screen, child, 'keyboard\nsecond', keyboard=True)
                expected += b'\x1b[200~keyboard\nsecond\x1b[201~\r'
                expected_input(actor, expected)
                sentinel.unlink()
                output(terminal, ordinary, 'echo ordinary > ordinary-alive\n')
                fixture.until(lambda: sentinel.exists() and sentinel.read_text() == 'ordinary\n')
                before = len(change_calls(tap))
                screen.close(child)
                assert len(change_calls(tap)) == before and Path('/proc', str(first_pid)).exists()
            # Another installation has its own empty state and cannot select A's actor.
            with dedicated(desktop, env(configs[1]), tap.url, cookie) as child:
                wait_sensitive(screen, child, '開始')
                second_device = device(configs[1])
                assert second_device != first_device and current_binding(root, second_device) is None
                screen.close(child)
            with dedicated(desktop, env(configs[0]), tap.url, cookie) as child:
                wait_sensitive(screen, child, '停止')
                observe_text(screen, child, 'あなた\n次の会話\n\nエージェント\n次の回答')
                click(screen, child, '停止')
                gui.WINDOW = 'エージェントを停止'
                click(screen, child, '停止')
                gui.WINDOW = WINDOW
                screen.observe(child.pid, '停止しました。')
                fixture.until(lambda: not Path('/proc', str(first_pid)).exists())
                wait_sensitive(screen, child, '開始')
                physical_type('', None)
                keyboard_activate(screen, child, '開始')
                screen.observe(child.pid, '開始しました。')
                wait_sensitive(screen, child, '本文を編集')
                replacement = current_binding(root, first_device)
                assert replacement['run_id'] != binding['run_id'] and replacement['pane_id'] != binding['pane_id']
                assert any(p['id'] == binding['pane_id'] for w in saved(root)['snapshot']['workspaces']
                           for t in w['tabs'] for p in t['panes'])
                # A complete keyboard path on the replacement run.
                physical_type('', None)
                keyboard_activate(screen, child, '本文を編集')
                wait_focus(screen, child, '送信本文')
                editor = screen.observe(child.pid, '送信本文')['送信本文']
                physical_type('keyboard round\nsecond', editor)
                control_enter()
                screen.observe(child.pid, '送信しました。')
                wait_sensitive(screen, child, '本文を編集')
                wait_focus(screen, child, '本文を編集')
                expected = b'\x1b[200~keyboard round\nsecond\x1b[201~\r'
                expected_input(actor, expected)
                expected = partial_send(screen, child, tap, actor, expected, url, cookie, replacement)
                keyboard_activate(screen, child, '停止')
                gui.WINDOW = 'エージェントを停止'
                screen.observe(child.pid, '停止')
                physical_type('', None)
                keyboard_activate(screen, child, '停止')
                gui.WINDOW = WINDOW
                screen.observe(child.pid, '停止しました。')
                wait_sensitive(screen, child, '開始')
                physical_type('', None)
                keyboard_activate(screen, child, '開始')
                screen.observe(child.pid, '開始しました。')
                wait_sensitive(screen, child, '本文を編集')
                url, server_process = unknown_after_restart(
                    screen, child, tap, actor, root, stack, search_path, server_process)
                # Re-establish an actual nonempty conversation and draft so that
                # the logout assertion observes their removal rather than an empty view.
                physical_type('', None)
                keyboard_activate(screen, child, '開始')
                screen.observe(child.pid, '開始しました。')
                wait_sensitive(screen, child, '本文を編集')
                auth_session = str(uuid.uuid4())
                record(root, auth_session, [('user', 'ログアウト前の会話')])
                report(actor, auth_session)
                observe_text(screen, child, 'あなた\nログアウト前の会話')
                click(screen, child, '本文を編集')
                wait_focus(screen, child, '送信本文')
                editor = screen.observe(child.pid, '送信本文')['送信本文']
                assert editor.get_editable_text_iface().set_text_contents('ログアウト前の下書き')
                wait_text(screen, child, '送信本文', 'ログアウト前の下書き')
                assert editor.get_state_set().contains(screen.atspi.StateType.SHOWING)
                call(url, '/api/v1/logout', cookie=cookie, method='POST')
                screen.observe(child.pid, '認証が必要です')
                assert text(screen, child, '会話本文') in ('', None)
                editor = screen.tree(child.pid).get('送信本文')
                assert editor is None or not editor.get_state_set().contains(screen.atspi.StateType.SHOWING)
                screen.close(child)
        print('ok dedicated GTK, native PTY input, session sources, focus, cancel, stop, restart and auth', flush=True)


if __name__ == '__main__':
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:4]]
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net', 'pid')]
    if len(sys.argv) == 8 and sys.argv[4] == '--isolated':
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[5:], strict=True))
        main(*paths)
    else:
        assert len(sys.argv) == 4
        with tempfile.TemporaryDirectory(prefix='soda-dedicated-session-') as session:
            env = dict(os.environ)
            for variable in ('DISPLAY', 'WAYLAND_DISPLAY', 'XAUTHORITY', 'DBUS_SESSION_BUS_ADDRESS'):
                env.pop(variable, None)
            for variable in ('HOME', 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'XDG_CACHE_HOME', 'XDG_RUNTIME_DIR'):
                path = Path(session) / variable
                path.mkdir(mode=0o700)
                env[variable] = str(path)
            env['DBUS_SYSTEM_BUS_ADDRESS'] = f'unix:path={session}/no-system-bus'
            subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
                            '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--',
                            sys.executable, str(Path(__file__).resolve()), *(str(path) for path in paths),
                            '--isolated', *namespaces], env=env, check=True)
