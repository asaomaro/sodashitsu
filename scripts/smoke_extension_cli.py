#!/usr/bin/env python3
"""Exercise the actual extension CLI against an isolated native server."""
import json
import os
from pathlib import Path
import selectors
import subprocess
import sys
import tempfile
import time
import urllib.request

assert len(sys.argv) == 4, 'expected absolute soda, sodactl and observer paths'
assert all(Path(arg).is_absolute() and Path(arg).is_file() for arg in sys.argv[1:])
soda, sodactl, observer = sys.argv[1:]


def line(stream):
    with selectors.DefaultSelector() as selector:
        selector.register(stream, selectors.EVENT_READ)
        assert selector.select(10), 'server startup timed out'
        value = stream.readline()
        assert value, 'server exited during startup'
    return json.loads(value)


with tempfile.TemporaryDirectory(prefix='soda-extension-cli-') as temporary:
    root = Path(temporary)
    home, config, data, cache, state = (root / name for name in ('home', 'config', 'data', 'cache', 'state'))
    for directory in (home, config, data, cache, state):
        directory.mkdir(mode=0o700)
    registration = state / 'extensions.json'
    registration.write_text(json.dumps({'schema_version': 1, 'extensions': [
        {'id': 'cli-observer', 'execution': {'kind': 'native', 'program': observer}}
    ]}), encoding='utf-8')
    registration.chmod(0o600)
    env = {'PATH': os.defpath, 'HOME': str(home), 'LANG': 'C.UTF-8',
           'XDG_CONFIG_HOME': str(config), 'XDG_DATA_HOME': str(data),
           'XDG_CACHE_HOME': str(cache)}
    process = subprocess.Popen([soda, 'serve', '--state-dir', str(state), '--listen', '127.0.0.1:0'],
                               cwd=home, env=env, stdout=subprocess.PIPE,
                               stderr=subprocess.PIPE, text=True)
    try:
        ready = line(process.stdout)
        assert ready['event'] == 'ready' and ready['api_version'] == 1
        url = ready['url']
        issued = line(process.stderr)
        assert issued['event'] == 'token_created'
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        request = urllib.request.Request(url + '/api/v1/login',
            data=json.dumps({'token': issued['token']}).encode(),
            headers={'Content-Type': 'application/json'}, method='POST')
        with opener.open(request, timeout=7) as response:
            assert response.status == 200 and json.load(response)['authenticated'] is True
            cookie = response.headers['Set-Cookie'].split(';', 1)[0]
        name, session = cookie.split('=', 1)
        assert name == 'soda_rust_session'
        env['SODA_SESSION'] = session

        def cli(*args, session_value=None):
            current = dict(env)
            if session_value is not None:
                current['SODA_SESSION'] = session_value
            return subprocess.run([sodactl, *args, '--url', url], cwd=home, env=current,
                                  capture_output=True, text=True, timeout=20)

        def observed(*args):
            result = cli('ext', *args)
            assert result.returncode == 0 and not result.stderr, (args, result.returncode, result.stderr)
            value = json.loads(result.stdout)
            assert value['phase'] == 'observed'
            return value['result']

        def running(previous=None):
            deadline = time.monotonic() + 10
            while True:
                listing = observed('list')
                rows = [row for row in listing['extensions'] if row['id'] == 'cli-observer']
                if (listing['ready'] and len(rows) == 1 and rows[0]['state'] == 'running'
                        and rows[0]['run_id'] and rows[0]['run_id'] != previous):
                    return rows[0]
                assert time.monotonic() < deadline, 'observer did not reach running state'
                time.sleep(.05)

        row = running()
        key, first_run = row['key'], row['run_id']
        assert key == 'user:cli-observer'
        deadline = time.monotonic() + 10
        while True:
            log = observed('log', 'cli-observer')
            assert log['key'] == key
            events = [json.loads(entry) for entry in log['lines'] if entry.startswith('{')]
            if any(event.get('event') == 'ready' and event.get('run_id') == first_run for event in events) and any(event.get('event') == 'verified' for event in events):
                break
            assert time.monotonic() < deadline, 'observer log did not become ready and verified'
            time.sleep(.05)
        assert observed('restart', 'cli-observer')['completed'] is True
        assert running(first_run)['run_id'] != first_run
        assert observed('log', key)['key'] == key
        assert observed('reload')['completed'] is True
        rejected = cli('ext', 'list', session_value='A' * 43)
        assert rejected.returncode == 3 and not rejected.stdout
        assert json.loads(rejected.stderr) == {'phase': 'rejected', 'code': 'auth_rejected'}
        existing = cli('session')
        assert existing.returncode == 0 and not existing.stderr
        assert json.loads(existing.stdout) == {'authenticated': True}
        process.terminate()
        process.communicate(timeout=12)
        assert process.returncode == 0, 'server shutdown failed'
    finally:
        if process.poll() is None:
            process.terminate()
            try:
                process.communicate(timeout=12)
            except subprocess.TimeoutExpired:
                process.kill()
                process.communicate(timeout=5)
print('native extension CLI smoke passed: list, log, restart, reload, auth and session')
