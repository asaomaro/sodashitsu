#!/usr/bin/env python3
"""Exercise the committed server and CLI with private settings and a private TLS CA."""
from pathlib import Path
import json
import os
import selectors
import shutil
import subprocess
import sys
import tempfile

assert len(sys.argv) == 3, 'expected soda and sodactl binaries'
soda, ctl = (str(Path(p).resolve(strict=True)) for p in sys.argv[1:])
openssl = shutil.which('openssl')
assert openssl, 'openssl is required'
secret = 'PRIVATE_INTEGRATIONS_SECRET_6d41'

def line(stream):
    with selectors.DefaultSelector() as selector:
        selector.register(stream, selectors.EVENT_READ)
        assert selector.select(10), 'server startup timed out'
        value = stream.readline()
        assert value, 'server exited during startup'
        return json.loads(value)

def snapshot(root):
    return {str(p.relative_to(root)): (p.stat().st_mode, p.read_bytes())
            for p in root.rglob('*') if p.is_file()}

def cert(root, args):
    result = subprocess.run([openssl, *args], cwd=root, capture_output=True, timeout=10)
    assert result.returncode == 0, 'private certificate setup failed'

def run():
    with tempfile.TemporaryDirectory(prefix='soda-integrations-') as temporary:
        root = Path(temporary)
        home, binpath, state = root/'home', root/'bin', root/'state'
        home.mkdir(mode=0o700); binpath.mkdir(mode=0o700)
        marker = root/'executed'
        for name in ('claude', 'codex', 'copilot', 'sodactl'):
            path = binpath/name
            path.write_text('#!/bin/sh\nprintf executed > "'+str(marker)+'"\n')
            path.chmod(0o700)
        claude, codex, copilot = (home/'.claude', home/'.codex', home/'.copilot'/'hooks')
        for directory in (claude, codex, copilot): directory.mkdir(parents=True, mode=0o700)
        def write(path, data):
            path.write_text(json.dumps(data)); path.chmod(0o600)
        cmd = {'type':'command','command':'sodactl','args':['agent','report-hook','--engine','claude']}
        hooks = {name:[{'hooks':[cmd]}] for name in ('SessionStart','SessionEnd','Notification','UserPromptSubmit','SubagentStart','SubagentStop')}
        hooks['Notification'][0]['matcher'] = 'idle_prompt'
        write(claude/'settings.json', {'hooks':hooks, 'secret':secret})
        write(codex/'hooks.json', {'hooks':{'SessionStart':[{'hooks':[{'type':'command','command':'sodactl agent report-hook --engine codex'}]}]}, 'secret':secret})
        write(copilot/'soda-agent-report.json', {'version':1,'hooks':{},'secret':secret})
        cert(root, ['req','-x509','-newkey','ec','-pkeyopt','ec_paramgen_curve:P-256','-nodes','-days','2','-subj','/CN=Private CA','-keyout','ca.key','-out','ca.pem'])
        cert(root, ['req','-new','-newkey','ec','-pkeyopt','ec_paramgen_curve:P-256','-nodes','-subj','/CN=localhost','-keyout','server.key','-out','server.csr'])
        (root/'extensions').write_text('subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n')
        cert(root, ['x509','-req','-in','server.csr','-CA','ca.pem','-CAkey','ca.key','-CAcreateserial','-days','2','-extfile','extensions','-out','server.pem'])
        env = {k:v for k,v in os.environ.items() if k not in ('SODA_TOKEN','SODA_SESSION','CLAUDE_CONFIG_DIR','CODEX_HOME','COPILOT_HOME','HTTP_PROXY','HTTPS_PROXY','ALL_PROXY','http_proxy','https_proxy','all_proxy')}
        env.update(HOME=str(home), PATH=str(binpath), NO_PROXY='*', no_proxy='*')
        process = subprocess.Popen([soda,'serve','--state-dir',str(state),'--listen','0.0.0.0:0','--tls-cert',str(root/'server.pem'),'--tls-key',str(root/'server.key'),'--tls-host','localhost'], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        try:
            ready = line(process.stdout); assert ready['event'] == 'ready'
            url = ready['url']; assert url.startswith('https://localhost:')
            token = line(process.stderr)['token']
            def cli(args, session=None, token_value=None, expected=0):
                child = dict(env)
                if session is not None: child['SODA_SESSION'] = session
                if token_value is not None: child['SODA_TOKEN'] = token_value
                result = subprocess.run([ctl,*args,'--url',url,'--ca-file',str(root/'ca.pem')], env=child, capture_output=True, text=True, timeout=15)
                assert result.returncode == expected, (args, result.returncode, result.stderr)
                assert secret not in result.stdout and secret not in result.stderr
                if expected: assert not result.stdout
                return result.stdout
            session = cli(['login'], token_value=token).strip()
            assert len(session) == 43
            def query(json_mode=True, session_value=session, expected=0):
                return cli(['agent','integrations'] + (['--json'] if json_mode else []), session=session_value, expected=expected)
            before_home, before_state = snapshot(home), snapshot(state)
            result = json.loads(query())
            assert result == {'agents':{'claude':{'cli':'detected','hook':'installed'},'codex':{'cli':'detected','hook':'needs_update'},'copilot':{'cli':'detected','hook':'not_installed'}}}
            table = query(False)
            assert table == 'kind\t実行ファイル\tフック\nclaude\tあり\t導入済み\ncodex\tあり\t更新が必要\ncopilot\tあり\t未導入\n'
            query(session_value='A'*43, expected=3)
            assert snapshot(home) == before_home and snapshot(state) == before_state and not marker.exists()
            # Fixture changes occur between the two independently snapshotted queries.
            (binpath/'codex').unlink()
            (copilot/'soda-agent-report.json').write_text('{invalid '+secret)
            before_home, before_state = snapshot(home), snapshot(state)
            result = json.loads(query())
            assert result['agents']['codex'] == {'cli':'not_detected','hook':'needs_update'}
            assert result['agents']['copilot'] == {'cli':'detected','hook':'unknown'}
            assert snapshot(home) == before_home and snapshot(state) == before_state and not marker.exists()
            process.terminate(); out, err = process.communicate(timeout=12)
            assert process.returncode == 0 and secret not in out and secret not in err and not marker.exists()
        finally:
            if process.poll() is None:
                process.kill(); process.communicate(timeout=5)
    print('agent integrations: private WSS, table/JSON, partial/unknown, authentication and read-only checks passed')

if __name__ == '__main__':
    run()
