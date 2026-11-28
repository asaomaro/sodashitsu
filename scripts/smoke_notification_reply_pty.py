"""Isolated ordinary-WS explicit notification reply and same-session receipt."""
from contextlib import ExitStack
from itertools import count
import json
import os
import subprocess
from pathlib import Path
import shlex
import sys
import tempfile
import time
import uuid

import smoke_notification_work_fixture as work
import smoke_machine_ssh as ssh
from smoke_agent_conversation import login
from smoke_agent_extra_detection import observe, output, with_socket
from smoke_web_preview_registration import pane


def wait(predicate, name, timeout=15):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(.05)
    raise AssertionError('timed out: ' + name)


def main(soda, cli, partial, lost_partial=False):
    ssh.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix='soda-reply-receipt-') as tmp, ExitStack() as stack:
        root = Path(tmp)
        home, project, foreground, models = (root / x for x in ('home', 'project', 'foreground', 'models'))
        for folder in (home, project, foreground, models):
            folder.mkdir(mode=0o700)
        records = home / '.claude/projects/fixture'
        records.mkdir(mode=0o700, parents=True)
        (records / (work.SESSION + '.jsonl')).write_text(json.dumps({
            'sessionId':work.SESSION, 'message':{'role':'user','content':work.SOURCE}}) + '\n')
        work.cli_program(models)
        env = {'PATH':str(models)+':/usr/bin:/bin', 'HOME':str(home),
               'TMPDIR':str(root), 'LANG':'C.UTF-8'}
        _, url, token = stack.enter_context(ssh.server(root / 'state', env, project))
        terminal, target = pane(stack, url, token, project)
        cookie, other_cookie = login(url, token), login(url, token)
        def socket(cookie):
            s = with_socket(url, cookie)
            stack.callback(s.socket.close)
            return s
        first, other = socket(cookie), socket(other_cookie)
        ids = count(100)
        command = work.pane_fixture(foreground, cli)
        if partial:
            script = command[1]
            body = script.read_text()
            before = '        received.write(data)'
            assert before in body
            repaint = '\n        os.write(1, b"\\x1b[2J\\x1b[HBusy working")'
            if lost_partial:
                repaint = ("\n        (folder / 'body-received').touch()"
                           "\n        while not (folder / 'repaint').exists(): __import__('time').sleep(.002)"
                           + repaint)
            script.write_text(body.replace(before, before + repaint))
        output(terminal, target, shlex.join(map(str, command)) + '\n')
        wait((foreground / 'ready').exists, 'foreground ready')
        status, observed = observe(url, cookie, target)
        assert status == 200 and observed['agent']['kind'] == 'claude', observed
        notice = work.result(first, ids, 'notification_current', target)['notice']
        assert notice and notice['kind'] == 'waiting', notice
        selected = dict(target, notice_id=notice['notice_id'])
        summary = work.fetch(first, ids, selected, {'disabled'})
        assert summary['status'] == 'disabled' and summary['agent_id']
        assert not (models / 'runs.jsonl').exists()
        attempt = dict(selected, agent_id=summary['agent_id'], attempt_id=str(uuid.uuid4()))
        text = '修正を確認してください。\n続けてください。'
        time.sleep(.3)
        expected_body = b'\x1b[200~' + text.encode() + b'\x1b[201~'
        if lost_partial:
            # Send the actual request without reading its acceptance response.
            first.send(1, json.dumps({'id':next(ids), 'method':'notification_reply',
                                      'params':dict(attempt, text=text)}).encode())
            wait((foreground / 'body-received').exists, 'body physically received')
            assert (foreground / 'input').read_bytes() == expected_body
            first.socket.close()
            replacement = socket(cookie)
            pending = replacement.request(next(ids), 'notification_reply_status', attempt)
            assert pending.get('result', {}).get('state') == 'pending', pending
            assert all(pending['result'].get(key) == value for key, value in attempt.items()), pending
            current = replacement.request(next(ids), 'notification_current', target)
            assert current.get('result', {}).get('notice') is None, current
            print('lost partial: body received, original socket dropped unread, same-session pending, notice retired', flush=True)
            (foreground / 'repaint').touch()
        else:
            admitted = first.request(next(ids), 'notification_reply', dict(attempt, text=text))
            assert admitted.get('result', {}).get('state') == 'pending', admitted
            first.socket.close()
            replacement = socket(cookie)
        expected = expected_body if partial else expected_body + b'\r'
        outcome = 'partial' if partial else 'written'
        def complete():
            response = replacement.request(next(ids), 'notification_reply_status', attempt)
            result = response.get('result')
            assert result and result['state'] in ('pending', outcome), response
            return result if result['state'] == outcome else None
        receipt = wait(complete, 'same-session receipt')
        assert all(receipt.get(key) == value for key, value in attempt.items()), receipt
        wait(lambda: (foreground / 'input').read_bytes() == expected, 'exact paste and expected Enter')
        received = (foreground / 'input').read_bytes()
        assert received == expected
        if partial:
            assert receipt['bytes'] == len(expected_body), receipt
        forbidden = other.request(next(ids), 'notification_reply_status', attempt)
        assert 'error' in forbidden and 'result' not in forbidden, forbidden
        altered = replacement.request(next(ids), 'notification_reply_status',
                                      dict(attempt, attempt_id=str(uuid.uuid4())))
        assert 'error' in altered and 'result' not in altered, altered
        repeated = replacement.request(next(ids), 'notification_reply', dict(attempt, text=text))
        assert 'error' in repeated or repeated.get('result', {}).get('state') == 'already_attempted', repeated
        time.sleep(.5)
        assert (foreground / 'input').read_bytes() == expected
        print(f'real PTY: {outcome} with exact bytes ({len(received)});  same-session receipt, other session and changed attempt denied; replay adds zero bytes')


if __name__ == '__main__':
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:3]]
    if len(sys.argv) == 5 and sys.argv[3] == '--isolated':
        assert os.readlink('/proc/self/ns/net') != sys.argv[4]
        main(*paths, partial=False)
        main(*paths, partial=True)
        main(*paths, partial=True, lost_partial=True)
    else:
        assert len(sys.argv) == 3
        subprocess.run(['unshare', '--user', '--map-root-user', '--net', '--', 'bash', '-c',
                        'ip link set lo up; exec "$@"', 'fixture', sys.executable,
                        str(Path(__file__).resolve()), *(str(path) for path in paths),
                        '--isolated', os.readlink('/proc/self/ns/net')], check=True)
