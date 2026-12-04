#!/usr/bin/env python3
"""Actual native session/PJ setup and readonly inspection in a private process."""
from pathlib import Path
from native_ws import WebSocket
import json
import os
import selectors
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import uuid

assert len(sys.argv) == 2, 'expected an absolute soda binary'
binary = Path(sys.argv[1]).resolve()
# The product's fixed system source has no caller-configurable override. Never
# enumerate a real installation when running this process fixture.
assert not os.path.lexists('/etc/codex/skills'), 'process fixture requires an absent system Codex skills root'
processes = []


def line(stream):
    with selectors.DefaultSelector() as selector:
        selector.register(stream, selectors.EVENT_READ)
        assert selector.select(10), 'owned inspection server ready timeout'
        value = stream.readline()
        assert value, 'owned inspection server exited before ready'
    return json.loads(value)


def start(state, env):
    process = subprocess.Popen(
        [str(binary), 'serve', '--state-dir', str(state), '--listen', '127.0.0.1:0'],
        cwd=env['HOME'], env=env, stdout=subprocess.PIPE,
        stderr=subprocess.PIPE, text=True)
    processes.append(process)
    ready = line(process.stdout)
    assert ready['event'] == 'ready' and ready['api_version'] == 1
    return process, ready['url']


def stop(process):
    process.terminate()
    process.communicate(timeout=12)
    assert process.returncode == 0, 'owned inspection shutdown failed'


try:
    with tempfile.TemporaryDirectory(prefix='soda-work-inspection-process-') as temporary:
        root = Path(temporary)
        project = root / 'project'
        skill = project / '.agents/skills/example'
        skill.mkdir(parents=True)
        (project / '.git').mkdir()
        (project / 'AGENTS.md').write_text('private project rule\n')
        skill_text = '---\nname: example\ndescription: private metadata\n---\n日本語本文\n'
        (skill / 'SKILL.md').write_text(skill_text)
        (skill / 'resource.txt').write_text('private resource\n')
        home = root / 'home'
        home.mkdir()
        user_skill = home / '.agents/skills/user'
        user_skill.mkdir(parents=True)
        (user_skill / 'SKILL.md').write_text('---\nname: user\ndescription: private user source\n---\nuser\n')
        codex = root / 'codex'
        codex.mkdir()
        (codex / 'AGENTS.md').write_text('private engine rule\n')
        claude = root / 'claude'
        (claude / 'skills/claude').mkdir(parents=True)
        (claude / 'skills/claude/SKILL.md').write_text('---\nname: claude\ndescription: private Claude source\n---\nClaude本文\n')
        (claude / 'CLAUDE.md').write_text('private Claude rule\n')
        env = {
            'PATH': os.defpath, 'HOME': str(home), 'CODEX_HOME': str(codex),
            'CLAUDE_CONFIG_DIR': str(claude), 'LANG': 'C.UTF-8',
            'XDG_CONFIG_HOME': str(root / 'config'),
            'XDG_DATA_HOME': str(root / 'data'),
            'XDG_CACHE_HOME': str(root / 'cache'),
        }
        shell = root / 'owned-shell'
        shell.write_text('#!/bin/sh\nexec /bin/cat\n')
        shell.chmod(0o700)
        process, url = start(root / 'state', env)
        issued = line(process.stderr)
        assert issued['event'] == 'token_created'
        token = issued['token']
        cookie = None
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

        def request(path, payload=None, expected=200, grant=None):
            headers = {}
            if cookie:
                headers['Cookie'] = cookie
            if grant:
                headers['Soda-Connection-Id'] = grant
            data = None
            if payload is not None:
                headers['Content-Type'] = 'application/json'
                data = json.dumps(payload, ensure_ascii=False, separators=(',', ':')).encode()
            req = urllib.request.Request(url + path, data=data, headers=headers,
                                         method='POST' if payload is not None else 'GET')
            try:
                response = opener.open(req, timeout=7)
            except urllib.error.HTTPError as failure:
                response = failure
            with response:
                assert response.status == expected, 'unexpected native inspection HTTP status'
                assert response.headers['Cache-Control'] == 'no-store'
                raw = response.read(3 * 1024 * 1024 + 16385)
                assert len(raw) <= 3 * 1024 * 1024 + 16384
                return json.loads(raw), response.headers

        assert request('/api/v1/work/unknown', {}, 401)[0] == {'error': {'code': 'authentication_required'}}
        _, headers = request('/api/v1/login', {'token': token})
        cookie = headers['Set-Cookie'].split(';', 1)[0]
        created, _ = request('/api/v1/workspaces', {'cwd': str(project), 'shell': str(shell)}, 201)
        workspace = created['workspace_id']
        live = WebSocket(url, cookie.split('=', 1)[1])
        catalogue, _ = request('/api/v1/apps/catalog', {'workspace_id': workspace}, grant=live.connection)
        operation = str(uuid.uuid4())
        request('/api/v1/apps/change', {
            'operation_id': operation, 'expected_revision': catalogue['source_revision'],
            'change': {'kind': 'set_project', 'workspace_id': workspace, 'project_dir': str(project)},
        }, 202, live.connection)
        deadline = time.monotonic() + 4
        while True:
            result, _ = request('/api/v1/apps/operation', {'operation_id': operation}, grant=live.connection)
            if result['status'] in ('succeeded', 'rejected', 'uncertain'):
                break
            assert time.monotonic() < deadline, 'actual private PJ setup did not settle'
            time.sleep(.01)
        assert result['status'] == 'succeeded' and result['effect'] == 'applied'

        def work(method, value, expected=200):
            return request('/api/v1/work/' + method, value, expected)[0]

        stamp_pairs = []
        for probe_index in range(3):
            first, _ = request('/api/v1/apps/catalog', {'workspace_id': workspace}, grant=live.connection)
            transient = WebSocket(url, cookie.split('=', 1)[1])
            assert transient.connection != live.connection
            observed = transient.state()
            assert observed['snapshot']['workspaces'][0]['project_dir'] == str(project)
            transient.close()
            second, _ = request('/api/v1/apps/catalog', {'workspace_id': workspace}, grant=live.connection)
            assert (first['epoch'], first['source_revision']) == (second['epoch'], second['source_revision']), 'readonly state connection advanced source'
            stamp_pairs.append([first['source_revision'], second['source_revision']])
        print('actual pre/post Source stamps around transient state_read WS: ' + json.dumps(stamp_pairs), flush=True)
        catalogue = work('inspect', {'workspace_id': workspace, 'kind': 'codex'})
        chosen = next(s for s in catalogue['skills'] if s['name'] == 'example')
        assert {'example', 'user'} <= {s['name'] for s in catalogue['skills']}
        assert 'engine' in {r['source']['role'] for r in catalogue['rules']}
        assert '日本語本文' not in json.dumps(catalogue, ensure_ascii=False)
        selected = {'catalogue_id': catalogue['catalogue_id'], 'item_id': chosen['id'], 'path': None}
        assert work('read', selected)['text'] == skill_text
        assert work('read', dict(selected, path='resource.txt'))['text'] == 'private resource\n'
        assert work('read', dict(selected, path='../AGENTS.md'), 400) == {'error': {'code': 'work_invalid'}}
        assert work('inspect', {'workspace_id': workspace, 'kind': 'codex', 'root': '/'}, 400) == {'error': {'code': 'work_invalid'}}
        (skill / 'SKILL.md').write_text('changed\n')
        assert work('read', selected, 409) == {'error': {'code': 'work_changed'}}
        (skill / 'SKILL.md').write_text(skill_text)
        catalogue = work('inspect', {'workspace_id': workspace, 'kind': 'codex'})
        chosen = next(s for s in catalogue['skills'] if s['name'] == 'example')
        selected = {'catalogue_id': catalogue['catalogue_id'], 'item_id': chosen['id'], 'path': None}
        claude_catalogue = work('inspect', {'workspace_id': workspace, 'kind': 'claude'})
        assert 'claude' in {s['name'] for s in claude_catalogue['skills']}
        assert work('read', selected)['text'] == skill_text
        live.close()
        stop(process)
        process, url = start(root / 'state', env)
        assert work('read', selected, 404) == {'error': {'code': 'work_not_found'}}
        restored, _ = request('/api/v1/state')
        assert restored['snapshot']['workspaces'][0]['project_dir'] == str(project)
        fresh = work('inspect', {'workspace_id': workspace, 'kind': 'codex'})
        assert fresh['catalogue_id'] != catalogue['catalogue_id']
        fresh_skill = next(s for s in fresh['skills'] if s['name'] == 'example')
        assert work('read', {'catalogue_id': fresh['catalogue_id'], 'item_id': fresh_skill['id'], 'path': None})['text'] == skill_text
        stop(process)
    print('native work inspection process smoke passed: actual session/WS PJ, fixed private sources, metadata/read/resource, fixed errors, normal restart, fresh IDs and joined shutdown')
finally:
    for process in processes:
        if process.poll() is None:
            process.kill()
            process.communicate(timeout=5)
