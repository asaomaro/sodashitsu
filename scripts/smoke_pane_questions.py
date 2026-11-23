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


def assert_no_question_changes(screen):
    deadline = time.monotonic() + 0.25
    with selectors.DefaultSelector() as selector:
        selector.register(screen.socket, selectors.EVENT_READ)
        while (remaining := deadline - time.monotonic()) > 0 and selector.select(remaining):
            assert screen.event().get('event') != 'questions_changed'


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
                sender, responder, single = [WebSocket(url, cookie.split('=', 1)[1]) for _ in range(3)]
                for socket in (sender, responder, single):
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
                assert single.request(201, 'question_subscribe_single')['result']['questions'] == []
                assert single.request(202, 'question_subscribe')['error'] == {'code': 'invalid_request'}
                plain = dict(form, questions=form['questions'][:1])
                media = dict(plain, view={'text': '添付の確認文面', 'title': 'プレビュー'})
                for excluded in (form, media):
                    start(dict(args, form=excluded))
                    assert result() == {'status': 'unavailable', 'reason': 'no_screen'}

                start(dict(args, form=plain))
                assert single.event() == {'event': 'questions_changed'}
                [summary] = single.request(203, 'question_list')['result']['questions']
                assert single.request(204, 'question_read', {'id': summary['id']})['result']['form'] == plain
                answer = {'id': summary['id'], 'run_id': run, 'action': 'answer', 'answers': {'kind': 'run'}}
                stale = dict(answer, run_id='00000000-0000-4000-8000-000000000001')
                assert single.request(205, 'question_respond', stale)['error'] == {'code': 'not_found'}
                assert single.request(206, 'question_respond', answer)['result']['accepted']
                assert result() == {'status': 'answered', 'answers': answer['answers']}
                assert single.event() == {'event': 'questions_changed'}
                print('ok single screen accepted its form and refused other forms and a stale run', flush=True)

                assert responder.request(101, 'question_subscribe')['result']['questions'] == []
                start(dict(args, form=media))
                assert responder.event() == {'event': 'questions_changed'}
                assert_no_question_changes(single)
                [rich] = responder.request(107, 'question_list')['result']['questions']
                assert single.request(207, 'question_list')['result']['questions'] == []
                rich_id = {'id': rich['id']}
                unavailable = {'code': 'not_found'}
                assert single.request(208, 'question_read', rich_id)['error'] == unavailable
                media_ref = {'question_id': rich['id'], 'run_id': run, 'media_id': 0, 'offset': 0}
                assert single.request(209, 'question_media_read', media_ref)['error'] == unavailable
                cancel = dict(rich_id, run_id=run, action='cancel')
                assert single.request(210, 'question_respond', cancel)['error'] == unavailable
                assert responder.request(108, 'question_read', rich_id)['result']['presentation']['media']
                assert responder.request(109, 'question_media_read', media_ref)['result']['data_base64']
                assert responder.request(110, 'question_respond', cancel)['result']['accepted']
                assert result() == {'status': 'cancelled', 'reason': 'screen_cancelled'}
                assert responder.request(111, 'question_list')['result']['questions'] == []
                assert_no_question_changes(single)
                print('ok a full screen retained access to rich forms while the single screen could not inspect or cancel them',
                      flush=True)
                start(args)
                for _ in range(2):
                    assert responder.event() == {'event': 'questions_changed'}
                    questions = responder.request(102, 'question_list')['result']['questions']
                    if questions:
                        break
                else:
                    raise AssertionError('the new rich question did not reach the full screen')
                [question] = questions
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
