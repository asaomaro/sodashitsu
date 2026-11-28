"""Joint Chromium/GTK work-summary acceptance on one isolated native server.

Run only against an explicitly supplied release, within unshare user/mount/net and
an isolated dbus-run-session. The browser and desktop each use a normal session.
"""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import time

import smoke_notification_work_fixture as work
import smoke_machine_ssh as ssh
from desktop_accessibility import Screen, WINDOW
from smoke_agent_conversation import login
from smoke_agent_extra_detection import observe, output, with_socket
from smoke_desktop_notices import assistant, relay, row
from smoke_terminal_clipboard import x11
from smoke_web_preview_registration import pane


def eventually(predicate, label, timeout=30):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(.05)
    raise AssertionError('timed out: ' + label)


def main(soda, cli, desktop):
    ssh.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix='soda-joint-summary-') as tmp, ExitStack() as stack:
        root = Path(tmp)
        home, project, foreground, models, display = (root / name for name in
            ('home', 'project', 'foreground', 'models', 'display'))
        for directory in (home, project, foreground, models, display):
            directory.mkdir(mode=0o700)
        records = home / '.claude/projects/fixture'
        records.mkdir(mode=0o700, parents=True)
        (records / (work.SESSION + '.jsonl')).write_text(json.dumps({
            'sessionId': work.SESSION, 'message': {'role': 'user', 'content': work.SOURCE},
        }) + '\n')
        work.cli_program(models)
        (models / 'hold').touch()
        gui = stack.enter_context(x11(display))
        os.environ.update(gui)
        os.environ.update({'GDK_BACKEND':'x11', 'NO_AT_BRIDGE':'0'})
        screen = Screen()
        env = {'PATH': str(models) + ':/usr/bin:/bin', 'HOME': str(home),
               'TMPDIR': str(root), 'LANG':'C.UTF-8'}
        gui_env = {**env, **gui, 'DBUS_SESSION_BUS_ADDRESS':os.environ['DBUS_SESSION_BUS_ADDRESS'],
                   'GDK_BACKEND':'x11', 'NO_AT_BRIDGE':'0'}
        _, url, token = stack.enter_context(ssh.server(root / 'state', env, project))
        terminal, target = pane(stack, url, token, project)
        cookie = login(url, token)
        control = with_socket(url, cookie)
        stack.callback(control.socket.close)
        from itertools import count
        ids = count(100)
        work.settings(control, ids, None, True)
        tap = stack.enter_context(relay(url))
        tap.allow_first.set()
        browser_config = root / 'browser.json'
        browser_config.write_text(json.dumps({'url':url, 'token':token, 'dir':str(root),
                                              'target':target, 'headline':work.HEADLINE}))
        browser_config.chmod(0o600)
        browser_log = (root / 'browser.log').open('w+')
        stack.callback(browser_log.close)
        browser = subprocess.Popen(['node', str(Path(__file__).with_name('smoke_notification_work_summary_browser.cjs')),
                                    str(browser_config)], stdout=browser_log, stderr=subprocess.STDOUT)
        def stop_browser():
            if browser.poll() is None:
                browser.terminate()
                try:
                    browser.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    browser.kill(); browser.wait(timeout=5)
        stack.callback(stop_browser)
        with assistant(desktop, gui_env, tap.url, target['workspace_id'], cookie) as child:
            screen.observe(child.pid, WINDOW, '入力待ち 0件')
            def browser_ready():
                if browser.poll() is not None:
                    browser_log.flush(); browser_log.seek(0)
                    raise AssertionError('browser exited before ready: ' + browser_log.read())
                return (root / 'browser-ready').exists()
            eventually(browser_ready, 'browser initial live subscription')
            # Only now produce the actual hook and foreground image.
            output(terminal, target, shlex.join(map(str, work.pane_fixture(foreground, cli))) + '\n')
            eventually((foreground / 'ready').exists, 'foreground actor')
            notice = work.result(control, ids, 'notification_current', target)['notice']
            assert notice and notice['kind'] == 'waiting', notice
            (root / 'notice.json').write_text(json.dumps(notice))
            frame = screen.observe(child.pid, '入力待ち 1件', row(target))
            detail = f"作業要約・返信 {target['pane_id'][:8]} {target['run_id'][:8]}"
            assert detail in frame and frame[detail].do_action(0), list(frame)
            expected = dict(target, notice_id=notice['notice_id'])
            def exact(params):
                return all(params.get(key) == value for key, value in expected.items())
            def gtk_request():
                return any(call.get('method') == 'notification_summary' and exact(call.get('params', {}))
                           for call in list(tap.commands))
            eventually(gtk_request, 'GTK summary request for exact notification')
            def browser_requested():
                if browser.poll() is not None:
                    browser_log.flush(); browser_log.seek(0)
                    raise AssertionError('browser failed: ' + browser_log.read())
                return (root / 'browser-requested').exists()
            eventually(browser_requested, 'browser summary request for exact notification', timeout=45)
            eventually((models / 'processes').exists, 'held model')
            calls = [json.loads(line) for line in (models / 'runs.jsonl').read_text().splitlines()]
            assert len(calls) == 1 and work.SOURCE in calls[0]['prompt'], calls
            (models / 'release').touch()
            eventually((root / 'browser-passed').exists, 'actual Chromium headline')
            def gtk_headline():
                return any(name and work.HEADLINE in name for name in screen.tree(child.pid))
            eventually(gtk_headline, 'actual GTK AT-SPI headline')
            assert len((models / 'runs.jsonl').read_text().splitlines()) == 1
            assert (foreground / 'input').read_bytes() == b''
            (root / 'finish').touch()
            assert browser.wait(timeout=10) == 0
            browser_log.flush(); browser_log.seek(0)
            print(browser_log.read().strip())
            print('GTK AT-SPI shows same headline; both exact target requests shared one held model; PTY input 0')
            # Closing detail is deliberately omitted: main screen is cleaned up by the subprocess owner.


if __name__ == '__main__':
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:4]]
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net')]
    if len(sys.argv) == 7 and sys.argv[4] == '--isolated':
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[5:], strict=True))
        main(*paths)
    else:
        assert len(sys.argv) == 4
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
                        '--net', 'dbus-run-session', '--', sys.executable, str(Path(__file__).resolve()),
                        *(str(path) for path in paths), '--isolated', *namespaces], check=True)
