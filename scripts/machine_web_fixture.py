"""Serve two isolated native processes for a browser test using real OpenSSH."""
import json
import os
from contextlib import ExitStack
from pathlib import Path
import sys
import signal
import subprocess
import tempfile
import uuid

import smoke_machine_ssh as ssh
from native_ws import WebSocket


class RestartablePeer(ssh.Peer):
    def expected_instance(self):
        return json.loads((self.state / 'bridge.json').read_text())['server_instance_id']


def terminate(_signum, _frame):
    raise SystemExit(1)


def set_project(url, cookie, workspace, project):
    live = WebSocket(url, cookie.split('=', 1)[1])
    try:
        headers = {'Soda-Connection-Id': live.connection}
        status, _, catalog = ssh.http(url, 'POST', '/api/v1/apps/catalog',
                                      {'workspace_id': workspace}, cookie, headers)
        assert status == 200
        operation = str(uuid.uuid4())
        status, _, _ = ssh.http(url, 'POST', '/api/v1/apps/change', {
            'operation_id': operation, 'expected_revision': catalog['source_revision'],
            'change': {'kind': 'set_project', 'workspace_id': workspace, 'project_dir': str(project)},
        }, cookie, headers)
        assert status == 202

        def applied():
            status, _, receipt = ssh.http(url, 'POST', '/api/v1/apps/operation',
                                          {'operation_id': operation}, cookie, headers)
            assert status == 200 and receipt['status'] not in ('rejected', 'uncertain')
            return receipt['status'] == 'succeeded'

        ssh.until(applied)
    finally:
        live.close()


def git(repo, home, *args):
    env = {
        'HOME': str(home), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8',
        'GIT_CONFIG_NOSYSTEM': '1', 'GIT_CONFIG_GLOBAL': '/dev/null',
        'GIT_OPTIONAL_LOCKS': '0',
    }
    result = subprocess.run(
        ['/usr/bin/git', '-c', 'user.name=Test', '-c', 'user.email=test@invalid', *args],
        cwd=repo, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False,
    )
    if result.returncode:
        raise RuntimeError(f"git {args!r} failed: {result.stderr.decode('utf-8', 'replace')}")
    return result.stdout


def prepare_git(local, remote, home, other):
    for repo in (local, remote):
        (repo / 'folder').mkdir()
        git(repo, home, 'init', '-q', '-b', 'main')
    for path in ('notes.txt', 'folder/second.txt', 'shared.txt'):
        (local / path).write_text('A_ONLY\n')
    git(local, home, 'add', '--', 'notes.txt', 'folder/second.txt', 'shared.txt')
    git(local, home, 'commit', '-qm', 'ROOT_A')

    for path, value in {
        'notes.txt': 'B_ROOT_NOTE\n', 'folder/second.txt': 'B_ROOT_SECOND\n',
        'shared.txt': 'B_SHARED\n', 'outside.txt': 'B_OUTSIDE_ROOT\n',
    }.items():
        (remote / path).write_text(value)
    git(remote, home, 'add', '--', 'notes.txt', 'folder/second.txt', 'shared.txt', 'outside.txt')
    git(remote, home, 'commit', '-qm', 'ROOT_B')
    git(remote, home, 'checkout', '-qb', 'side')
    (remote / 'folder/side.txt').write_text('SIDE_B\n')
    git(remote, home, 'add', '--', 'folder/side.txt')
    git(remote, home, 'commit', '-qm', 'SIDE_B')
    git(remote, home, 'checkout', '-q', 'main')
    (remote / 'folder/main.txt').write_text('MAIN_B\n')
    git(remote, home, 'add', '--', 'folder/main.txt')
    git(remote, home, 'commit', '-qm', 'MAIN_B')
    git(remote, home, 'merge', '--no-ff', '-qm', 'MERGE_B', 'side')
    merge_id = git(remote, home, 'rev-parse', 'HEAD').decode().strip()
    parents = git(remote, home, 'show', '-s', '--format=%P', 'HEAD').decode().split()
    assert len(parents) == 2
    git(remote, home, 'rm', '-q', '--', 'notes.txt')
    (remote / 'notes.txt').write_text('B_UNTRACKED\n')
    (remote / 'folder/second.txt').write_text('B_STAGED\n')
    git(remote, home, 'add', '--', 'folder/second.txt')
    (remote / 'folder/second.txt').write_text('B_UNSTAGED\n')
    (remote / 'outside.txt').write_text('B_OUTSIDE_CHANGED\n')
    return {
        'localRepo': str(local), 'remoteRepo': str(remote),
        'partialProject': str(remote / 'folder'), 'otherProject': str(other),
        'mergeId': merge_id, 'mergeParents': parents,
    }


def git_snapshot(repo, home):
    # Keep names, types and file bytes, including untracked files and empty dirs.
    # os.walk does not follow symlinks; record their target instead.
    entries = {}
    for directory, dirs, files in os.walk(repo, followlinks=False):
        current = Path(directory)
        if current == repo:
            dirs.remove('.git')
        for name in sorted(dirs + files):
            path = current / name
            relative = str(path.relative_to(repo))
            if path.is_symlink():
                entries[relative] = ('symlink', os.readlink(path))
            elif path.is_dir():
                entries[relative] = ('directory',)
            else:
                entries[relative] = ('file', path.read_bytes())
    return (entries, git(repo, home, 'status', '--porcelain=v1', '-z'),
            git(repo, home, 'show-ref'), (repo / '.git/index').read_bytes())


def main():
    signal.signal(signal.SIGTERM, terminate)
    if len(sys.argv) not in (2, 3) or (len(sys.argv) == 3 and sys.argv[2] not in ('--git', '--images', '--kitty', '--sixel')):
        raise SystemExit('usage: machine_web_fixture.py <soda-binary> [--git|--images|--kitty|--sixel]')
    git_mode = len(sys.argv) == 3 and sys.argv[2] == '--git'
    kitty_mode = len(sys.argv) == 3 and sys.argv[2] == '--kitty'
    sixel_mode = len(sys.argv) == 3 and sys.argv[2] == '--sixel'
    image_mode = len(sys.argv) == 3 and sys.argv[2] in ('--images', '--kitty', '--sixel')
    ssh.binary = str(Path(sys.argv[1]).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix='soda-machine-web-') as temporary:
        root = Path(temporary)
        os.chmod(root, 0o700)
        project = root / 'local-project'
        project.mkdir()
        draft = project / 'draft.txt'
        draft.write_text('private local original\n')
        receipt_file = project / 'receipt.txt'
        receipt_file.write_text('private receipt original\n')
        remote_project = root / 'remote-project'
        remote_project.mkdir()
        if not git_mode:
            (remote_project / '.git').mkdir()
        (remote_project / 'draft.txt').write_text('shared-name file from B\nremote comparison text\n')
        skill = remote_project / '.agents/skills/remote-bridge'
        skill.mkdir(parents=True)
        (skill / 'SKILL.md').write_text(
            '---\nname: remote-bridge\ndescription: scoped B skill\n---\nContent from server B.\n')
        other = root / 'other'
        other.mkdir()
        env = {'HOME': str(root), 'TMPDIR': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
        git_info = prepare_git(project, remote_project, root, other) if git_mode else None
        git_before = ((git_snapshot(project, root), git_snapshot(remote_project, root))
                      if git_mode else None)
        if image_mode:
            template = Path(__file__).with_name('machine_sixel_pty.py' if sixel_mode else 'machine_kitty_pty.py' if kitty_mode else 'machine_image_pty.py').read_text()
            if kitty_mode or sixel_mode:
                logvar = 'SODA_TEST_SIXEL_LOGDIR' if sixel_mode else 'SODA_TEST_KITTY_LOGDIR'
                for name in ('SODA_TEST_CHAFA', 'SODA_TEST_CHAFA_LIBS', logvar):
                    if not Path(os.environ[name]).is_absolute():
                        raise ValueError(name + ' must be an absolute path')
                for placeholder, name in [('FIXTURE_CHAFA', 'SODA_TEST_CHAFA'), ('FIXTURE_LIBS', 'SODA_TEST_CHAFA_LIBS'), ('FIXTURE_LOGDIR', logvar)]:
                    if "'" in os.environ[name] or '\\' in os.environ[name] or '\n' in os.environ[name]:
                        raise ValueError(name + ' contains unsupported path characters')
                    template = template.replace(placeholder, os.environ[name])
            programs = {}
            for side in ('A', 'B'):
                path = root / f'image-{side}'
                path.write_text(template.replace('FIXTURE_SIDE', side))
                os.chmod(path, 0o500)
                programs[side] = (path, path.read_bytes())
        bstate = root / 'B'
        with ExitStack() as b_session:
            _b, burl, token = b_session.enter_context(ssh.server(bstate, env, root))
            status, headers, _ = ssh.http(burl, 'POST', '/api/v1/login', {'token': token})
            assert status == 200
            cookie = headers['set-cookie'].split(';')[0]
            status, _, created = ssh.http(burl, 'POST', '/api/v1/workspaces',
                                          {'cwd': str(root), 'shell': str(programs['B'][0]) if image_mode else '/bin/sh'}, cookie)
            assert status == 201
            pane = created['pane_id']
            workspace = created['workspace_id']
            set_project(burl, cookie, workspace,
                        remote_project / 'folder' if git_mode else remote_project)
            status, _, second = ssh.http(burl, 'POST', '/api/v1/workspaces',
                                         {'cwd': str(other), 'shell': '/bin/sh'}, cookie)
            assert status == 201
            instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
            peer = RestartablePeer(root, bstate, instance)
            try:
                astate = root / 'A'
                saved = ssh.catalog(astate, bstate)
                machine = json.loads(saved)['machines'][0]['id']
                duplicate = json.loads((bstate / 'session.json').read_text())
                snapshot = duplicate['snapshot']
                local = next(entry for entry in snapshot['workspaces'] if entry['id'] == workspace)
                local['label'] = 'local duplicate UUID fixture'
                local['project_dir'] = str(project)
                if image_mode:
                    local_pane = next(p for tab in local['tabs'] for p in tab['panes'] if p['id'] == pane)
                    assert local_pane['content']['kind'] == 'terminal'
                    local_pane['content']['shell'] = str(programs['A'][0])
                sibling = next(entry for entry in snapshot['workspaces'] if entry['id'] != workspace)
                sibling['label'] = 'local sibling fixture'
                snapshot['focus'] = {'workspace_id': workspace, 'tab_id': local['active_tab_id'], 'pane_id': pane}
                local_session = astate / 'session.json'
                local_session.write_text(json.dumps(duplicate))
                os.chmod(local_session, 0o600)

                with ssh.server(astate, ssh.ssh_environment(root, env, peer), root) as (a, url, login_token):
                    ssh.until(lambda: any(trace.roundtrip for trace in peer.traces) or peer.errors, 24)
                    assert not peer.errors and peer.executions == 1
                    ready = {'url': url, 'token': login_token, 'pane': pane,
                             'machine': machine, 'workspace': workspace, 'stateDir': str(bstate),
                             'remoteProject': str(remote_project), 'localProject': str(project),
                             'otherPane': second['pane_id'], 'otherWorkspace': second['workspace_id']}
                    if git_mode:
                        ready['git'] = git_info
                    if image_mode and not (kitty_mode or sixel_mode):
                        ready['images'] = {'localRGBA': [255, 51, 16, 255],
                                           'remoteRGBA': [16, 160, 240, 255],
                                           'localMarker': 'IMAGE_A', 'remoteMarker': 'IMAGE_B'}
                    print(json.dumps(ready), flush=True)
                    for line in sys.stdin:
                        command = line.strip()
                        if git_mode and command in ('git-project-root', 'git-project-partial', 'git-project-other'):
                            target = {'git-project-root': remote_project,
                                      'git-project-partial': remote_project / 'folder',
                                      'git-project-other': other}[command]
                            set_project(burl, cookie, workspace, target)
                            print(json.dumps({'event': 'git-project', 'command': command,
                                              'project': str(target), 'status': 'succeeded'}), flush=True)
                        elif command == 'disconnect':
                            count = len(peer.traces)
                            peer.transports[-1].close()
                            ssh.until(lambda: len(peer.traces) > count and peer.traces[-1].hello or peer.errors, 15)
                            assert not peer.errors
                            if image_mode:
                                print(json.dumps({'event': 'image-disconnected', 'status': 'succeeded'}), flush=True)
                        elif image_mode and command == 'restart-image-peer':
                            count = len(peer.traces)
                            old_instance = peer.expected_instance()
                            ssh.stop_a(_b)
                            b_session.close()
                            _b, burl, _ = b_session.enter_context(ssh.server(bstate, env, root))
                            instance = peer.expected_instance()
                            assert instance != old_instance
                            ssh.until(lambda: len(peer.traces) > count and peer.traces[-1].hello or peer.errors, 20)
                            assert not peer.errors
                            print(json.dumps({'event': 'image-peer-restarted', 'status': 'succeeded',
                                              'instance': instance}), flush=True)
                        elif command == 'restart-peer' and not image_mode:
                            count = len(peer.traces)
                            b_session.close()
                            state_file = bstate / 'session.json'
                            native = json.loads(state_file.read_text())
                            snapshot = native['snapshot']
                            snapshot['workspaces'] = [entry for entry in snapshot['workspaces']
                                                      if entry['id'] != workspace]
                            if snapshot['focus'] and snapshot['focus']['workspace_id'] == workspace:
                                snapshot['focus'] = None
                            protected = next(w for w in native['snapshot']['workspaces'] if w['id'] == second['workspace_id'])
                            protected['tabs'][0]['views'].append({
                                'id': str(uuid.uuid4()), 'extension_key': 'user:fixture-uninstalled',
                                'view_id': 'fixture', 'target': 'tab', 'pane_id': second['pane_id'], 'placement': 'right',
                            })
                            state_file.write_text(json.dumps(native))
                            b_session.enter_context(ssh.server(bstate, env, root))
                            assert peer.expected_instance() != instance
                            ssh.until(lambda: len(peer.traces) > count and peer.traces[-1].hello or peer.errors, 20)
                            assert not peer.errors
                        elif command == 'stop':
                            break
                        else:
                            raise AssertionError('private browser fixture command')
                    ssh.stop_a(a)
                    if git_mode:
                        assert git_snapshot(project, root) == git_before[0], 'A Git worktree or metadata changed'
                        assert git_snapshot(remote_project, root) == git_before[1], 'B Git worktree or metadata changed'
                    elif image_mode:
                        assert draft.read_text() == 'private local original\n'
                        assert receipt_file.read_text() == 'private receipt original\n'
                        assert (remote_project / 'draft.txt').read_text() == 'shared-name file from B\nremote comparison text\n'
                        for path, original in programs.values():
                            assert path.read_bytes() == original and path.stat().st_mode & 0o777 == 0o500
                    else:
                        assert draft.read_text() == 'private local original\n'
                        assert receipt_file.read_text() == 'private receipt intentionally saved'
                        assert (remote_project / 'draft.txt').read_text() == 'shared-name file from B\nremote comparison text\n'
                ssh.until(lambda: peer.done == peer.executions or peer.errors)
                assert not peer.errors
            finally:
                peer.close()
                if image_mode and _b.poll() is None:
                    ssh.stop_a(_b)


if __name__ == '__main__':
    main()
