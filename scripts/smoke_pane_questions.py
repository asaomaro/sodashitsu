#!/usr/bin/env python3
"""Run the packaged sodactl in an owned PTY and respond through a real WebSocket."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import selectors
import subprocess
import sys
import tempfile
import time
import urllib.request

from native_ws import WebSocket


SODA, SODACTL = (Path(path).resolve(strict=True) for path in sys.argv[1:3])
PROBE = r"""
import json
import os
from pathlib import Path
import subprocess
import sys
import termios

stream = sys.stdin.fileno()
tty = termios.tcgetattr(stream)
tty[3] &= ~termios.ECHO
termios.tcsetattr(stream, termios.TCSANOW, tty)
Path('ready').touch()
for line in sys.stdin:
    request = json.loads(line)
    if request['command'] == 'ask':
        args = ['ask', '--timeout', str(request['timeout'])]
        data = json.dumps(request['form']).encode()
    else:
        args = ['pane', 'status', '--current']
        data = None
    result = subprocess.run([sys.argv[1], *args], input=data, capture_output=True, timeout=6)
    secret = os.environ['SODA_PANE_CAPABILITY'].encode()
    assert secret not in result.stdout and secret not in result.stderr
    clean = 'SODA_TOKEN' not in os.environ and 'SODA_SESSION' not in os.environ
    pending = Path('result.tmp')
    pending.write_text(json.dumps({'code': result.returncode,
        'out': result.stdout.decode(), 'err': result.stderr.decode(), 'clean': clean}))
    pending.replace('result.json')
"""


def readiness(stream):
    with selectors.DefaultSelector() as selector:
        selector.register(stream, selectors.EVENT_READ)
        assert selector.select(8), 'isolated server did not become ready'
        return json.loads(stream.readline())


def wait(path):
    deadline = time.monotonic() + 6
    while not path.exists():
        assert time.monotonic() < deadline, 'private PTY did not finish the request'
        time.sleep(.01)


def exercise(root):
    (root / 'probe.py').write_text(PROBE)
    wrapper = root / 'shell'
    wrapper.write_text(f"#!/bin/sh\nexec /usr/bin/python3 '{root / 'probe.py'}' '{SODACTL}'\n")
    wrapper.chmod(0o700)
    env = {'HOME': str(root), 'PATH': os.defpath, 'LANG': 'C.UTF-8',
           'SODA_TOKEN': 'injected-login-material', 'SODA_SESSION': 'injected-session-material'}
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    with subprocess.Popen([SODA, 'serve', '--state-dir', root / 'state', '--listen', '127.0.0.1:0'],
                          cwd=root, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
        complete = False
        try:
            ready = readiness(process.stdout)
            token = readiness(process.stderr)
            assert ready['event'] == 'ready' and token['event'] == 'token_created'
            url = ready['url']

            def http(path, payload, cookie=None):
                headers = {'Content-Type': 'application/json'}
                if cookie:
                    headers['Cookie'] = cookie
                request = urllib.request.Request(url + path, headers=headers,
                                                 data=None if payload is None else json.dumps(payload).encode())
                with opener.open(request, timeout=5) as response:
                    return json.loads(response.read()), response.headers

            _, headers = http('/api/v1/login', {'token': token['token']})
            cookie = headers['Set-Cookie'].split(';', 1)[0]
            created, _ = http('/api/v1/workspaces', {'cwd': str(root), 'shell': str(wrapper)}, cookie)
            status, _ = http(f"/api/v1/panes/{created['pane_id']}/status", None, cookie)
            pane, run = created['pane_id'], status['run_id']
            wait(root / 'ready')
            result_path = root / 'result.json'
            form = {'title': '<literal> 外部PTY', 'questions': [
                {'id': 'kind', 'label': '選択', 'type': 'single', 'required': True,
                 'options': [{'value': 'run', 'label': '実行'}]},
                {'id': 'note', 'label': '補足', 'type': 'text', 'required': False}]}
            args = {'command': 'ask', 'timeout': 5000, 'form': form}

            with ExitStack() as stack:
                sender, responder = [WebSocket(url, cookie.split('=', 1)[1]) for _ in range(2)]
                for socket in (sender, responder):
                    stack.callback(socket.socket.close)

                def start(arguments):
                    result_path.unlink(missing_ok=True)
                    sender.input(pane, run, json.dumps(arguments).encode() + b'\n')

                def result(expected=0):
                    wait(result_path)
                    observed = json.loads(result_path.read_bytes())
                    assert observed['clean'] and observed['code'] == expected
                    return json.loads(observed['out']) if expected == 0 else observed

                start(args)
                assert result() == {'status': 'unavailable', 'reason': 'no_screen'}
                assert responder.request(101, 'question_subscribe')['result']['questions'] == []
                start(args)
                change = responder.event()
                assert change == {'event': 'questions_changed'}
                question = responder.request(102, 'question_list')['result']['questions'][0]
                assert question['origin']['pane_id'] == pane and question['origin']['run_id'] == run
                assert 'form' not in question
                content = responder.request(103, 'question_read', {'id': question['id']})['result']
                assert content == {'question': question, 'form': form}
                response = {'id': question['id'], 'run_id': run, 'action': 'answer',
                            'answers': {'kind': 'run', 'note': '確認済み\n次の行'}}
                assert responder.request(104, 'question_respond', response)['result']['accepted']
                assert result() == {'status': 'answered', 'answers': response['answers']}
                assert responder.request(105, 'question_list')['result']['questions'] == []

                start(dict(args, timeout=100))
                assert result() == {'status': 'timeout'}
                start(dict(args, form={'title': 'bad', 'questions': []}))
                invalid = result(2)
                assert not invalid['out'] and json.loads(invalid['err'])['error']

                start({'command': 'status'})
                assert result()['result']['run_id'] == run
            complete = True
        finally:
            if process.poll() is None:
                process.terminate()
            try:
                _, stderr = process.communicate(timeout=12)
            except subprocess.TimeoutExpired:
                process.kill()
                process.communicate(timeout=5)
                if complete:
                    raise
            if complete:
                assert process.returncode == 0 and not stderr


with tempfile.TemporaryDirectory(prefix='soda-pane-questions-') as temporary:
    exercise(Path(temporary))
print('native pane questions smoke passed: actual PTY and CLI, normal WebSocket, reply, timeout, no screen and clean stop')
