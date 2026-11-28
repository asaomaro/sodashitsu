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
import threading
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


def main(soda, cli):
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
        first, second, other = socket(cookie), socket(cookie), socket(other_cookie)
        ids = count(100)
        output(terminal, target, shlex.join(map(str, work.pane_fixture(foreground, cli))) + '\n')
        wait((foreground / 'ready').exists, 'foreground ready')
        status, observed = observe(url, cookie, target)
        assert status == 200 and observed['agent']['kind'] == 'claude', observed
        notice = work.result(first, ids, 'notification_current', target)['notice']
        assert notice and notice['kind'] == 'waiting', notice
        selected = dict(target, notice_id=notice['notice_id'])
        summary = work.fetch(first, ids, selected, {'disabled'})
        assert summary['status'] == 'disabled' and summary['agent_id']
        attempts = [dict(selected, agent_id=summary['agent_id'], attempt_id=str(uuid.uuid4())) for _ in range(2)]
        texts = ['先の返信を確認してください。', '競合する返信を確認してください。']
        sockets = [first, second]
        time.sleep(.5)
        barrier = threading.Barrier(3)
        errors = []
        def submit(index):
            try:
                barrier.wait(timeout=5)
                packet = {'id': 700 + index, 'method': 'notification_reply',
                          'params': dict(attempts[index], text=texts[index])}
                sockets[index].send(1, json.dumps(packet).encode())
            except Exception as error:
                errors.append(repr(error))
        threads = [threading.Thread(target=submit, args=(i,)) for i in range(2)]
        for thread in threads: thread.start()
        barrier.wait(timeout=5)
        for thread in threads: thread.join(timeout=5)
        assert all(not thread.is_alive() for thread in threads) and not errors, errors
        # Do not read either admission response. Physical body arrival proves that
        # one claim was accepted before both connections are dropped.
        body = wait(lambda: (foreground / 'input').read_bytes(), 'first actual PTY bytes')
        assert not body.endswith(b'\r'), body
        first.socket.close()
        second.socket.close()
        replacement = socket(cookie)
        observations = [[], []]
        results = [None, None]
        def inspect():
            for i, attempt in enumerate(attempts):
                response = replacement.request(next(ids), 'notification_reply_status', attempt)
                if 'result' in response:
                    result = response['result']
                    assert all(result.get(key) == value for key, value in attempt.items()), result
                    assert result['state'] in ('pending', 'written', 'unwritten', 'partial', 'unknown'), result
                    observations[i].append(result['state'])
                    results[i] = result
                else:
                    assert 'error' in response, response
            winners = [i for i, result in enumerate(results) if result and result['state'] == 'written']
            return winners if winners else None
        winners = wait(inspect, 'same-session settled receipt')
        assert len(winners) == 1, (winners, results, observations)
        winner = winners[0]
        expected = b'\x1b[200~' + texts[winner].encode() + b'\x1b[201~\r'
        wait(lambda: (foreground / 'input').read_bytes() == expected, 'one exact body and Enter')
        loser = 1 - winner
        assert results[loser] is None, (results, observations)
        denied = other.request(next(ids), 'notification_reply_status', attempts[winner])
        assert 'error' in denied and 'result' not in denied, denied
        changed = dict(attempts[winner], attempt_id=str(uuid.uuid4()))
        unavailable = replacement.request(next(ids), 'notification_reply_status', changed)
        assert 'error' in unavailable and 'result' not in unavailable, unavailable
        repeat = replacement.request(next(ids), 'notification_reply', dict(changed, text='追加送信は禁止'))
        assert 'error' in repeat or repeat.get('result', {}).get('state') == 'already_attempted', repeat
        time.sleep(1.3)
        assert (foreground / 'input').read_bytes() == expected
        print('concurrent same-session sends: both frames sent without reading; winner socket disconnected after physical body before reading admission; exact same-session receipt written; one body and CR; losing attempt has no receipt; changed attempt adds zero bytes; other session denied')
        print('winner=', winner, 'receipt_states=', observations, 'physical_bytes=', len(expected), 'loser_status=', results[loser])



if __name__ == '__main__':
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:3]]
    if len(sys.argv) == 5 and sys.argv[3] == '--isolated':
        assert os.readlink('/proc/self/ns/net') != sys.argv[4]
        main(*paths)
    else:
        assert len(sys.argv) == 3
        subprocess.run(['unshare', '--user', '--map-root-user', '--net', '--', 'bash', '-c',
                        'ip link set lo up; exec "$@"', 'fixture', sys.executable,
                        str(Path(__file__).resolve()), *(str(path) for path in paths),
                        '--isolated', os.readlink('/proc/self/ns/net')], check=True)
