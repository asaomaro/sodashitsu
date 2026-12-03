#!/usr/bin/env python3
"""Exercise the real authenticated reminder owner with isolated server state."""
import json
from pathlib import Path
import sys
import tempfile
import time
import uuid
from urllib.error import HTTPError
from urllib.request import Request
from smoke_schedule_runtime import OPENER, SCHEDULES, clock, http, line, make_job, select, start, stop, until


def main(soda, root):
    (root / 'home').mkdir(); project = root / 'workspace'; project.mkdir()
    a, b, first, cancelled, offline = (str(uuid.uuid4()) for _ in range(5))
    base = lambda device: '/api/v1/desktop-reminders/' + device
    def login(url, token):
        return http(url, 'POST', '/api/v1/login', {'token': token})[1]['Set-Cookie'].split(';', 1)[0]
    with start(soda, root) as (process, url):
        token = line(process.stderr)['token']; cookie = login(url, token)
        def call(method, path, body=None, expected=200): return http(url, method, path, body, cookie, expected)[0]
        http(url, 'GET', base(a), expected=401)
        payload = lambda id, due: {'id': id, 'due_at_ms': due, 'title': '予定', 'body': '本文'}
        call('POST', base(a)+'/reservations', payload(first, clock()+1500), 201)
        call('POST', base(a)+'/reservations', payload(cancelled, clock()+1500), 201)
        call('DELETE', base(b)+'/reservations/'+cancelled, expected=404)
        call('DELETE', base(a)+'/reservations/'+cancelled)
        arrival = until(lambda: next((x for x in call('GET',base(a))['inbox'] if x['id']==first), None))
        assert arrival['body']=='本文' and not call('GET',base(b))['inbox']
        call('DELETE',base(a)+'/reservations/'+first)
        assert call('GET',base(a))['inbox'][0]['id']==first
        call('POST',base(b)+'/inbox/'+first+'/ack',expected=404)
        call('POST',base(a)+'/inbox/'+first+'/ack')
        assert not call('GET',base(a))['inbox']
        batch = [str(uuid.uuid4()) for _ in range(6)]
        due = clock() + 3500
        for item in batch:
            call('POST',base(a)+'/reservations',payload(item,due),201)
        assert clock() < due, 'batch must be created before its common deadline'
        remaining = max(0, due + 2200 - clock()) / 1000
        observed = until(lambda: (rows if len(rows := call('GET',base(a))['inbox']) == 6 else None), timeout=remaining)
        assert {row['id'] for row in observed} == set(batch)
        assert len({row['arrival_revision'] for row in observed}) == 1
        for item in batch:
            call('DELETE',base(a)+'/reservations/'+item)
            call('POST',base(a)+'/inbox/'+item+'/ack')
        assert not call('GET','/api/v1/state')['snapshot']['workspaces']
        call('POST',base(a)+'/reservations',payload(offline,clock()+2500),201)
        workspace=call('POST','/api/v1/workspaces',{'cwd':str(project),'shell':'/bin/sh'},201)['workspace_id']
        job=call('POST',SCHEDULES,make_job(workspace,'printf REMINDER_COEXIST'),201)['id']
        run=call('POST',SCHEDULES+'/'+job+'/run',expected=202)['id']
        finished=until(lambda:select(call('GET',SCHEDULES),run=run,finished=True))
        assert finished['state']['output']=='REMINDER_COEXIST'
        stop(process)
    time.sleep(3)
    with start(soda,root) as (process,url):
        cookie=login(url,token)
        def call(method,path,body=None,expected=200): return http(url,method,path,body,cookie,expected)[0]
        inbox=until(lambda:call('GET',base(a))['inbox'])
        assert [row['id'] for row in inbox]==[offline]
        call('POST',base(a)+'/inbox/'+offline+'/ack');stop(process)
    with start(soda,root) as (process,url):
        cookie=login(url,token); assert not http(url,'GET',base(a),cookie=cookie)[0]['inbox'];stop(process)
    (root/'state'/'desktop-reminders.json').write_text('{bad')
    with start(soda,root) as (process,url):
        cookie=login(url,token);http(url,'GET',base(a),cookie=cookie,expected=503)
        assert http(url,'GET',SCHEDULES,cookie=cookie)[0]['runs'];stop(process)
    print('ok isolated authenticated reminders, restart, device separation, schedules and corrupt state')

def escape_budget_smoke(soda, root):
    (root / 'home').mkdir()
    devices = [str(uuid.uuid4()) for _ in range(4)]
    base = lambda device: '/api/v1/desktop-reminders/' + device
    with start(soda, root) as (process, url):
        token = line(process.stderr)['token']
        cookie = http(url, 'POST', '/api/v1/login', {'token': token})[1]['Set-Cookie'].split(';', 1)[0]
        due = clock() + 3600000
        accepted = []
        for n in range(256):
            device = devices[n // 64]
            payload = {'id': str(uuid.uuid4()), 'due_at_ms': due, 'title': 'x', 'body': '\u0001' * 4096}
            request = Request(url + base(device) + '/reservations', method='POST',
                              data=json.dumps(payload).encode(),
                              headers={'Content-Type': 'application/json', 'Cookie': cookie})
            try:
                response = OPENER.open(request, timeout=5)
            except HTTPError as denied:
                response = denied
            with response:
                status = response.status
                response.read()
            if status == 413:
                rejected = payload['id']
                break
            assert status == 201, status
            accepted.append(payload['id'])
        else:
            raise AssertionError('escaped bodies did not exhaust the byte budget')
        assert 64 < len(accepted) < 256
        rows = [row for device in devices for row in http(url, 'GET', base(device), cookie=cookie)[0]['reservations']]
        assert {row['id'] for row in rows} == set(accepted)
        assert all(row['id'] != rejected and row['body'] == '\u0001' * 4096 for row in rows)
        stop(process)
    with start(soda, root) as (process, url):
        cookie = http(url, 'POST', '/api/v1/login', {'token': token})[1]['Set-Cookie'].split(';', 1)[0]
        rows = [row for device in devices for row in http(url, 'GET', base(device), cookie=cookie)[0]['reservations']]
        assert {row['id'] for row in rows} == set(accepted)
        stop(process)
    print('ok escaped reminder byte budget, rejection and restart')

if __name__=='__main__':
    with tempfile.TemporaryDirectory(prefix='soda-reminders-runtime-') as directory:
        soda = str(Path(sys.argv[1]).resolve(strict=True))
        main(soda, Path(directory))
    with tempfile.TemporaryDirectory(prefix='soda-reminders-budget-') as directory:
        escape_budget_smoke(soda, Path(directory))
