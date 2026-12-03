#!/usr/bin/env python3
"""Verify local Codex completion and waiting-only projection through OpenSSH."""
from contextlib import ExitStack
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread
from urllib.parse import urlsplit
import json
import os
import select
import shutil
import shlex
import site
import subprocess
import sys
import time
import uuid
import smoke_machine_ssh as ssh
import smoke_machine_operator_real_input as engine
from smoke_notification_state import browser, begin_report, call
from smoke_web_preview_registration import pane
from native_ws import WebSocket
from smoke_graph_lineage import attach

class Endpoint(BaseHTTPRequestHandler):
    inputs = []

    def do_POST(self):
        route = urlsplit(self.path).path.strip('/').split('/')
        if len(route) != 3 or route[1:] != ['v1', 'responses']:
            self.send_error(404)
            return
        uuid.UUID(route[0])
        size = int(self.headers['Content-Length'])
        assert 0 < size < 1024 * 1024
        request = json.loads(self.rfile.read(size))
        self.inputs.append(engine.latest_user_text(request))
        body = ''.join(f"event: {event['type']}\ndata: {json.dumps(event)}\n\n"
                       for event in engine.stream(request, 'codex')).encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def log_message(self, *_):
        pass

def no_event(ws, event_name, seconds=.7):
    deadline = time.monotonic() + seconds
    while (left := deadline - time.monotonic()) > 0 and select.select([ws.socket], [], [], left)[0]:
        event = ws.event()
        assert event.get('event') != event_name, event

def next_event(ws, name):
    while True:
        event = ws.event()
        if event.get('event') == name:
            return event

def open_tty(root, soda, url, cookie, target, current, env):
    from smoke_terminal_default_launch import outer, leave, pane_run
    from smoke_terminal_pane_split import INNER, marker
    from smoke_terminal_tab_navigation import started
    from smoke_terminal_waiting_notices import ready_tab
    from smoke_terminal_cycle import edit
    from smoke_terminal_viewer import query_session
    from smoke_terminal_zoom import send_when_ready

    program = root / 'inner'
    program.write_text(INNER)
    program.chmod(0o700)
    _, original = ready_tab(url, cookie, target['workspace_id'], root, program)
    edit(url, cookie, {'op': 'focus_pane', 'pane_id': original})
    viewer_env = dict(env, TERM='xterm-256color', SODA_SESSION=query_session(cookie))
    with outer(str(soda), [], root / 'viewer.pid', root, viewer_env) as (terminal, attributes):
        os.write(terminal.fd, b'\n')
        start = started(terminal, marker(original))
        send_when_ready(terminal, root / 'receipts' / original, b'A')
        os.write(terminal.fd, b'\x02O')
        point = terminal.until(b'd defer r/Delete resolve Enter open Esc close', terminal.until(b'Notifications (1)', start))
        assert ('p ' + target['pane_id'][:8]).encode() in terminal.data[point-1200:point]
        os.write(terminal.fd, b'\r')
        point = terminal.until(('input ' + target['pane_id'][:8]).encode(), point)
        terminal.until(b'\x1b[?25h', point)
        assert pane_run(url, cookie, target['pane_id']) == target['run_id']
        deadline = time.monotonic() + 8
        while not engine.terminal_has(url, cookie, target, 'COMPLETION_TTY_INPUT') and time.monotonic() < deadline:
            os.write(terminal.fd, b'COMPLETION_TTY_INPUT')
            time.sleep(.1)
        ssh.until(lambda: engine.terminal_has(url, cookie, target, 'COMPLETION_TTY_INPUT'), 8)
        assert current('current', target) == {'notice': None}
        leave(terminal, start, attributes)
    print('TUI: opened the completed notification and typed into its original Codex run', flush=True)


def open_gtk(stack, root, env, burl, bc, btoken, target, direct, desktop, companion):
    from types import SimpleNamespace

    import desktop_accessibility as gui
    from smoke_terminal_clipboard import x11
    from smoke_desktop_notices import assistant
    from smoke_desktop_notice_open import click
    from smoke_desktop_agent_webview import AGENT_WINDOW, arguments, sign_in
    from smoke_desktop_webview import TOKEN, ENTRY, TERMINAL, physical_type, processes_of, trace_browser

    display_dir = root / 'display'
    display_dir.mkdir()
    display_env = stack.enter_context(x11(display_dir))
    os.environ.update(display_env)
    os.environ.update({'GDK_BACKEND':'x11', 'NO_AT_BRIDGE':'0'})
    screen = gui.Screen()
    gui_env = dict(env, **display_env, DBUS_SESSION_BUS_ADDRESS=os.environ['DBUS_SESSION_BUS_ADDRESS'], GDK_BACKEND='x11', NO_AT_BRIDGE='0')
    desktop, companion = Path(desktop).resolve(strict=True), Path(companion).resolve(strict=True)
    with trace_browser(burl, capture_requests=True) as tap, assistant(str(desktop), gui_env, tap.url, target['workspace_id'], bc) as child:
        screen.observe(child.pid, '通知 1件', '完了  ペイン ' + target['pane_id'][:8] + '  実行 ' + target['run_id'][:8])
        click(screen, child, target)
        candidates = []
        def find():
            candidates.clear()
            for pid in processes_of(child.pid):
                try:
                    if os.path.samefile(f'/proc/{pid}/exe', companion): candidates.append(int(pid))
                except (FileNotFoundError, ProcessLookupError): pass
            return bool(candidates)
        ssh.until(find, 10)
        agent = SimpleNamespace(pid=candidates[0])
        gui.WINDOW = AGENT_WINDOW
        screen.observe(agent.pid, AGENT_WINDOW, TOKEN, absent=(ENTRY, TERMINAL))
        args = Path(f'/proc/{agent.pid}/cmdline').read_bytes().rstrip(b'\0').split(b'\0')
        assert [os.fsdecode(arg) for arg in args] == [str(companion), '--url', tap.url, *arguments((target['workspace_id'], target['pane_id'], target['run_id']))]
        sign_in(screen, agent, btoken)
        surface = screen.observe(agent.pid, ENTRY, TERMINAL)
        subscriptions = [c['params'] for c in tap.commands if c.get('method') == 'pane_subscribe']
        assert subscriptions == [{'pane_id':target['pane_id'], 'run_id':target['run_id']}], subscriptions
        physical_type('COMPLETION_GTK_INPUT', surface[TERMINAL], click=True)
        ssh.until(lambda: engine.terminal_has(burl, bc, target, 'COMPLETION_GTK_INPUT'), 8)
        assert direct('current', target) == {'notice':None}
        print('ok Completed exact UUID opened in GTK WebView and typed into original Codex run', flush=True)


def main(soda, cli, codex, mode, desktop_paths):
    ssh.binary = str(soda)
    with TemporaryDirectory(prefix='soda-notification-ssh-') as tmp, ExitStack() as stack:
        root = Path(tmp)
        env = {'HOME': str(root), 'TMPDIR': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
        endpoint = stack.enter_context(ThreadingHTTPServer(('127.0.0.1', 0), Endpoint))
        worker = Thread(target=endpoint.serve_forever, daemon=True); worker.start()
        stack.callback(worker.join)
        stack.callback(endpoint.shutdown)
        (root / 'bin').mkdir(mode=0o700)
        engine.install('codex', str(codex), f'http://127.0.0.1:{endpoint.server_port}', root,
                       str(cli), screen_only=True, codex_stop=True)
        bstate = root / 'sodashitsu-rust'
        receipts = root / 'receipts'
        receipts.mkdir(mode=0o700)
        env.update(XDG_STATE_HOME=str(root), SODA_FIXTURE_RECEIPTS=str(receipts))
        bstate.mkdir(mode=0o700)
        b, burl, btoken = stack.enter_context(ssh.server(bstate, env, root))
        terminal, target = pane(stack, burl, btoken, root)
        bc = ssh.http(burl, 'POST', '/api/v1/login', {'token': btoken})[1]['set-cookie'].split(';')[0]
        waiting_project = root / 'waiting'
        waiting_project.mkdir(mode=0o700)
        if mode not in ('--web', '--work-reply'):
            wait_terminal, waiting = pane(stack, burl, btoken, waiting_project)
        local_events = WebSocket(burl, bc.split('=', 1)[1])
        stack.callback(local_events.socket.close)
        local_selection = {'workspace_id': target['workspace_id'], 'watch_id': str(uuid.uuid4())}
        initial = local_events.request(8001, 'notification_live_subscribe', local_selection)['result']
        assert initial['notices'] == []
        if mode == '--web':
            capture = root / 'pane-env'
            data = f'env -0 > {shlex.quote(str(capture))}; touch {shlex.quote(str(root / "env-ready"))}\n'.encode()
            assert terminal.input(target['pane_id'], target['run_id'], data)['accepted_bytes'] == len(data)
            ssh.until((root / 'env-ready').exists, 10)
            config = root / 'web-config.json'
            config.write_text(json.dumps({'url': burl, 'token': btoken, 'target': target, 'dir': str(root)}))
            config.chmod(0o600)
            child = subprocess.Popen([os.environ['SODA_TEST_NODE'], str(Path(__file__).with_name('smoke_web_completed.cjs')), str(config)], env=os.environ.copy())
            stack.callback(lambda: child.poll() is None and child.terminate())
            ssh.until(lambda: (root / 'ready').exists() or child.poll() is not None, 30)
            assert child.poll() is None, 'browser failed before ready'
        # Codex receives a synthetic local model and a fresh private CODEX_HOME.
        command = shlex.join([str(root / 'bin/codex'), '--no-daemon', '-c', 'mcp_servers = { isolated = { command = "/bin/true" } }', 'MEASURE_TURN']) + '\n'
        data = command.encode()
        assert terminal.input(target['pane_id'], target['run_id'], data)['accepted_bytes'] == len(data)
        home = root / 'isolated-model-input' / target['pane_id']
        ssh.until(lambda: (home / 'run.json').exists(), 15)
        running = json.loads((home / 'run.json').read_text())
        assert running['run'] == target['run_id']
        ssh.until(lambda: engine.official_waits(home / 'hooks.ndjson', 'codex'), 25)
        ssh.until(lambda: (home / 'hook-version').exists(), 5)
        assert (home / 'hook-version').read_text().strip() == 'codex-cli 0.172.0'
        hooks = engine.hook_events(home / 'hooks.ndjson')
        submitted = [entry for entry in hooks if entry.get('hook_event_name') == 'UserPromptSubmit']
        stopped = [entry for entry in hooks if entry.get('hook_event_name') == 'Stop'
                   and entry.get('stop_hook_active') is False]
        assert len(submitted) == len(stopped) == 1, hooks
        assert (submitted[0]['session_id'], submitted[0]['turn_id']) == (
            stopped[0]['session_id'], stopped[0]['turn_id'])
        event = next_event(local_events, 'notification_live_changed')
        assert {key: event[key] for key in local_selection} == local_selection
        assert int(event['revision']) > int(initial['revision'])
        assert len(event['notices']) == 1
        event_revision = event['revision']
        published = event['notices'][0]
        assert {key: published[key] for key in target} == target
        _, direct = browser(stack, burl, bc)
        completed = direct('current', target)['notice']
        assert dict(target, **completed) == published
        assert completed['kind'] == 'completed' and isinstance(completed['occurred_at'], int)
        print('Codex 0.172.0: completed exactly once for the same workspace, pane, and run', flush=True)
        if mode == '--work-reply':
            # Use the same current Completed, actual Codex image and ordinary local WS.
            # The loopback-only endpoint and private CODEX_HOME hold all model traffic.
            ssh.until(lambda: engine.terminal_has(burl, bc, target, engine.READY), 8)
            selected = dict(target, notice_id=completed['notice_id'])
            summary = None
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline:
                response = local_events.request(8100, 'notification_summary', selected)
                if response.get('error', {}).get('code') == 'capacity':
                    time.sleep(.3)
                    continue
                summary = response.get('result')
                assert summary is not None, response
                break
            assert summary and summary['status'] == 'disabled' and summary['kind'] == 'completed', summary
            assert all(summary[key] == value for key, value in selected.items()), summary
            agent = str(uuid.UUID(summary['agent_id']))
            attempt = dict(selected, agent_id=agent, attempt_id=str(uuid.uuid4()))
            text = 'WORK_REPLY_CODEX_FIXTURE'
            time.sleep(.3)
            deadline = time.monotonic() + 10
            while True:
                accepted = local_events.request(8101, 'notification_reply', dict(attempt, text=text))
                if accepted.get('error', {}).get('code') != 'capacity' or time.monotonic() >= deadline:
                    break
                time.sleep(.3)
            assert accepted.get('result', {}).get('state') == 'pending', accepted
            def completed_receipt():
                response = local_events.request(8102, 'notification_reply_status', attempt)
                value = response.get('result')
                assert value and value['state'] in ('pending', 'written'), response
                return value if value['state'] == 'written' else None
            receipt = None
            deadline = time.monotonic() + 15
            while receipt is None and time.monotonic() < deadline:
                receipt = completed_receipt()
                if receipt is None:
                    time.sleep(.1)
            assert receipt and all(receipt.get(key) == value for key, value in attempt.items()), receipt
            ssh.until(lambda: text in Endpoint.inputs, 20)
            ssh.until(lambda: len(engine.official_waits(home / 'hooks.ndjson', 'codex')) >= 2, 20)
            assert Endpoint.inputs.count(text) == 1, Endpoint.inputs
            assert engine.terminal_has(burl, bc, target, text), 'reply absent from original Codex terminal'
            current = direct('current', target)['notice']
            assert current is None or current['notice_id'] != completed['notice_id'], current
            print('official Codex 0.172.0 no-daemon: Completed disabled summary returned exact target and agent UUID; explicit reply written once to original terminal and isolated endpoint, original notice retired', flush=True)
            ssh.stop_a(b)
            return
        if mode == '--web':
            ssh.until(lambda: (root / 'held').exists() or child.poll() is not None, 30)
            assert child.poll() is None, 'browser failed before confirmation held'
            report = dict(stopped[0], stop_hook_active=True)
            captured = dict(item.split(b'=', 1) for item in capture.read_bytes().split(b'\0') if b'=' in item)
            report_env = {os.fsdecode(k): os.fsdecode(v) for k, v in captured.items()}
            subprocess.run([str(cli), 'agent', 'report-hook', '--engine', 'codex'], input=json.dumps(report).encode(), env=report_env, check=True, timeout=10, stdout=subprocess.DEVNULL)
            ssh.until(lambda: direct('current', target) == {'notice': None}, 10)
            (root / 'retired').touch(mode=0o600)
            assert child.wait(timeout=20) == 0
            assert (root / 'passed').exists()
            ssh.stop_a(b)
            return
        if mode == '--tty':
            open_tty(root, soda, burl, bc, target, direct, env)
            ssh.stop_a(b)
            return
        if mode == '--gtk':
            open_gtk(stack, root, env, burl, bc, btoken, target, direct, *desktop_paths)
            ssh.stop_a(b)
            return
        _, finished = begin_report(cli, waiting_project, wait_terminal, waiting, True, False)
        ssh.until(finished.exists)
        assert direct('current', waiting)['notice']['kind'] == 'waiting'
        instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
        peer = ssh.Peer(root, bstate, instance)
        stack.callback(peer.close)
        ssh_root = root / 'ssh-client'
        ssh_root.mkdir(mode=0o700)
        aenv = ssh.ssh_environment(ssh_root, env, peer)
        astate = root / 'A'
        ssh.catalog(astate, bstate)
        a, aurl, atoken = stack.enter_context(ssh.server(astate, aenv, root))
        ssh.until(lambda: peer.traces and peer.traces[0].roundtrip or peer.errors, 22)
        assert not peer.errors, peer.errors
        boot = json.loads((astate / 'bridge.json').read_text())['server_instance_id']
        ac, _, scope, _, connection = ssh.check_management(aurl, atoken, boot, instance)
        ws = WebSocket(aurl, ac.split('=', 1)[1], path=f'/api/v1/machine-channels/{scope}/ws/{connection}')
        stack.callback(ws.socket.close)
        attached = call(ws)
        assert attached('current', target) == {'notice': None}
        assert attached('current', waiting)['notice']['kind'] == 'waiting'
        assert all(row.get('kind') != 'completed' for row in attached('subscribe', {})['notices'])
        waiting_notice = attached('current', waiting)['notice']
        waiting_open = dict(waiting, notice_id=waiting_notice['notice_id'])
        assert attached('confirm_open', waiting_open)['notice'] == waiting_notice
        live = ws.request(9001, 'notification_live_subscribe',
                          {'workspace_id': waiting['workspace_id'], 'watch_id': str(uuid.uuid4())})['result']
        assert [row['notice_id'] for row in live['notices']] == [waiting_notice['notice_id']], live
        rejected = dict(target, notice_id=completed['notice_id'])
        attached('confirm_open', rejected, error='notification_not_found')
        attached('update', dict(rejected, status='resolved'), error='notification_not_found')
        watch = WebSocket(aurl, ac.split('=', 1)[1], path=f'/api/v1/machine-channels/{scope}/ws/{connection}')
        stack.callback(watch.socket.close)
        watch_call = call(watch)
        assert watch_call('subscribe', {})['notices'] == []
        selection = {'workspace_id': target['workspace_id'], 'watch_id': str(uuid.uuid4())}
        local_live = WebSocket(aurl, ac.split('=', 1)[1], path=f'/api/v1/machine-channels/{scope}/ws/{connection}')
        stack.callback(local_live.socket.close)
        assert local_live.request(7001, 'notification_live_subscribe', selection)['result']['notices'] == []
        direct('update', dict(target, notice_id=completed['notice_id'], status='deferred'))
        no_event(watch, 'notification_changed')
        changed = attached('update', dict(waiting, notice_id=waiting_notice['notice_id'], status='deferred'))
        assert changed['record']['notice_id'] == waiting_notice['notice_id']
        event = next_event(watch, 'notification_changed')
        assert event['event'] == 'notification_changed' and event['notices'] == [changed['record']], event
        assert all(row['notice_id'] != completed['notice_id'] for row in attached('state', {})['notices'])
        assert terminal.input(target['pane_id'], target['run_id'], b'X')['accepted_bytes'] == 1
        ssh.until(lambda: engine.terminal_has(burl, bc, target, '› X'), 5)
        assert direct('current', target) == {'notice': None}
        removed = next_event(local_events, 'notification_live_changed')
        assert {key: removed[key] for key in local_selection} == local_selection
        assert removed['notices'] == [] and int(removed['revision']) > int(event_revision)
        no_event(local_live, 'notification_live_changed')
        assert attached('current', waiting)['notice']['notice_id'] == waiting_notice['notice_id']
        fresh_terminal = WebSocket(burl, bc.split('=', 1)[1])
        stack.callback(fresh_terminal.socket.close)
        assert fresh_terminal.input(waiting['pane_id'], waiting['run_id'], b':\n')['accepted_bytes'] == 2
        event = next_event(ws, 'notification_live_changed')
        assert event['workspace_id'] == waiting['workspace_id'] and event['notices'] == [], event
        assert attached('current', waiting) == {'notice': None}
        print('attached projection live/current/subscribe/state and direct rejection OK', flush=True)
        ssh.stop_a(a)
        ssh.stop_a(b)

if __name__ == '__main__':
    args = sys.argv[1:]
    separator = args.index('--isolated') if '--isolated' in args else len(args)
    options, parents = args[:separator], args[separator+1:]
    assert len(options) >= 3
    mode = options[3] if len(options) >= 4 else '--ssh'
    assert mode in ('--ssh', '--tty', '--gtk', '--web', '--work-reply')
    assert len(options) == 6 if mode == '--gtk' else len(options) <= 4
    paths = [Path(arg).resolve(strict=True) for arg in options[:3]]
    desktop = [Path(arg).resolve(strict=True) for arg in options[4:]]
    kinds = ('mnt', 'net', 'pid')
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in kinds]
    if parents:
        assert all(own != parent for own, parent in zip(namespaces, parents, strict=True))
        links = json.loads(subprocess.check_output(['/usr/sbin/ip', '-j', 'link', 'show']))
        assert {link['ifname'] for link in links} == {'lo'}
        for family in ('-4', '-6'):
            assert not subprocess.check_output(['/usr/sbin/ip', family, 'route', 'show']).strip()
        main(*paths, mode, desktop)
    else:
        env = {
            'PATH': '/usr/sbin:/usr/bin:/bin',
            'HOME': '/tmp',
            'LANG': 'C.UTF-8',
            'PYTHONDONTWRITEBYTECODE': '1',
            'PYTHONPATH': os.environ.get('SODA_TEST_PYTHONPATH', site.getusersitepackages()),
        }
        if mode == '--web':
            env['SODA_TEST_NODE'] = shutil.which('node') or '/usr/bin/node'
            env['PLAYWRIGHT_BROWSERS_PATH'] = os.environ.get(
                'PLAYWRIGHT_BROWSERS_PATH', str(Path.home() / '.cache/ms-playwright'))
        launcher = []
        if mode == '--gtk':
            if configured_xvfb := os.environ.get('SODA_TEST_XVFB'):
                env['SODA_TEST_XVFB'] = configured_xvfb
            launcher = ['dbus-run-session', '--']
        subprocess.run([
            'unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
            '--net', '--pid', '--fork', '--kill-child', '--mount-proc', 'sh', '-c',
            '/usr/sbin/ip link set lo up && exec "$@"', 'sh', *launcher, sys.executable,
            str(Path(__file__).resolve()), *(str(path) for path in paths), mode,
            *(str(path) for path in desktop), '--isolated', *namespaces,
        ], env=env, timeout=105, check=True)
