#!/usr/bin/env python3
"""Actual native session/PJ setup and readonly inspection in a private process."""
from pathlib import Path
from native_ws import WebSocket
import json
import hashlib
import stat
import os
import selectors
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import uuid

def main():
    assert len(sys.argv) == 3, 'expected absolute soda and sodactl binaries'
    assert all(Path(arg).is_absolute() for arg in sys.argv[1:]), 'binary paths must be absolute'
    binary = Path(sys.argv[1]).resolve()
    cli_binary = Path(sys.argv[2]).resolve()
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
            marker = root / 'candidate-executed'
            candidate = skill / 'candidate.sh'
            candidate.write_text('#!/bin/sh\ntouch ' + str(marker) + '\n')
            candidate.chmod(0o700)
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

            # Snapshot only the private source trees, including directory and file modes.
            # The sole intentional modification below is the SKILL.md change/restoration.
            def source_snapshot():
                result = {}
                for base in (project, home, codex, claude):
                    for entry in (base, *sorted(base.rglob('*'))):
                        st = entry.lstat()
                        assert not entry.is_symlink()
                        result[str(entry)] = (stat.S_IMODE(st.st_mode),
                                              entry.read_bytes() if entry.is_file() else None)
                return result

            initial_sources = source_snapshot()
            cli_env = {**env, 'SODA_SESSION': cookie.split('=', 1)[1]}

            def cli(args, exit_code=0, phase=None, code=None):
                result = subprocess.run([str(cli_binary), 'workspace', *args, '--url', url],
                                        cwd=root, env=cli_env, stdin=subprocess.DEVNULL,
                                        stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=20)
                assert result.returncode == exit_code, (args, result.returncode, result.stderr.decode('utf-8', 'replace'))
                if exit_code == 0:
                    assert not result.stderr and len(result.stdout.splitlines()) == 1, args
                    value = json.loads(result.stdout.decode('utf-8'))
                else:
                    assert not result.stdout and len(result.stderr.splitlines()) == 1, args
                    assert cli_env['SODA_SESSION'].encode() not in result.stderr
                    value = json.loads(result.stderr.decode('utf-8'))
                    assert value['phase'] == phase and value['code'] == code, (args, value)
                return value

            def list_kind(kind):
                reply = cli(['reference', 'list', '--workspace', workspace, '--kind', kind])
                assert reply['phase'] == 'observed'
                data = reply['result']
                assert data['workspace_id'] == workspace and data['kind'] == kind
                return data

            def read_item(catalogue, item, text, path=None):
                args = ['reference', 'read', '--catalogue-id', catalogue['catalogue_id'], '--item-id', item['id']]
                if path is not None:
                    args += ['--path', path]
                reply = cli(args)
                assert reply['phase'] == 'observed'
                data = reply['result']
                assert (data['catalogue_id'], data['item_id'], data['path']) == (catalogue['catalogue_id'], item['id'], path)
                assert data['text'] == text
                assert data['version'] == hashlib.sha256(text.encode('utf-8')).hexdigest()
                if path is None:
                    assert data['version'] == item['version']
                return args

            project_result = cli(['project', 'get', '--workspace', workspace])
            assert project_result['workspace_id'] == workspace and project_result['project_dir'] == str(project)
            codex_list = list_kind('codex')
            example = next(item for item in codex_list['skills'] if item['name'] == 'example')
            old_read_args = read_item(codex_list, example, skill_text)
            read_item(codex_list, example, 'private resource\n', 'resource.txt')
            assert source_snapshot() == initial_sources and not marker.exists()
            claude_list = list_kind('claude')
            claude_item = next(item for item in claude_list['skills'] if item['name'] == 'claude')
            read_item(claude_list, claude_item, '---\nname: claude\ndescription: private Claude source\n---\nClaude本文\n')
            # Inspecting Claude does not invalidate the current Codex catalogue.
            read_item(codex_list, example, skill_text)
            codex_list = list_kind('codex')
            cli(old_read_args, 1, 'rejected', 'work_not_found')
            example = next(item for item in codex_list['skills'] if item['name'] == 'example')
            current_read_args = read_item(codex_list, example, skill_text)
            assert source_snapshot() == initial_sources and not marker.exists()
            try:
                (skill / 'SKILL.md').write_text('changed by private fixture\n')
                cli(current_read_args, 1, 'rejected', 'work_changed')
            finally:
                (skill / 'SKILL.md').write_text(skill_text)
            assert source_snapshot() == initial_sources and not marker.exists()
            restored_list = list_kind('codex')
            restored_item = next(item for item in restored_list['skills'] if item['name'] == 'example')
            restored_read_args = read_item(restored_list, restored_item, skill_text)
            assert source_snapshot() == initial_sources and not marker.exists()
            cleared = cli(['project', 'clear', '--workspace', workspace])
            assert cleared['workspace_id'] == workspace and cleared['project_dir'] is None
            cli(['reference', 'list', '--workspace', workspace, '--kind', 'codex'], 1, 'rejected', 'work_stale')
            cli(restored_read_args, 1, 'rejected', 'work_not_found')
            assert source_snapshot() == initial_sources and not marker.exists()
            stop(process)
        print('private CLI and native work inspection process fixture passed: actual session/WS PJ, fixed private sources, metadata/read/resource, fixed errors, normal restart, fresh IDs and joined shutdown')
    finally:
        for process in processes:
            if process.poll() is None:
                process.kill()
                process.communicate(timeout=5)


if __name__ == '__main__':
    main()
