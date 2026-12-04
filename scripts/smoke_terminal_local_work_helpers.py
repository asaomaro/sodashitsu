"""Shared real-terminal setup for the local-work public smoke cases."""
from contextlib import contextmanager
from pathlib import Path
from types import SimpleNamespace
import json
import subprocess
import tempfile
from smoke_terminal_workspace_management import (setup, fixture, login, create_pane, snapshot,
    tapped_outer, outer, launch, send, frame, one_outer_read)

@contextmanager
def work_session(soda, cli, log, explicit=True, cross_project=False):
    root = Path(tempfile.mkdtemp(prefix='soda-b-')) / 'case'
    state, env, program = setup(root, log, explicit)
    injection = "import subprocess,json\n" + f"result=subprocess.run([{str(cli)!r},'agent','report-hook','--engine','claude'],input=json.dumps({{'hook_event_name':'SessionStart','session_id':'normal_tui_binding','source':'startup','cwd':str(Path.cwd())}}).encode(),capture_output=True,timeout=5)\nassert result.returncode==0 and not result.stdout and not result.stderr\n"
    program.write_text(program.read_text().replace('import tty\n', 'import tty\n' + injection))
    project = root / 'project'
    project.mkdir()
    fixture.binary = soda
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        cli_env = {**env, 'SODA_SESSION': cookie.split('=', 1)[1]}
        target_pane = None
        target_workspace = None
        if cross_project:
            target_cwd = root / 'target-cwd'
            target_cwd.mkdir()
            target_pane, _ = create_pane(url, cookie, target_cwd, Path('/bin/sh'))
            [target] = snapshot(url, cookie)['workspaces']
            target_workspace = target['id']
            result = subprocess.run([cli, 'workspace', 'project', 'set', '--url', url, '--workspace', target_workspace, '--path', str(project)], env=cli_env, cwd=root, capture_output=True, timeout=10)
            assert result.returncode == 0 and not result.stderr
        pane, run = create_pane(url, cookie, root, program)
        workspaces = snapshot(url, cookie)['workspaces']
        if cross_project:
            [workspace] = [item for item in workspaces if item['id'] != target_workspace]
            [target] = [item for item in workspaces if item['id'] == target_workspace]
            assert len(workspaces) == 2 and workspace['project_dir'] is None
            assert target['project_dir'] == str(project) and target_pane != pane
        else:
            [workspace] = workspaces
        wid = workspace['id']
        common = ['--url', url, '--workspace', wid, '--pane', pane, '--run', run]
        def call(args):
            result = subprocess.run([cli, 'workspace', *args, *common], env=cli_env, cwd=root, capture_output=True, timeout=10)
            assert result.returncode == 0 and not result.stderr, (result.returncode, result.stderr)
            return json.loads(result.stdout)
        if not cross_project:
            result = subprocess.run([cli, 'workspace', 'project', 'set', '--url', url, '--workspace', wid, '--path', str(project)], env=cli_env, cwd=root, capture_output=True, timeout=10)
            assert result.returncode == 0 and not result.stderr
        fixture.until(lambda: call(['binding', 'status'])['result']['report_state'] == 'reported', timeout=10)
        viewer = tapped_outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env, origin=url) if explicit else outer(soda, [], root / 'viewer.pid', root, env)
        with viewer as (tty, attrs):
            start, receipt = launch(tty, pane, root, log, False)
            if explicit:
                assert any(row.get('method') == 'pane_ack' and row.get('params', {}).get('run_id') == run for row in tty.git_tap.commands)
            def key(data, text, name):
                offset = len(tty.data)
                send(tty, data, log)
                return frame(tty, text, log, name, after=offset, predicate=lambda f: f['lines'][0] == 'Local work')
            yield SimpleNamespace(root=root, project=project, url=url, cookie=cookie, pane=pane, run=run, tty=tty, attrs=attrs, start=start, receipt=receipt, call=call, key=key, log=log, explicit=explicit, workspace=wid, target_workspace=target_workspace, target_pane=target_pane)

def bind_work(s):
    key, project, call, tty, root, log, explicit = s.key, s.project, s.call, s.tty, s.root, s.log, s.explicit
    key(b'\x02b','unbound','status')
    key(b'b',str(project),'candidates')
    key(b'\r','Separate y','prepared')
    key(b'\r','Separate y','enter-not-confirmed')
    assert call(['binding','status'])['result']['status']=='unbound'
    key(b'\x1b[200~y\x1b[201~','Separate y','paste-not-confirmed')
    assert call(['binding','status'])['result']['status']=='unbound'
    if explicit:
        one_outer_read(tty,b'yy',root,log,'same-read-yy')
        assert call(['binding','status'])['result']['status']=='unbound'
    key(b'y','Ctrl+R','submitted')
    fixture.until(lambda:call(['binding','status'])['result']['status']=='bound',timeout=10)
    key(b'r','bound','bound')

def initial_memo(s):
    key, project, pane = s.key, s.project, s.pane
    key(b'm','n new','memo-list')
    key(b'n','Name:','memo-name')
    key(b'\x1b[200~MEMORY.md\x1b[201~','MEMORY.md','name-entered')
    key(b'\r','Ctrl+S','editor')
    payload='日本語\r\n\tfirst'.encode()
    key(b'\x1b[200~'+payload+b'\x1b[201~','first','edited')
    note=project/'.soda/agent-memory'/pane/'MEMORY.md'
    return payload, note
