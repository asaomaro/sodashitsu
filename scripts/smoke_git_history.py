#!/usr/bin/env python3
"""Verify a packaged soda server with real Git, settings, cookies and shutdown."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from hashlib import sha256
from pathlib import Path
import json
import os
import selectors
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import uuid

from native_ws import WebSocket


HISTORY = '/api/v1/files/git-history'
COMMIT_DIFF = '/api/v1/files/git-commit-diff'
STATUS = '/api/v1/files/git-status'
WORKTREE_DIFF = '/api/v1/files/git-worktree-diff'
BINARY = Path(sys.argv[1]).resolve(strict=True)
assert sys.argv[2:] in ([], ['--git-commit-diff'], ['--git-working-tree'])
CHECK_COMMIT_DIFF = bool(sys.argv[2:])
CHECK_WORKTREE = sys.argv[2:] == ['--git-working-tree']
GIT = shutil.which('git')
assert GIT, 'system Git is required'
OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def git(repository, *args):
    result = subprocess.run(
        [GIT, '-c', 'user.name=Sodashitsu', '-c', 'user.email=test@example.invalid', *args],
        cwd=repository, env={'PATH': os.defpath, 'LC_ALL': 'C', 'GIT_CONFIG_NOSYSTEM': '1',
                             'GIT_CONFIG_GLOBAL': '/dev/null'},
        capture_output=True, text=True, timeout=8,
    )
    assert result.returncode == 0, 'private Git fixture setup failed'
    return result.stdout.strip()


def commit(repository, path, contents, title):
    (repository / path).write_text(contents, encoding='utf-8')
    git(repository, 'add', '--', path)
    git(repository, 'commit', '-m', title)
    return git(repository, 'rev-parse', 'HEAD')


def snapshot(repository):
    return {p.relative_to(repository): sha256(p.read_bytes()).hexdigest()
            for p in repository.rglob('*') if p.is_file()}


def record(stream):
    with selectors.DefaultSelector() as selector:
        selector.register(stream, selectors.EVENT_READ)
        assert selector.select(10), 'private server did not report readiness'
        return json.loads(stream.readline())


@contextmanager
def server(root, env):
    with subprocess.Popen(
        [BINARY, 'serve', '--state-dir', root / 'state', '--listen', '127.0.0.1:0'],
        cwd=root, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    ) as process:
        completed = False
        try:
            ready = record(process.stdout)
            assert ready['event'] == 'ready'
            yield process, ready['url']
            completed = True
        finally:
            try:
                if process.poll() is None:
                    process.terminate()
                _, stderr = process.communicate(timeout=12)
                if completed:
                    assert process.returncode == 0 and not stderr, 'private server did not drain cleanly'
            except subprocess.TimeoutExpired:
                if completed:
                    raise AssertionError('private server exit timed out') from None
            finally:
                if process.poll() is None:
                    process.kill()
                    process.communicate(timeout=5)


def http(url, path, payload, cookie=None, expected=200, connection=None):
    headers = {'Content-Type': 'application/json'}
    if cookie:
        headers['Cookie'] = cookie
    if connection:
        headers['Soda-Connection-Id'] = connection
    req = urllib.request.Request(url + path, json.dumps(payload).encode(), headers, method='POST')
    try:
        response = OPENER.open(req, timeout=11)
    except urllib.error.HTTPError as failure:
        response = failure
    with response:
        assert response.status == expected, f'unexpected status {response.status} for {path}'
        assert response.headers['cache-control'] == 'no-store'
        raw = response.read(3 * 1024 * 1024 + 1)
        assert len(raw) <= 3 * 1024 * 1024
        return json.loads(raw), response.headers


def configure(url, cookie, connection, workspace, path):
    def apps(method, payload, expected=200):
        return http(url, f'/api/v1/apps/{method}', payload, cookie, expected, connection)[0]

    catalog = apps('catalog', {'workspace_id': workspace})
    operation = str(uuid.uuid4())
    apps('change', {'operation_id': operation, 'expected_revision': catalog['source_revision'],
                    'change': {'kind': 'set_project', 'workspace_id': workspace,
                               'project_dir': str(path)}}, 202)
    deadline = time.monotonic() + 4
    while True:
        result = apps('operation', {'operation_id': operation})
        if result['status'] == 'succeeded':
            assert result['effect'] == 'applied'
            break
        assert result['status'] not in ('rejected', 'uncertain') and time.monotonic() < deadline
        time.sleep(.01)


def running_git(server_pid):
    executable = Path(GIT).resolve()
    for children in Path(f'/proc/{server_pid}/task').glob('*/children'):
        try:
            pids = children.read_text().split()
        except FileNotFoundError:
            continue
        for pid in pids:
            base = Path(f'/proc/{pid}')
            try:
                if (base / 'exe').resolve(strict=True) == executable:
                    return base / 'stat'
            except FileNotFoundError:
                pass
    return None


def check_commit_diff(url, cookie, target, merge, first, blob, empty_tip, *, scoped):
    def read(commit_id, path=None, expected=200):
        payload = dict(target, commit_id=commit_id, path=path)
        return http(url, COMMIT_DIFF, payload, cookie, expected)[0]

    prefix = '' if scoped else 'subset/'
    joined = read(merge)
    assert joined['status'] == 'diff'
    assert f'diff --git a/{prefix}topic b/{prefix}topic' in joined['patch']
    assert '+topic\n' in joined['patch'] and 'outside' not in joined['patch']
    assert 'dirty fixture' not in joined['patch']
    selected = read(merge, f'{prefix}topic')
    assert selected['patch'] == joined['patch']
    initial = read(first)
    assert initial['status'] == 'diff' and '+start\n' in initial['patch']
    empty = read(empty_tip)
    assert empty['status'] == 'diff' and empty['patch'] == ''
    assert read(blob)['status'] == 'not_commit'
    assert read('0' * len(merge))['status'] == 'commit_not_found'
    if scoped:
        outside = read(merge, 'outside')
        assert outside['status'] == 'diff' and outside['patch'] == ''
    else:
        assert read(merge, 'subset', 409) == {'error': {'code': 'git_path_not_file'}}


def check_worktree(url, cookie, target, *, scoped):
    prefix = '' if scoped else 'subset/'
    listing, _ = http(url, STATUS, target, cookie)
    assert listing['status'] == 'changes'
    files = {(row['path'], row['status']) for row in listing['files']}
    assert (prefix + 'a', 'MM') in files
    assert (prefix + 'new', '??') in files
    if scoped:
        assert all(name != 'outside' for name, _ in files)
    else:
        assert ('outside', ' M') in files
    assert all(name != prefix + 'ignored' for name, _ in files)

    def read(mode, path=None):
        return http(url, WORKTREE_DIFF, dict(target, mode=mode, path=path), cookie)[0]

    staged = read('staged', prefix + 'a')
    assert staged['status'] == 'diff' and '+staged fixture\n' in staged['patch']
    assert 'working fixture' not in staged['patch']
    working = read('unstaged')
    assert working['status'] == 'diff' and '+working fixture\n' in working['patch']
    if scoped:
        assert 'external scope' not in working['patch']
    untracked = read('unstaged', prefix + 'new')
    assert untracked['status'] == 'untracked' and untracked['patch'] == 'new text\n'
    ignored = read('unstaged', prefix + 'ignored')
    assert ignored['status'] == 'diff' and ignored['patch'] == ''


def exercise(root):
    project = root / 'repository'
    nested = project / 'subset'
    nested.mkdir(parents=True)
    git(project, 'init', '-b', 'main')
    first = commit(project, 'subset/a', 'start', 'start')
    git(project, 'switch', '-c', 'topic')
    topic = commit(project, 'subset/topic', 'topic', 'topic')
    git(project, 'switch', 'main')
    outer = commit(project, 'outside', 'outside', 'unrelated')
    git(project, 'merge', '--no-ff', '-m', 'join', 'topic')
    merge = git(project, 'rev-parse', 'HEAD')
    git(project, 'commit', '--allow-empty', '-m', 'empty tip')
    empty_tip = git(project, 'rev-parse', 'HEAD')
    blob = git(project, 'rev-parse', f'{first}:subset/a')
    git(project, 'config', 'log.excludeDecoration', 'refs/*')
    shared = root / 'shared'
    git(root, 'clone', '--shared', str(project), str(shared))
    empty = root / 'empty'
    empty.mkdir()
    git(empty, 'init', '-b', 'main')
    plain = root / 'plain'
    plain.mkdir()
    (plain / 'readable').write_text('preserved', encoding='utf-8')
    incomplete = root / 'incomplete'
    incomplete.mkdir()
    (incomplete / 'subset').mkdir()
    git(incomplete, 'init', '-b', 'main')
    commit(incomplete, 'subset/file', 'before', 'before')
    commit(incomplete, 'subset/file', 'after', 'after')
    tree = git(incomplete, 'rev-parse', 'HEAD^{tree}')
    remote_program = root / 'remote-program'
    remote_marker = root / 'remote-invoked'
    remote_program.write_text(
        f'#!/bin/sh\n/usr/bin/touch {shlex.quote(str(remote_marker))}\n', encoding='utf-8',
    )
    remote_program.chmod(0o700)
    git(incomplete, 'remote', 'add', 'origin', f'ext::{remote_program}')
    git(incomplete, 'config', 'remote.origin.promisor', 'true')
    git(incomplete, 'config', 'protocol.ext.allow', 'always')
    (incomplete / '.git' / 'objects' / tree[:2] / tree[2:]).unlink()
    foreign = root / 'foreign'
    foreign.mkdir()
    git(foreign, 'init', '-b', 'main')
    commit(foreign, 'secret', 'unrelated fixture', 'PARENT_ENV_SENTINEL')
    env = {
        'PATH': os.defpath, 'HOME': str(root), 'TMPDIR': str(root), 'LANG': 'C.UTF-8',
        'GIT_DIR': str(foreign / '.git'), 'GIT_COMMON_DIR': str(foreign / '.git'),
        'GIT_WORK_TREE': str(foreign), 'GIT_OBJECT_DIRECTORY': str(foreign / '.git/objects'),
        'GIT_CONFIG_COUNT': '1', 'GIT_CONFIG_KEY_0': 'log.showSignature', 'GIT_CONFIG_VALUE_0': 'true',
    }

    with server(root, env) as (process, url):
        issued = record(process.stderr)
        assert issued['event'] == 'token_created'
        _, headers = http(url, '/api/v1/login', {'token': issued['token']})
        cookie = headers['Set-Cookie'].split(';', 1)[0]
        created, _ = http(url, '/api/v1/workspaces', {'cwd': str(project), 'shell': '/bin/cat'},
                          cookie, 201)
        workspace = created['workspace_id']
        target = {'workspace_id': workspace}
        http(url, HISTORY, target, expected=401)
        if CHECK_COMMIT_DIFF:
            (nested / 'topic').write_text('dirty fixture', encoding='utf-8')
            http(url, COMMIT_DIFF, dict(target, commit_id=merge, path=None), expected=401)
        if CHECK_WORKTREE:
            (nested / 'a').write_text('staged fixture\n', encoding='utf-8')
            git(project, 'add', '--', 'subset/a')
            (nested / 'a').write_text('working fixture\n', encoding='utf-8')
            (project / '.gitignore').write_text('subset/ignored\n', encoding='utf-8')
            (nested / 'ignored').write_text('excluded fixture\n', encoding='utf-8')
            (nested / 'new').write_text('new text\n', encoding='utf-8')
            (project / 'outside').write_text('external scope\n', encoding='utf-8')
            http(url, STATUS, target, expected=401)
        before = snapshot(project)
        ws = WebSocket(url, cookie.split('=', 1)[1])
        try:
            configure(url, cookie, ws.connection, workspace, project)
            whole, _ = http(url, HISTORY, target, cookie)
            assert whole['status'] == 'history' and not whole['truncated']
            assert whole['commits'][0]['id'] == empty_tip
            assert whole['commits'][0]['parents'] == [merge]
            assert whole['commits'][1]['id'] == merge
            assert whole['commits'][1]['parents'] == [outer, topic]
            assert 'refs/heads/main' in whole['commits'][0]['decorations']
            assert whole['commits'][-1]['id'] == first
            assert 'PARENT_ENV_SENTINEL' not in json.dumps(whole)
            if CHECK_COMMIT_DIFF:
                check_commit_diff(url, cookie, target, merge, first, blob, empty_tip, scoped=False)
            if CHECK_WORKTREE:
                check_worktree(url, cookie, target, scoped=False)
            configure(url, cookie, ws.connection, workspace, nested)
            narrow, _ = http(url, HISTORY, target, cookie)
            assert topic in [row['id'] for row in narrow['commits']]
            assert outer not in [row['id'] for row in narrow['commits']]
            if CHECK_COMMIT_DIFF:
                check_commit_diff(url, cookie, target, merge, first, blob, empty_tip, scoped=True)
            if CHECK_WORKTREE:
                check_worktree(url, cookie, target, scoped=True)
            assert snapshot(project) == before
            configure(url, cookie, ws.connection, workspace, empty)
            value, _ = http(url, HISTORY, target, cookie)
            assert value['status'] == 'history' and not value['commits']
            configure(url, cookie, ws.connection, workspace, plain)
            value, _ = http(url, HISTORY, target, cookie)
            assert value['status'] == 'not_repository' and not value['commits']
            if CHECK_COMMIT_DIFF:
                diff, _ = http(url, COMMIT_DIFF, dict(target, commit_id=merge, path=None), cookie)
                assert diff['status'] == 'not_repository' and diff['patch'] == ''
            if CHECK_WORKTREE:
                listing, _ = http(url, STATUS, target, cookie)
                assert listing['status'] == 'not_repository' and not listing['files']
            configure(url, cookie, ws.connection, workspace, incomplete / 'subset')
            denied, _ = http(url, HISTORY, target, cookie, 503)
            assert denied == {'error': {'code': 'git_failed'}} and not remote_marker.exists()
            configure(url, cookie, ws.connection, workspace, shared)
            denied, _ = http(url, HISTORY, target, cookie, 409)
            assert denied == {'error': {'code': 'git_unsupported'}}
            configure(url, cookie, ws.connection, workspace, nested)
            invalid, _ = http(url, HISTORY, dict(target, path='/'), cookie, 400)
            assert invalid == {'error': {'code': 'file_invalid'}}
        finally:
            ws.close()

    for i in range(151):
        newest = commit(project, 'subset/a', str(i), f'bounded fixture {i}')
    before = snapshot(project)
    with server(root, env) as (_, url):
        bounded, _ = http(url, HISTORY, target, cookie)
        assert bounded['workspace_id'] == workspace and bounded['truncated']
        assert len(bounded['commits']) == 150 and bounded['commits'][0]['id'] == newest
        assert snapshot(project) == before

    tools = root / 'tools'
    tools.mkdir()
    with server(root, dict(env, PATH=str(tools))) as (_, url):
        absent, _ = http(url, HISTORY, target, cookie, 503)
        assert absent == {'error': {'code': 'git_unavailable'}}
    # System Git blocks opening this fixture's config until the server cancels
    # and reaps it. The same executable and confinement used above stay active.
    config = project / '.git' / 'config'
    original = config.read_bytes()
    config.unlink()
    os.mkfifo(config, 0o600)
    try:
        with server(root, env) as (process, url):
            if CHECK_WORKTREE:
                path, payload = WORKTREE_DIFF, dict(target, mode='unstaged', path=None)
            elif CHECK_COMMIT_DIFF:
                path, payload = COMMIT_DIFF, dict(target, commit_id=merge, path=None)
            else:
                path, payload = HISTORY, target

            def outstanding():
                try:
                    OPENER.open(urllib.request.Request(
                        url + path, json.dumps(payload).encode(),
                        {'Content-Type': 'application/json', 'Cookie': cookie}, method='POST',
                    ), timeout=10).close()
                except (OSError, urllib.error.URLError):
                    pass

            with ThreadPoolExecutor(max_workers=1) as worker:
                job = worker.submit(outstanding)
                deadline = time.monotonic() + 5
                running = running_git(process.pid)
                while running is None:
                    assert time.monotonic() < deadline, 'owned Git did not start'
                    time.sleep(.01)
                    running = running_git(process.pid)
                assert running.exists() and not job.done()
                process.terminate()
                assert process.wait(timeout=12) == 0
                job.result(timeout=1)
                assert not running.exists(), 'shutdown did not reap owned Git process'
    finally:
        config.unlink()
        config.write_bytes(original)


with tempfile.TemporaryDirectory(prefix='soda-git-history-process-') as directory:
    exercise(Path(directory))
print('native git history smoke passed: real Git, authentication, workspace switch, merge, bounds, parent environment isolation, normal restart and process reaping')
if CHECK_COMMIT_DIFF:
    print('native git commit diff smoke passed: real Git, first parent, root and empty commits, literal file, object type, dirty worktree isolation and process reaping')
if CHECK_WORKTREE:
    print('native git working tree smoke passed: actual status, staged and unstaged patches, untracked text, partial project, no Git writes and process reaping')
