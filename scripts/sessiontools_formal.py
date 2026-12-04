#!/usr/bin/env python3
"""Private session-tools formal fixture for CLI, TTY and TLS paths.

No fixture is run on import. Invoke with the fixed candidate binaries from the
committed external worktree; the fixture orchestrates private servers and restart.
"""
import json
import os
from pathlib import Path
import shutil
import subprocess


def private_environment(root):
    """Keep the daemon, record discovery and children within one private root."""
    root = Path(root).resolve(strict=True)
    return {'HOME': str(root), 'PATH': os.defpath, 'LANG': 'C.UTF-8',
            'TERM': 'xterm-256color', 'TMPDIR': str(root),
            'XDG_STATE_HOME': str(root / 'xdg-state'),
            'XDG_CONFIG_HOME': str(root / 'config'),
            'XDG_DATA_HOME': str(root / 'data'),
            'XDG_CACHE_HOME': str(root / 'cache'),
            'CODEX_HOME': str(root / 'codex-home'),
            'CLAUDE_CONFIG_DIR': str(root / 'claude')}


def make_report_actor(root):
    """Create a private executable image and hook actor for an actual pane.

    The actor reports the session in its inherited pane capability environment;
    lines starting with 'clear ' report a replacement session. All other lines
    are logged so tests can prove window input did not reach the private PTY.
    """
    root = Path(root)
    actor = root / 'actor'
    actor.mkdir(mode=0o700)
    executable = actor / 'claude'
    shutil.copy2('/usr/bin/python3', executable)
    executable.chmod(0o700)
    script = actor / 'report.py'
    script.write_text('''import json\nfrom pathlib import Path\nimport subprocess\nimport sys\ncli, session, ready, received = sys.argv[1:]\ndef report(value, source):\n    subprocess.run([cli, "agent", "report-hook", "--engine", "claude"], input=json.dumps({"hook_event_name":"SessionStart", "session_id":value, "source":source}), text=True, check=True, capture_output=True)\nreport(session, "startup")\nPath(ready).write_text("ready")\nprint("SESSION_TOOLS_ACTOR_READY", flush=True)\nfor line in sys.stdin:\n    if line.startswith("clear "):\n        report(line.split()[1], "clear")\n    elif line.startswith("own "):\n        _, operation, output = line.split()\n        result = subprocess.run([cli, "agent", operation], text=True, capture_output=True)\n        temporary = Path(output + ".tmp")\n        temporary.write_text(json.dumps({"code":result.returncode,"stdout":result.stdout,"stderr":result.stderr}))\n        temporary.replace(output)\n    else:\n        with open(received, "a", encoding="utf-8") as output:\n            output.write(line)\n        print("ACTOR_RECEIVED " + line.rstrip(), flush=True)\n''', encoding='utf-8')
    return executable, script


def explicit_cli(cli, env, url, cookie, operation, pane, *, ca_file=None, code=0):
    """Exercise the real management CLI, validating its public output envelope."""
    assert operation in ('notes', 'todos')
    args = [str(cli), 'agent', operation, pane, '--url', url]
    if ca_file is not None:
        args.extend(['--ca-file', str(ca_file)])
    result = subprocess.run(args, env={**env, 'SODA_SESSION': cookie.split('=', 1)[1]},
                            stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=20)
    assert result.returncode == code, (args, result.returncode, result.stdout, result.stderr)
    if code:
        assert not result.stdout and result.stderr, (args, result.stdout, result.stderr)
        return None
    assert not result.stderr and len(result.stdout.splitlines()) == 1
    value = json.loads(result.stdout)
    assert isinstance(value.get('source'), dict)
    if operation == 'notes':
        assert isinstance(value.get('notes'), list)
    else:
        assert value.get('state') in ('available', 'unavailable')
        assert isinstance(value.get('partial'), bool) and isinstance(value.get('items'), list)
    return value


from contextlib import contextmanager

@contextmanager
def private_server(soda, state, env, root):
    from smoke_operator_requests import record
    import signal
    fresh = not (state / 'auth.json').exists()
    with subprocess.Popen([str(soda), 'serve', '--state-dir', str(state), '--listen', '127.0.0.1:0'],
                          cwd=root, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
        complete = False
        try:
            ready = record(process.stdout)
            assert ready['event'] == 'ready'
            issued = record(process.stderr) if fresh else None
            assert issued is None or issued['event'] == 'token_created'
            yield ready['url'], issued['token'] if issued else None
            complete = True
        finally:
            if process.poll() is None: process.terminate()
            try: _, stderr = process.communicate(timeout=12)
            except subprocess.TimeoutExpired:
                process.kill(); process.communicate(timeout=5)
                if complete: raise
            if complete: assert process.returncode == 0 and not stderr


def exercise_cli(soda, cli, root):
    """Real private server, report hook, own-pane socket and management CLI."""
    import shlex
    import time
    import uuid
    from contextlib import ExitStack
    from smoke_operator_requests import login, call, setup_screen

    env = private_environment(root)
    actor, script = make_report_actor(root)
    session = str(uuid.uuid4())
    ready, received = root / 'actor-ready', root / 'actor-input'
    project = root / 'project'
    project.mkdir(mode=0o700)
    record = root / 'claude/projects/private' / (session + '.jsonl')
    record.parent.mkdir(parents=True, mode=0o700)
    record.write_text(json.dumps({'message': {'content': [{'type': 'tool_use', 'name': 'TodoWrite',
        'input': {'todos': [{'content': 'private task', 'status': 'pending'}]}}]}}) + '\n')
    original = record.read_bytes()
    state = root / 'xdg-state' / 'sodashitsu-rust'
    state.parent.mkdir(mode=0o700)
    with private_server(soda, state, env, root) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        ws = setup_screen(stack, url, cookie)
        created = call(url, '/api/v1/workspaces', {'cwd': str(project), 'shell': '/bin/sh'},
                       cookie=cookie, expected=201)[1]
        pane = created['pane_id']
        run = call(url, f'/api/v1/panes/{pane}/status', cookie=cookie)[1]['run_id']
        line = shlex.join([str(actor), str(script), str(cli), session, str(ready), str(received)]) + '\n'
        assert ws.input(pane, run, line.encode())['accepted_bytes'] == len(line.encode())
        deadline = time.monotonic() + 10
        while not ready.exists():
            assert time.monotonic() < deadline, 'private report actor did not start'
            time.sleep(.05)
        notes = explicit_cli(cli, env, url, cookie, 'notes', pane)
        assert notes['source']['session_id'] == session and notes['notes'] == []
        saved = ws.request(71, 'agent_session_note_save', {'workspace_id': created['workspace_id'],
            'pane_id': pane, 'run_id': run, 'source': notes['source'],
            'fields': {'title': 'Persistent', 'body': 'private body', 'tags': ['fixture'], 'group': 'test'}})
        assert 'result' in saved, saved
        notes = explicit_cli(cli, env, url, cookie, 'notes', pane)
        assert len(notes['notes']) == 1 and notes['notes'][0]['title'] == 'Persistent'
        prefix = explicit_cli(cli, env, url, cookie, 'notes', pane[:8])
        assert prefix == notes
        todos = explicit_cli(cli, env, url, cookie, 'todos', pane)
        assert todos['source'] == notes['source'] and todos['state'] == 'available'
        assert [item['text'] for item in todos['items']] == ['private task']
        # An unauthenticated management request must fail without DTO leakage.
        result = subprocess.run([str(cli), 'agent', 'notes', pane, '--url', url], env=env,
            stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=20)
        assert result.returncode == 2 and not result.stdout and result.stderr, (result.returncode, result.stdout, result.stderr)
        result = subprocess.run([str(cli), 'agent', 'notes', pane, '--url', url],
            env={**env, 'SODA_SESSION': 'A' * 43}, stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=20)
        assert result.returncode == 3 and not result.stdout and result.stderr, (result.returncode, result.stdout, result.stderr)
        # The actor executes both commands in its own capability environment,
        # without propagating the management session into that process.
        for operation in ('notes', 'todos'):
            output = root / ('own-' + operation + '.json')
            input_line = 'own ' + operation + ' ' + str(output) + '\n'
            assert ws.input(pane, run, input_line.encode())['accepted_bytes'] == len(input_line.encode())
            deadline = time.monotonic() + 8
            while not output.exists():
                assert time.monotonic() < deadline, ('own CLI did not finish', operation)
                time.sleep(.05)
            value = json.loads(output.read_text())
            assert value['code'] == 0 and not value['stderr'] and len(value['stdout'].splitlines()) == 1
            assert json.loads(value['stdout']) == (notes if operation == 'notes' else todos)
        assert record.read_bytes() == original
        assert not received.exists()
        exercise_tty(soda, root, env, pane, received, state, explicit=True)
        exercise_tty(soda, root, env, pane, received, state, explicit=False)
        assert record.read_bytes() == original
        exercise_unsupported(root, url, cookie, ws, cli, env, project)
        second = report_another_pane(root, url, cookie, ws, actor, script, cli, session, project, 'second')
        second_notes = explicit_cli(cli, env, url, cookie, 'notes', second)
        assert {n['title'] for n in second_notes['notes']} >= {'Persistent', 'TTY title'}
    # Restart the same private state, then re-report the same session in a new
    # pane; this is a fresh run, not a retained in-memory report.
    with private_server(soda, state, env, root) as (url, _), ExitStack() as stack:
        ws = setup_screen(stack, url, cookie)
        pane = report_another_pane(root, url, cookie, ws, actor, script, cli, session, project, 'restart')
        restored = explicit_cli(cli, env, url, cookie, 'notes', pane)
        assert {n['title'] for n in restored['notes']} >= {'Persistent', 'TTY title'}
        assert record.read_bytes() == original


def exercise_unsupported(root, url, cookie, ws, cli, env, project):
    """A real Copilot report with a record lacking a supported tool event."""
    import shlex
    import time
    import uuid
    from smoke_operator_requests import call
    session = str(uuid.uuid4())
    directory = root / '.copilot' / 'session-state' / session
    directory.mkdir(mode=0o700, parents=True)
    record = directory / 'events.jsonl'
    record.write_text(json.dumps({'type':'session.start','data':{'sessionId':session}}) + '\n' +
                      json.dumps({'type':'assistant.message','data':{'content':'private fixture'}}) + '\n')
    before = record.read_bytes()
    created = call(url, '/api/v1/workspaces', {'cwd':str(project),'shell':'/bin/sh'}, cookie=cookie, expected=201)[1]
    pane = created['pane_id']
    run = call(url, f'/api/v1/panes/{pane}/status', cookie=cookie)[1]['run_id']
    event = root / 'copilot-event.json'; event.write_text(json.dumps({'sessionId':session}))
    done = root / 'copilot-done'
    command = (f"cat {shlex.quote(str(event))} | {shlex.quote(str(cli))} agent report-hook --engine copilot; "
               f"printf '%s' $? > {shlex.quote(str(done))}\n")
    assert ws.input(pane, run, command.encode())['accepted_bytes'] == len(command.encode())
    deadline=time.monotonic()+10
    while not done.exists() or not done.stat().st_size:
        assert time.monotonic()<deadline, 'Copilot report did not complete'
        time.sleep(.05)
    assert done.read_text() == '0'
    subscription = str(uuid.uuid4())
    watched = ws.request(72, 'agent_session_tools_watch', {'workspace_id': created['workspace_id'],
        'pane_id': pane, 'run_id': run, 'subscription_id': subscription})
    assert watched['result']['source']['kind'] == 'copilot', watched
    assert watched['result']['source']['session_id'] == session, watched
    unwatched = ws.request(73, 'agent_conversation_source_unwatch', {'subscription_id': subscription})
    assert unwatched['result']['removed'], unwatched
    value = explicit_cli(cli, env, url, cookie, 'todos', pane)
    assert value['source']['session_id'] == session and value['state'] == 'unavailable'
    assert value['reason'] == 'unsupported' and value['items'] == []
    assert record.read_bytes() == before


def exercise_wss(soda, cli, root):
    """Authenticated CLI over a private CA and an actual TLS server."""
    import selectors
    import shlex
    import ssl
    import time
    import urllib.request
    import uuid
    from native_ws import WebSocket
    root.mkdir(mode=0o700)
    env = private_environment(root)
    openssl = shutil.which('openssl')
    assert openssl, 'openssl required for private TLS fixture'
    def cert(*args):
        result = subprocess.run([openssl, *args], cwd=root, env=env, capture_output=True, timeout=15)
        assert result.returncode == 0, 'private certificate setup failed'
    cert('req','-x509','-newkey','ec','-pkeyopt','ec_paramgen_curve:P-256','-nodes','-days','2',
         '-subj','/CN=Private CA','-keyout','ca.key','-out','ca.pem')
    cert('req','-new','-newkey','ec','-pkeyopt','ec_paramgen_curve:P-256','-nodes',
         '-subj','/CN=localhost','-keyout','server.key','-out','server.csr')
    (root/'extensions').write_text('subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n')
    cert('x509','-req','-in','server.csr','-CA','ca.pem','-CAkey','ca.key','-CAcreateserial',
         '-days','2','-extfile','extensions','-out','server.pem')
    def line(stream):
        with selectors.DefaultSelector() as selector:
            selector.register(stream, selectors.EVENT_READ)
            assert selector.select(10), 'TLS server startup timed out'
            return json.loads(stream.readline())
    actor, script = make_report_actor(root)
    session = str(uuid.uuid4())
    project = root/'project'; project.mkdir(mode=0o700)
    ready = root/'actor-ready'; receipt = root/'received'
    process = subprocess.Popen([str(soda),'serve','--state-dir',str(root/'state'),'--listen','0.0.0.0:0',
        '--tls-cert',str(root/'server.pem'),'--tls-key',str(root/'server.key'),'--tls-host','localhost'],
        cwd=root,env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    ws = None
    try:
        assert process.stdout is not None and process.stderr is not None
        started = line(process.stdout); url = started['url']; token = line(process.stderr)['token']
        context = ssl.create_default_context(cafile=str(root/'ca.pem'))
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}),
            urllib.request.HTTPSHandler(context=context))
        def post(path, data, cookie=None):
            headers = {'Content-Type':'application/json'}
            if cookie: headers['Cookie'] = cookie
            request = urllib.request.Request(url+path,data=json.dumps(data).encode(),headers=headers,method='POST')
            with opener.open(request,timeout=8) as response:
                return json.loads(response.read()), response.headers
        _, headers = post('/api/v1/login', {'token':token})
        cookie = headers['Set-Cookie'].split(';',1)[0]
        created, _ = post('/api/v1/workspaces', {'cwd':str(project),'shell':'/bin/sh'}, cookie)
        pane = created['pane_id']
        request = urllib.request.Request(url+f'/api/v1/panes/{pane}/status', headers={'Cookie':cookie})
        with opener.open(request,timeout=8) as response: run = json.load(response)['run_id']
        ws = WebSocket(url, cookie.split('=',1)[1], context=context)
        command = shlex.join([str(actor),str(script),str(cli),session,str(ready),str(receipt)])+'\n'
        assert ws.input(pane,run,command.encode())['accepted_bytes'] == len(command.encode())
        deadline=time.monotonic()+10
        while not ready.exists():
            assert time.monotonic()<deadline, 'TLS report did not start'
            time.sleep(.05)
        value = explicit_cli(cli,env,url,cookie,'notes',pane,ca_file=root/'ca.pem')
        assert value['source']['session_id'] == session and value['notes'] == []
        value = explicit_cli(cli,env,url,cookie,'todos',pane[:8],ca_file=root/'ca.pem')
        assert value['source']['session_id'] == session and value['state'] == 'unavailable'
    finally:
        if ws is not None: ws.socket.close()
        if process.poll() is None: process.terminate()
        _, error = process.communicate(timeout=12)
        assert process.returncode == 0 and not error, 'private TLS server shutdown failed'


def report_another_pane(root, url, cookie, ws, actor, script, cli, session, project, label):
    import shlex
    import time
    from smoke_operator_requests import call
    created = call(url, '/api/v1/workspaces', {'cwd': str(project), 'shell': '/bin/sh'},
                   cookie=cookie, expected=201)[1]
    pane = created['pane_id']
    run = call(url, f'/api/v1/panes/{pane}/status', cookie=cookie)[1]['run_id']
    ready = root / (label + '-ready')
    received = root / (label + '-received')
    line = shlex.join([str(actor), str(script), str(cli), session, str(ready), str(received)]) + '\n'
    assert ws.input(pane, run, line.encode())['accepted_bytes'] == len(line.encode())
    deadline = time.monotonic() + 10
    while not ready.exists():
        assert time.monotonic() < deadline, (label, 'report did not become ready')
        time.sleep(.05)
    return pane


def exercise_tty(soda, root, env, pane, received, state, *, explicit):
    """Drive one normal local TTY, with evidence from its rendered frame."""
    import time
    from smoke_terminal_default_launch import outer
    from smoke_terminal_input import start_probe
    from smoke_terminal_tab_management import COLUMNS, ROWS, OPEN, frame, send, resize
    from smoke_terminal_workspace_management import normal
    artifact = Path(os.environ['SODA_TEST_SESSION_TOOLS_LOGDIR'])
    assert artifact.is_absolute() and artifact.is_dir()
    log = artifact / ('tty-explicit' if explicit else 'tty-default')
    log.mkdir(exist_ok=True)
    arguments = ['--state-dir', str(state)] if explicit else []
    with outer(str(soda), arguments, root / 'viewer.pid', root, env,
               dimensions=(COLUMNS, ROWS)) as (tty, _attrs):
        try:
            send(tty, b'\n', log)
            start = start_probe(tty)
            tty.until(OPEN, start)
            resize(tty.fd, COLUMNS, ROWS)
            normal(tty, pane, log, 'normal')
            # The header can precede input admission. Retry harmless lines until
            # the actor receives one, then require its response in a real frame.
            def roundtrip(marker, name):
                initial = received.read_bytes() if received.exists() else b''
                marker_offset = len(tty.data)
                deadline = time.monotonic() + 10
                while time.monotonic() < deadline:
                    send(tty, marker + b'\r', log)
                    end = min(deadline, time.monotonic() + .2)
                    while time.monotonic() < end:
                        if received.exists() and marker + b'\n' in received.read_bytes()[len(initial):]:
                            frame(tty, 'ACTOR_RECEIVED ' + marker.decode(), log, name, after=marker_offset)
                            return
                        time.sleep(.02)
                raise AssertionError(name + ': TUI input did not reach private actor')
            roundtrip(b'TTY_SESSION_READY', 'actor-roundtrip')
            before = received.read_bytes()
            def key(data, text, name):
                offset = len(tty.data)
                send(tty, data, log)
                return frame(tty, text, log, name, after=offset)
            key(b'\x02b', 'Local work', 'local-work')
            key(b'N', 'Session notes', 'notes')
            frame(tty, 'Persistent', log, 'loaded')
            if not explicit:
                key(b'\x1b', 'Local work', 'notes-close')
                key(b'T', 'Agent ToDo', 'todos')
                frame(tty, 'private task', log, 'todo-loaded')
                key(b'\x1b', 'Local work', 'todos-close')
                key(b'\x1b', 'input ' + pane[:8], 'terminal-return')
                assert received.read_bytes() == before, 'overlay keys leaked into private pane'
                roundtrip(b'TTY_DEFAULT_RETURN', 'default-return-roundtrip')
                return
            key(b'\x0e', 'Title:', 'new')
            key(b'TTY title', 'TTY title', 'title')
            key(b'\tgroup', 'Group: group', 'group')
            key(b'\ttag', 'Tags: tag', 'tag')
            key(b'\tline one\rline two', 'line one', 'body')
            key(b'\x13', 'Saved', 'save')
            key(b'\x18', 'Delete TTY title', 'delete-confirm')
            offset = len(tty.data)
            send(tty, b'\x1b', log)
            frame(tty, 'Session notes', log, 'delete-cancel', after=offset,
                  predicate=lambda f: 'Delete TTY title' not in '\n'.join(f['lines'])
                  and 'line one' in '\n'.join(f['lines']))
            key(b'\x18', 'Delete TTY title', 'delete-confirm-again')
            offset = len(tty.data)
            send(tty, b'y', log)
            # The body editor stays focused while the delete is pending. Its
            # cleared content proves the response replaced the old draft, so
            # the following Tab cannot be discarded as a pending operation.
            frame(tty, 'Session notes', log, 'delete-applied', after=offset,
                  predicate=lambda f: 'Delete TTY title' not in '\n'.join(f['lines'])
                  and 'line one' not in '\n'.join(f['lines'])
                  and 'line two' not in '\n'.join(f['lines']))
            key(b'\t', 'Search:', 'delete-search')
            frame(tty, 'Search:', log, 'delete-settled',
                  predicate=lambda f: 'TTY title' not in '\n'.join(f['lines']))
            key(b'\x0e', 'Title:', 'new-after-delete')
            key(b'TTY title', 'TTY title', 'title-after-delete')
            key(b'\tgroup', 'Group: group', 'group-after-delete')
            key(b'\ttag', 'Tags: tag', 'tag-after-delete')
            key(b'\tbody', 'body', 'body-after-delete')
            key(b'\x13', 'Saved', 'save-after-delete')
            key(b'\tTTY title', 'Search: TTY title', 'search')
            key(b'\t\t', 'Title: TTY title', 'select-title')
            key(b' changed', 'Unsaved', 'dirty')
            key(b'\x1b', 'y discard and close', 'dirty-close')
            key(b'\x1b', 'Unsaved', 'dirty-cancel')
            key(b'\x1b', 'y discard and close', 'dirty-confirm')
            key(b'y', 'Local work', 'notes-close')
            key(b'T', 'Agent ToDo', 'todos')
            frame(tty, 'private task', log, 'todo-loaded')
            key(b'\x1b', 'Local work', 'todos-close')
            key(b'\x1b', 'input ' + pane[:8], 'terminal-return')
            assert received.read_bytes() == before, 'overlay keys leaked into private pane'
            roundtrip(b'TTY_SESSION_RETURN', 'session-return-roundtrip')
        finally:
            (log / 'outer.bin').write_bytes(tty.data)


if __name__ == '__main__':
    import sys
    import tempfile
    assert len(sys.argv) == 3, 'usage: sessiontools_formal.py /absolute/soda /absolute/sodactl'
    soda, cli = (Path(arg).resolve(strict=True) for arg in sys.argv[1:])
    with tempfile.TemporaryDirectory(prefix='soda-session-tools-') as directory:
        root = Path(directory)
        exercise_cli(soda, cli, root)
        exercise_wss(soda, cli, root / "tls")
    print('ok private CLI: authenticated UUID/prefix, own-pane notes and todos, rejection and record unchanged', flush=True)
