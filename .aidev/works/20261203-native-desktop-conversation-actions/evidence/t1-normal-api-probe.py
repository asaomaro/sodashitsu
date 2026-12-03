#!/usr/bin/env python3
"""Isolated ordinary soda server probe; argument is an absolute soda executable."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import uuid
from contextlib import ExitStack

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / 'scripts'))
from smoke_operator_requests import server, login
from native_ws import WebSocket


def fail(stage, action, response):
    raise AssertionError(f'{stage}: action={action}, response={response!r}')


def require(condition, stage, action, response):
    if not condition:
        fail(stage, action, response)


def wait_for(stage, action, function):
    deadline = time.monotonic() + 8
    last = None
    while time.monotonic() < deadline:
        last = function()
        if last:
            return last
        time.sleep(.05)
    fail(stage, action, last)


class Client:
    def __init__(self, url, cookie, stack):
        self.ws = WebSocket(url, cookie.split('=', 1)[1])
        stack.callback(self.ws.socket.close)
        self.id = 0
        self.last = 0

    def request(self, stage, method, params=None, expect_error=False):
        delay = .15 - (time.monotonic() - self.last)
        if delay > 0:
            time.sleep(delay)
        self.id += 1
        self.last = time.monotonic()
        response = self.ws.request(self.id, method, params, maximum=32768)
        if expect_error:
            require('error' in response and 'result' not in response, stage, method, response)
            return response
        require('error' not in response and 'result' in response, stage, method, response)
        return response['result']

    def get(self, device, stage):
        return self.request(stage, 'desktop_conversation_get', {'device_id': device})

    def state(self, device, desired, stage):
        deadline = time.monotonic() + 8
        current = None
        while time.monotonic() < deadline:
            current = self.get(device, stage)
            if current['state'] == desired:
                return current
        fail(stage, 'get ' + desired, current)

    def change(self, device, current, action, **fields):
        return dict(device_id=device, boot_id=current['boot_id'],
                    operation_id=current['operation_id'],
                    binding_revision=(current['binding'] or {}).get('binding_revision'),
                    action=action, **fields)

    def execute(self, change, outcome, stage):
        receipt = self.request(stage, 'desktop_conversation_change', change)
        require(receipt.get('status') in ('pending', 'complete'), stage, change['action'], receipt)
        deadline = time.monotonic() + 8
        while receipt.get('status') == 'pending' and time.monotonic() < deadline:
            receipt = self.request(stage, 'desktop_conversation_receipt',
                                   {'device_id': change['device_id'], 'operation_id': change['operation_id']})
        require(receipt == {'status': 'complete', 'outcome': outcome}, stage, change['action'], receipt)
        return receipt

    def snapshot(self, stage):
        result = self.request(stage, 'state_read')
        require('desktop_bindings' not in result and 'desktop_bindings' not in result['snapshot'],
                stage, 'state_read private fields', result)
        return result['snapshot']


def pid_at(path, stage):
    def read():
        try:
            return int(path.read_text().strip())
        except (FileNotFoundError, ValueError):
            return None
    return wait_for(stage, 'fixture started pid', read)


def gone(pid, stage):
    wait_for(stage, 'fixture pid exit ' + str(pid), lambda: not Path('/proc', str(pid)).exists())


def input_is(path, expected, stage):
    def read():
        try:
            data = path.read_bytes()
        except FileNotFoundError:
            return False
        return data == expected
    wait_for(stage, 'fixture input bytes ' + repr(expected), read)


def pane_ids(snapshot):
    return {pane['id'] for workspace in snapshot['workspaces']
            for tab in workspace['tabs'] for pane in tab['panes']}


def run(root):
    source = (REPO / 'crates/server/src/runtime/desktop_conversation/tests/fixture.rs').read_text()
    source = source.split('const SOURCE: &str = r#"', 1)[1].split('"#;', 1)[0]
    bin_dir = root / 'bin'
    bin_dir.mkdir()
    cfile = bin_dir / 'codex.c'
    cfile.write_text(source)
    subprocess.run(['/usr/bin/cc', '-std=c11', '-O2', '-Wall', '-Wextra', '-o',
                    str(bin_dir / 'codex'), str(cfile)], check=True, capture_output=True)
    search_path = str(bin_dir) + os.pathsep + os.defpath
    device, other = str(uuid.uuid4()), str(uuid.uuid4())
    actor_dir = root / 'state' / 'desktop-work' / device
    pids = []
    with server(root, search_path=search_path) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        client = Client(url, cookie, stack)
        empty = client.get(device, 'fresh')
        require(empty['state'] == 'uncreated' and empty['boot_id'] and empty['operation_id']
                and 'codex' in empty['engines'], 'fresh', 'get', empty)
        start = client.change(device, empty, 'start', engine='codex')
        client.execute(start, 'started', 'first start')
        ready = client.state(device, 'ready', 'first start')
        binding = ready['binding']
        require(binding and binding['agent_id'], 'first start', 'binding', ready)
        pids.append(pid_at(actor_dir / 'started', 'first start'))
        duplicate = client.request('duplicate start', 'desktop_conversation_change', start)
        require(duplicate == {'status': 'complete', 'outcome': 'started'}, 'duplicate start', 'start', duplicate)
        snap = client.snapshot('duplicate start')
        require(len(snap['workspaces']) == 1, 'duplicate start', 'workspaces', snap)
        other_state = client.get(other, 'other device')
        require(other_state['state'] == 'uncreated', 'other device', 'get', other_state)
        saved = json.loads((root / 'state' / 'session.json').read_text())
        require(len(saved.get('desktop_bindings', [])) == 1 and
                saved['desktop_bindings'][0]['run_id'] == binding['run_id'],
                'storage', 'desktop bindings', saved)
        body = '日本語の質問\n次の行です'
        expected = b'\x1b[200~' + body.encode() + b'\x1b[201~\r'
        send = client.change(device, ready, 'send', run_id=binding['run_id'],
                             agent_id=binding['agent_id'], text=body)
        client.execute(send, 'sent', 'send')
        input_is(actor_dir / 'input', expected, 'send')
        duplicate = client.request('duplicate send', 'desktop_conversation_change', send)
        require(duplicate == {'status': 'complete', 'outcome': 'sent'}, 'duplicate send', 'send', duplicate)
        time.sleep(.3)
        require((actor_dir / 'input').read_bytes() == expected, 'duplicate send', 'input', (actor_dir / 'input').read_bytes())
        (actor_dir / 'screen').write_text('approval')
        blocked = client.state(device, 'unavailable', 'approval')
        blocked_send = client.change(device, blocked, 'send', run_id=binding['run_id'],
                                     agent_id=binding['agent_id'], text=body)
        client.execute(blocked_send, 'not_sent', 'approval')
        require((actor_dir / 'input').read_bytes() == expected, 'approval', 'input', (actor_dir / 'input').read_bytes())
        blocked = client.state(device, 'unavailable', 'stop')
        stop = client.change(device, blocked, 'stop', run_id=binding['run_id'], agent_id=binding['agent_id'])
        client.execute(stop, 'stopped', 'stop')
        gone(pids[-1], 'stop')
        (actor_dir / 'screen').unlink()
        stopped = client.state(device, 'stopped', 'restart')
        restart = client.change(device, stopped, 'start', engine='codex')
        client.execute(restart, 'started', 'restart')
        new = client.state(device, 'ready', 'restart')['binding']
        require(new['run_id'] != binding['run_id'] and new['pane_id'] != binding['pane_id'], 'restart', 'new binding', new)
        require(binding['pane_id'] in pane_ids(client.snapshot('restart')), 'restart', 'old pane retained', binding)
        pids.append(pid_at(actor_dir / 'started', 'restart'))
        require(pids[-1] != pids[-2], 'restart', 'new pid', pids)
        old_boot = empty['boot_id']
    for pid in pids:
        gone(pid, 'shutdown')
    with server(root, search_path=search_path) as (url, token), ExitStack() as stack:
        require(token is None, 'reboot', 'existing auth', token)
        client = Client(url, cookie, stack)
        current = client.state(device, 'stopped', 'reboot')
        require(current['boot_id'] != old_boot and current['binding'], 'reboot', 'boot and binding', current)
        before = client.snapshot('reboot')
        require(not Path('/proc', str(pids[-1])).exists(), 'reboot', 'no automatic actor', pids)
        stale = client.change(device, current, 'start', engine='codex')
        stale['boot_id'] = old_boot
        client.request('stale boot', 'desktop_conversation_change', stale, expect_error=True)
        after = client.snapshot('stale boot')
        require(len(after['workspaces']) == len(before['workspaces']), 'stale boot', 'workspaces', after)
        current = client.get(device, 'post reboot start')
        client.execute(client.change(device, current, 'start', engine='codex'), 'started', 'post reboot start')
        current = client.state(device, 'ready', 'post reboot start')
        binding = current['binding']
        pids.append(pid_at(actor_dir / 'started', 'post reboot start'))
        body = '再起動後\n送信'
        client.execute(client.change(device, current, 'send', run_id=binding['run_id'],
                                     agent_id=binding['agent_id'], text=body), 'sent', 'post reboot send')
        input_is(actor_dir / 'input', b'\x1b[200~' + body.encode() + b'\x1b[201~\r', 'post reboot send')
        current = client.state(device, 'ready', 'post reboot stop')
        client.execute(client.change(device, current, 'stop', run_id=binding['run_id'],
                                     agent_id=binding['agent_id']), 'stopped', 'post reboot stop')
        gone(pids[-1], 'post reboot stop')
    for pid in pids:
        gone(pid, 'final shutdown')


if __name__ == '__main__':
    if len(sys.argv) != 2 or not Path(sys.argv[1]).is_absolute():
        raise SystemExit('usage: normal-api-probe.py /absolute/path/to/soda')
    with tempfile.TemporaryDirectory(prefix='soda-desktop-normal-') as temporary:
        run(Path(temporary))
    print('ordinary soda desktop conversation native API probe passed')
