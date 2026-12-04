#!/usr/bin/env python3
"""Private real-server named-start and current-agent name lifetime smoke."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import time
import uuid

from smoke_agent_graph_links import wait_for
from smoke_cli_agent_start import create, fixture
from smoke_operator_requests import call, login, server, setup_screen

CLI = Path(sys.argv[2]).resolve(strict=True)


def cli(url, cookie, *args, code=0, error=None):
    env = {'PATH': os.defpath, 'LANG': 'C.UTF-8', 'SODA_SESSION': cookie.split('=', 1)[1]}
    result = subprocess.run([str(CLI), 'agent', *args, '--url', url], env=env,
                            stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=18)
    detail = (result.returncode, result.stdout, result.stderr)
    assert result.returncode == code, detail
    if code:
        assert not result.stdout and len(result.stderr.splitlines()) == 1, detail
        data = json.loads(result.stderr)
        assert data['error']['name'] == error, detail
        return data
    assert not result.stderr and len(result.stdout.splitlines()) == 1, detail
    return json.loads(result.stdout)


def screen(url, cookie, pane):
    return call(url, f'/api/v1/panes/{pane}', cookie=cookie)[1]['terminal']['screen']


def shell_ready(url, cookie, ws, pane, run):
    setup = b"printf '\\123\\117\\104\\101\\137\\122\\105\\101\\104\\131\\n'\r"
    assert ws.input(pane, run, setup)['accepted_bytes'] == len(setup)
    wait_for(lambda: 'SODA_READY' in '\n'.join(screen(url, cookie, pane)))


def exercise(root):
    private_bin, _ = fixture(root)
    project = root / 'project'
    project.mkdir(mode=0o700)
    argv_log = root / 'argv.jsonl'
    child_env = {'TMPDIR': str(root), 'START_ARGV_LOG': str(argv_log),
                 'START_RAW_BYTES': str(root / 'unused-raw'),
                 'XDG_CONFIG_HOME': str(root / 'config'),
                 'XDG_DATA_HOME': str(root / 'data'), 'XDG_CACHE_HOME': str(root / 'cache')}
    with server(root, search_path=str(private_bin) + ':' + os.defpath,
                child_test_environment=child_env) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        ws = setup_screen(stack, url, cookie)
        workspace, pane, run = create(url, cookie, project, '/bin/bash')
        shell_ready(url, cookie, ws, pane, run)
        # -- is last because the helper appends --url; invoke start separately
        # so fixture argv cannot consume the CLI's connection option.
        env = {'PATH': os.defpath, 'LANG': 'C.UTF-8', 'SODA_SESSION': cookie.split('=', 1)[1]}
        argv = ['one arg', "a'b $literal"]
        started = subprocess.run([str(CLI), 'agent', 'start', pane, '--engine', 'codex',
                                  '--name', 'worker', '--url', url, '--timeout', '12000',
                                  '--', *argv], env=env, stdin=subprocess.DEVNULL,
                                 capture_output=True, text=True, timeout=18)
        detail = (started.returncode, started.stdout, started.stderr)
        assert started.returncode == 0 and not started.stderr and len(started.stdout.splitlines()) == 1, detail
        result = json.loads(started.stdout)
        target = dict(workspace_id=workspace, pane_id=pane, run_id=run)
        assert result['target'] == target and result['readiness']['status'] == 'ready', result
        assert result['interrupt']['write'] == {'outcome': 'written', 'bytes': 1}, result
        assert result['command']['write']['outcome'] == 'written', result
        agent_id = result['readiness']['observation']['agent']['id']
        assert str(uuid.UUID(agent_id)) == agent_id
        assert result['initial_name'] == {'status': 'bound', 'name': 'worker', 'agent_id': agent_id}, result
        assert [json.loads(line) for line in argv_log.read_text().splitlines()] == [argv]
        old_target = dict(target, agent_id=agent_id)

        # A different idle shell must reject the reserved live name before
        # either control input or the intended command reaches its PTY.
        _, other, other_run = create(url, cookie, project, '/bin/bash')
        shell_ready(url, cookie, ws, other, other_run)
        marker = root / 'duplicate-command'
        dirty = ('touch ' + shlex.quote(str(marker))).encode()
        assert ws.input(other, other_run, dirty)['accepted_bytes'] == len(dirty)
        wait_for(lambda: 'duplicate-command' in '\n'.join(screen(url, cookie, other)))
        before = screen(url, cookie, other)
        cli(url, cookie, 'start', other, '--engine', 'codex', '--name', 'worker',
            '--timeout', '5000', code=1, error='AgentNameConflict')
        assert screen(url, cookie, other) == before
        assert not marker.exists()
        assert [json.loads(line) for line in argv_log.read_text().splitlines()] == [argv]

        time.sleep(.3)
        read = cli(url, cookie, 'read', '@worker', '--lines', '3')
        assert read['agent_id'] == agent_id and read['pane_id'] == pane, read
        time.sleep(.3)
        waited = cli(url, cookie, 'wait', '@worker', '--until', 'idle', '--timeout', '5000')
        assert waited['agent']['id'] == agent_id and waited['agent']['name'] == 'worker', waited
        time.sleep(.3)
        renamed = cli(url, cookie, 'rename', '@worker', '--name', 'navigator')
        assert renamed['target'] == old_target and renamed['name'] == 'navigator' and renamed['changed'], renamed

        # Let the current observed UUID expire without making observations. The
        # next name resolve must recover the name for the same physical image,
        # while the previously resolved four UUIDs cannot mutate it.
        time.sleep(5.3)
        fresh = ws.request(71, 'agent_name_resolve', {'name': 'navigator'})
        assert fresh['result']['name'] == 'navigator', fresh
        fresh_target = fresh['result']['target']
        assert all(fresh_target[key] == target[key] for key in target), fresh
        assert fresh_target['agent_id'] != agent_id, fresh
        stale = ws.request(72, 'agent_name_set', dict(old_target, name=None))
        assert stale['error']['code'] == 'run_changed', stale
        time.sleep(.3)
        cleared = cli(url, cookie, 'rename', '@navigator', '--clear')
        assert cleared['target'] == fresh_target and cleared['name'] is None and cleared['changed'], cleared
        absent = ws.request(73, 'agent_name_resolve', {'name': 'navigator'})
        assert absent['error']['code'] == 'agent_name_not_found', absent

        # Reassign and stop the run: the name is released with the owner.
        time.sleep(.3)
        assigned = cli(url, cookie, 'rename', pane, '--name', 'worker')
        assert assigned['name'] == 'worker' and assigned['changed'], assigned
        call(url, f'/api/v1/panes/{pane}/stop', cookie=cookie, connection=ws.connection,
             run=run, method='POST')
        released = ws.request(74, 'agent_name_resolve', {'name': 'worker'})
        assert released['error']['code'] == 'agent_name_not_found', released
        assert [json.loads(line) for line in argv_log.read_text().splitlines()] == [argv]
        print('ok agent names: named start, duplicate no input, aliases, expiry, stale UUID and stop release')


if __name__ == '__main__':
    assert len(sys.argv) == 3, 'pass absolute paths to soda and sodactl'
    with tempfile.TemporaryDirectory(prefix='soda-agent-names-') as temporary:
        exercise(Path(temporary))
