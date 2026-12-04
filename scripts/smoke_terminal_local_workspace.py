"""Real outer-TTY and CLI local workspace smoke in isolated state.

Usage: python3 scripts/smoke_terminal_local_workspace.py SODA SODACTL NEW_LOG_DIR [CASE ...]
CASE: basic project cli-workspace cli-files edges owner aba disconnect run editor (default: all).
Run cli-files only under the owned Git-capable private user namespace; verify
host loader bytes/metadata before and after using terminal_remote_git_namespace.
Use immutable fixed binaries and a new log directory. No credentials are logged.
"""
from contextlib import ExitStack
from pathlib import Path
import json, os, selectors, signal, socket, subprocess, sys, tempfile, time, urllib.request, uuid
sys.path.insert(0, str(Path.cwd() / "scripts"))
from smoke_terminal_agent_fork import displayed_on
from smoke_terminal_tab_management import pane_run
from smoke_operator_requests import call, setup_screen
from smoke_terminal_workspace_management import (setup,fixture,login,create_pane,snapshot,
    tapped_outer,outer,launch,send,frame,normal,fence,leave,one_outer_read)

def case_basic(soda,cli,root,log,explicit):
    state,env,program=setup(root,log,explicit)
    project=root/'project';project.mkdir();sample=project/'sample.txt';sample.write_bytes('first\r\n日本語\n'.encode())
    fixture.binary=soda
    with fixture.server(state,env,root) as (_,url,token):
        cookie=login(url,token)
        pane,run=create_pane(url,cookie,root,program)
        [workspace]=snapshot(url,cookie)['workspaces']
        cli_env=env.copy();cli_env['SODA_SESSION']=cookie.split('=',1)[1]
        request=subprocess.run([cli,'workspace','project','set','--workspace',workspace['id'],'--path',str(project),'--url',url],env=cli_env,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=25)
        assert request.returncode==0 and not request.stderr
        (log/'project-cli.json').write_text(request.stdout.decode())
        viewer=tapped_outer(soda,['--state-dir',str(state)],root/'viewer.pid',root,env,origin=url) if explicit else outer(soda,[],root/'viewer.pid',root,env)
        with viewer as (tty,attrs):
            start,receipt=launch(tty,pane,root,log,explicit)
            offset=len(tty.data);send(tty,b'\x02w',log)
            frame(tty,'sample.txt',log,'list',after=offset,predicate=lambda f:f['lines'][0]=='Local workspace')
            offset=len(tty.data);send(tty,b'\r',log)
            frame(tty,'first',log,'read',after=offset,predicate=lambda f:f['lines'][0]=='Local workspace')
            offset=len(tty.data);send(tty,b'e',log)
            frame(tty,'Ctrl+S',log,'editor',after=offset)
            send(tty,b'\x1b[F',log)
            offset=len(tty.data);send(tty,b'\x1b[200~-edited\x1b[201~',log)
            frame(tty,'first-edited',log,'edited',after=offset)
            send(tty,b'\x13',log)
            fixture.until(lambda:sample.read_bytes()=='first-edited\r\n日本語\n'.encode(),timeout=10)
            offset=len(tty.data);send(tty,b'\x12',log)
            frame(tty,'Save ',log,'queued-record',after=offset)
            offset=len(tty.data);send(tty,b'r',log)
            frame(tty,'Saved',log,'saved-record',after=offset)
            for index in range(4):
                offset=len(tty.data);send(tty,b'\x1b',log)
                if index==3:normal(tty,pane,log,'returned',after=offset)
                else:frame(tty,'Local workspace',log,'return-'+str(index),after=offset)
            fence(tty,receipt,log,'ready-return')
            before=receipt.read_bytes();send(tty,b'AFTER_LOCAL_FILES',log)
            fixture.until(lambda:b'AFTER_LOCAL_FILES' in receipt.read_bytes()[len(before):],timeout=5)
            assert sample.read_bytes()=='first-edited\r\n日本語\n'.encode()
            assert b'-edited' not in receipt.read_bytes() and b'\x13' not in receipt.read_bytes()
            assert snapshot(url,cookie)['workspaces'][0]['id']==workspace['id']
            leave(tty,start,attrs)
            (log/'result.json').write_text(json.dumps({'passed':True,'explicit_state':explicit,'workspace':workspace['id'],'pane':pane,'run':run,'qualified':'basic file edit/save/record/return; adversarial paths separate'},indent=2)+'\n')


def case_project(soda,output):
    output=Path(output).resolve();assert not output.exists();output.mkdir()
    root=Path(tempfile.mkdtemp(prefix='soda-owned-tui-project-'))/'case'
    state,env,program=setup(root,output/'screens',True);log=output/'screens';project=root/'project';project.mkdir();sample=project/'sample.txt';original='first\r\n日本語\n'.encode();sample.write_bytes(original);fixture.binary=soda
    with fixture.server(state,env,root) as (_,url,token):
        cookie=login(url,token);pane,runid=create_pane(url,cookie,root,program);[workspace]=snapshot(url,cookie)['workspaces']
        with tapped_outer(soda,['--state-dir',str(state)],root/'viewer.pid',root,env,origin=url) as (tty,attrs):
            start,receipt=launch(tty,pane,root,log,True)
            offset=len(tty.data);send(tty,b'\x02w',log);frame(tty,'Project: (not set)',log,'unconfigured',after=offset)
            offset=len(tty.data);send(tty,b's',log);frame(tty,'Project path:',log,'path-input',after=offset)
            send(tty,b'\x1b[200~'+str(project).encode()+b'\x1b[201~',log)
            offset=len(tty.data);send(tty,b'\r',log);frame(tty,'Set project to',log,'set-confirm',after=offset)
            offset=len(tty.data);send(tty,b'\x1b[C',log);frame(tty,'> Confirm',log,'set-approved',after=offset)
            offset=len(tty.data);send(tty,b'\r',log);frame(tty,'sample.txt',log,'set-list',after=offset)
            assert snapshot(url,cookie)['workspaces'][0]['project_dir']==str(project)
            offset=len(tty.data);send(tty,b'/',log);frame(tty,'Search:',log,'search-input',after=offset)
            send(tty,b'\x0e',log);send(tty,b'\x14',log);send(tty,'日本語'.encode(),log)
            offset=len(tty.data);send(tty,b'\r',log);frame(tty,'sample.txt',log,'search-hit',after=offset,predicate=lambda f:any('日本語' in s and 'sample.txt' in s for s in f['lines']))
            offset=len(tty.data);send(tty,b'\r',log);read=frame(tty,'日本語',log,'search-read',after=offset,predicate=lambda f:'e edit' in f['lines'][-1]);assert read['cursor'][1]==3,read['cursor']
            offset=len(tty.data);send(tty,b'e',log);frame(tty,'Ctrl+S',log,'editing',after=offset)
            send(tty,b'\x1b[F',log);offset=len(tty.data);send(tty,b'\x1b[200~-discard\x1b[201~',log);frame(tty,'日本語-discard',log,'dirty',after=offset)
            offset=len(tty.data);send(tty,b'\x1b',log);frame(tty,'Discard changes?',log,'discard-default',after=offset)
            offset=len(tty.data);send(tty,b'\r',log);frame(tty,'日本語-discard',log,'kept-by-default',after=offset)
            offset=len(tty.data);send(tty,b'\x1b',log);frame(tty,'Discard changes?',log,'discard-again',after=offset)
            send(tty,b'\x1b[C',log);offset=len(tty.data);send(tty,b'\r',log);frame(tty,'日本語',log,'discarded',after=offset,predicate=lambda f:'e edit' in f['lines'][-1] and not any('-discard' in s for s in f['lines']))
            assert sample.read_bytes()==original
            offset=len(tty.data);send(tty,b'\x1b',log);frame(tty,'sample.txt',log,'back-search',after=offset)
            offset=len(tty.data);send(tty,b'\x1b',log);frame(tty,'sample.txt',log,'back-list',after=offset)
            offset=len(tty.data);send(tty,b'p',log);frame(tty,'Project:',log,'project',after=offset)
            offset=len(tty.data);send(tty,b'u',log);frame(tty,'Clear project?',log,'clear-confirm',after=offset)
            send(tty,b'\x1b[C',log);offset=len(tty.data);send(tty,b'\r',log);frame(tty,'Project: (not set)',log,'cleared',after=offset)
            assert snapshot(url,cookie)['workspaces'][0]['project_dir'] is None
            offset=len(tty.data);send(tty,b'\x1b',log);normal(tty,pane,log,'normal-return',after=offset);fence(tty,receipt,log,'ready-return')
            assert b'-discard' not in receipt.read_bytes() and sample.read_bytes()==original
            leave(tty,start,attrs)
            (output/'result.json').write_text(json.dumps({'passed':True,'workspace':workspace['id'],'pane':pane,'run':runid,'cases':['PJ set','search mode/case/line','default keep editing','confirmed discard raw original','PJ clear','same PTY return']},indent=2)+'\n')
    print('TUI PJ set/search/discard/clear and same PTY return passed')

def case_cli_workspace(soda,cli,log):
    assert soda.is_file() and cli.is_file()
    assert not log.exists(), 'immutable fixture label exists'
    log.mkdir()
    home=log/'home'; home.mkdir()
    project=Path(tempfile.mkdtemp(prefix='soda-owned-cli-project-'))
    (project/'text.txt').write_bytes('first\r\n日本語\n'.encode())
    state=log/'state'
    env={'PATH':'/usr/bin:/bin','HOME':str(home),'XDG_CONFIG_HOME':str(home/'config'),
         'XDG_DATA_HOME':str(home/'data'),'XDG_CACHE_HOME':str(home/'cache'),'LANG':'C.UTF-8'}
    server=None
    url=None
    session=None

    def line(stream):
        with selectors.DefaultSelector() as selector:
            selector.register(stream,selectors.EVENT_READ)
            assert selector.select(10), 'server did not announce readiness'
            raw=stream.readline(); assert raw, 'server ended before announcement'
            return json.loads(raw)

    def start():
        nonlocal server,url,session
        server=subprocess.Popen([str(soda),'serve','--state-dir',str(state),'--listen','127.0.0.1:0'],
            cwd=home,env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        ready=line(server.stdout); assert ready['event']=='ready'
        url=ready['url']
        if not log.joinpath('cli-session-marker').exists():
            issued=line(server.stderr); assert issued['event']=='token_created'
            req=urllib.request.Request(url+'/api/v1/login',data=json.dumps({'token':issued['token']}).encode(),
                headers={'Content-Type':'application/json'},method='POST')
            with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(req,timeout=10) as r:
                assert r.status==200
                session=r.headers['Set-Cookie'].split(';',1)[0].split('=',1)[1]
            log.joinpath('cli-session-marker').write_text('owned first start\n')
        env['SODA_SESSION']=session

    def stop():
        nonlocal server
        server.terminate()
        stdout,stderr=server.communicate(timeout=15)
        assert server.returncode==0, 'server did not join cleanly'
        assert 'panic' not in stderr.lower()
        server=None

    sequence=0

    def call(args, expected=0, *, authenticated=True):
        nonlocal sequence
        sequence+=1
        command=[str(cli),'workspace',*args,'--url',url]
        local=env.copy()
        if not authenticated:
            local['SODA_SESSION']='A'*43
        p=subprocess.run(command,cwd=home,env=local,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=25)
        receipt={'args':args,'exit':p.returncode,'stdout':p.stdout.decode(),'stderr':p.stderr.decode()}
        (log/f'cli-{sequence:02}.json').write_text(json.dumps(receipt,ensure_ascii=False,indent=2)+'\n')
        assert p.returncode==expected, f'CLI {sequence} exit={p.returncode}, expected {expected}'
        if expected==0:
            assert not p.stderr, f'CLI {sequence} successful stderr'
            assert len(p.stdout.splitlines())==1
            return json.loads(p.stdout)
        assert not p.stdout, f'CLI {sequence} failure stdout'
        assert len(p.stderr.splitlines())==1
        value=json.loads(p.stderr); assert isinstance(value['error']['message'],str)
        assert value.get('phase') in ('not_sent','rejected','partial','pending','unknown')
        assert session not in p.stderr.decode(), 'credential leaked in failure'
        return value

    try:
        start()
        first=call(['list']); assert isinstance(first['workspaces'],list)
        created=call(['create','--cwd',str(project),'--shell','/bin/cat'])
        ws=created['workspace_id']; assert str(uuid.UUID(ws))==ws
        assert all(str(uuid.UUID(created[k]))==created[k] for k in ('tab_id','pane_id'))
        got=call(['project','get','--workspace',ws]); assert got['workspace_id']==ws and got['project_dir'] is None
        renamed=call(['rename','--workspace',ws,'--label','CLI 日本語']); assert renamed['workspace_id']==ws
        listed=call(['list']); assert any(w['workspace_id']==ws and w['label']=='CLI 日本語' for w in listed['workspaces'])
        changed=call(['project','set','--workspace',ws,'--path',str(project)])
        assert changed['workspace_id']==ws and changed['project_dir']==str(project) and changed['changed'] is True
        op=changed['operation_id']; assert str(uuid.UUID(op))==op
        observed=call(['project','operation','--operation-id',op]); assert observed['operation']['operation_id']==op
        assert observed['operation']['domain']=='config' and observed['operation']['status']=='succeeded'
        noop=call(['project','set','--workspace',ws,'--path',str(project)])
        assert noop['changed'] is False and noop['operation_id'] is None
        call(['project','get','--workspace',ws],3,authenticated=False)
        call(['close','--workspace',ws,'--confirm',str(uuid.uuid4())],2)
        call(['project','set','--workspace',ws,'--path','relative'],2)
        stop(); start()
        restored=call(['project','get','--workspace',ws]); assert restored['project_dir']==str(project)
        cleared=call(['project','clear','--workspace',ws]); assert cleared['project_dir'] is None
        assert call(['project','get','--workspace',ws])['project_dir'] is None
        closed=call(['close','--workspace',ws,'--confirm',ws]); assert closed['workspace_id']==ws and closed['closed'] is True
        assert all(w['workspace_id']!=ws for w in call(['list'])['workspaces'])
        stop()
        (log/'result.json').write_text(json.dumps({'passed':True,'cli_calls':sequence,'cases':['workspace lifecycle','PJ get/set/operation','same-value no mutation','auth failure','close confirmation refusal','relative PJ refusal','normal restart persisted PJ','clear','confirmed close']},indent=2)+'\n')
        print('normal workspace/PJ CLI smoke passed',sequence,'commands')
    finally:
        if server is not None and server.poll() is None:
            server.kill(); server.communicate(timeout=5)

def case_cli_files(soda,cli,log):
    assert soda.is_file() and cli.is_file()
    assert not log.exists(), 'immutable fixture label exists'
    log.mkdir()
    home=log/'home'; home.mkdir()
    project=Path(tempfile.mkdtemp(prefix='soda-t2-owned-project-'))
    (project/'text.txt').write_bytes('first\r\n日本語\n'.encode())
    state=log/'state'
    env={'PATH':'/usr/bin:/bin','HOME':str(home),'XDG_CONFIG_HOME':str(home/'config'),
         'XDG_DATA_HOME':str(home/'data'),'XDG_CACHE_HOME':str(home/'cache'),'LANG':'C.UTF-8'}
    server=None
    url=None
    session=None

    def line(stream):
        with selectors.DefaultSelector() as selector:
            selector.register(stream,selectors.EVENT_READ)
            assert selector.select(10), 'server did not announce readiness'
            raw=stream.readline(); assert raw, 'server ended before announcement'
            return json.loads(raw)

    def start():
        nonlocal server,url,session
        server=subprocess.Popen([str(soda),'serve','--state-dir',str(state),'--listen','127.0.0.1:0'],
            cwd=home,env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        ready=line(server.stdout); assert ready['event']=='ready'
        url=ready['url']
        if not log.joinpath('cli-session-marker').exists():
            issued=line(server.stderr); assert issued['event']=='token_created'
            req=urllib.request.Request(url+'/api/v1/login',data=json.dumps({'token':issued['token']}).encode(),
                headers={'Content-Type':'application/json'},method='POST')
            with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(req,timeout=10) as r:
                assert r.status==200
                session=r.headers['Set-Cookie'].split(';',1)[0].split('=',1)[1]
            log.joinpath('cli-session-marker').write_text('owned first start\n')
        env['SODA_SESSION']=session

    def stop():
        nonlocal server
        server.terminate()
        stdout,stderr=server.communicate(timeout=15)
        assert server.returncode==0, 'server did not join cleanly'
        assert 'panic' not in stderr.lower()
        server=None

    sequence=0

    def call(args, expected=0, *, authenticated=True, body=None):
        nonlocal sequence
        sequence+=1
        command=[str(cli),'workspace',*args,'--url',url]
        local=env.copy()
        if not authenticated:
            local['SODA_SESSION']='A'*43
        p=subprocess.run(command,cwd=home,env=local,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=25,input=body)
        receipt={'args':args,'exit':p.returncode,'stdout':p.stdout.decode(),'stderr':p.stderr.decode()}
        (log/f'cli-{sequence:02}.json').write_text(json.dumps(receipt,ensure_ascii=False,indent=2)+'\n')
        assert p.returncode==expected, f'CLI {sequence} exit={p.returncode}, expected {expected}'
        if expected==0:
            assert not p.stderr, f'CLI {sequence} successful stderr'
            assert len(p.stdout.splitlines())==1
            return json.loads(p.stdout)
        assert not p.stdout, f'CLI {sequence} failure stdout'
        assert len(p.stderr.splitlines())==1
        value=json.loads(p.stderr); assert isinstance(value['error']['message'],str)
        assert value.get('phase') in ('not_sent','rejected','partial','pending','unknown')
        assert session not in p.stderr.decode(), 'credential leaked in failure'
        return value

    try:
        start()
        for args in (['init','-q'],['add','text.txt'],['-c','user.name=Owned fixture','-c','user.email=owned@example.invalid','commit','-qm','fixture']):
            subprocess.run(['git','-C',str(project),*args],env=env,check=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        commit=subprocess.check_output(['git','-C',str(project),'rev-parse','HEAD'],env=env,text=True).strip()
        created=call(['create','--cwd',str(project),'--shell','/bin/cat']);ws=created['workspace_id']
        call(['project','set','--workspace',ws,'--path',str(project)])
        scope=call(['file','scope','--workspace',ws]);assert scope['scope']['workspace_id']==ws and scope['scope']['project_dir']==str(project)
        listed=call(['file','list','--workspace',ws]);assert listed['result']['path']=='' and any(x['name']=='text.txt' for x in listed['result']['entries'])
        search=call(['file','search','--workspace',ws,'--query','日本語','--mode','text','--case-sensitive']);assert search['result']['matches'][0]['line']==2
        read=call(['file','read','--workspace',ws,'--path','text.txt']);doc=read['result']['document_id'];assert read['result']['text']=='first\r\n日本語\n'
        replacement='saved\r\n\t日本語新規\n'
        saved=call(['file','save','--document-id',doc],body=replacement.encode());assert saved['document_id']==doc and saved['phase'] in ('accepted','saved')
        deadline=time.monotonic()+5
        while True:
            observed=call(['file','status','--document-id',doc]);assert observed['phase']=='observed' and observed['document_id']==doc
            if observed['result']['state'] in ('saved','failed','cancelled','unknown'):break
            assert time.monotonic()<deadline;time.sleep(.01)
        assert observed['result']['state']=='saved' and (project/'text.txt').read_bytes()==replacement.encode()
        for args in (['status'],['history'],['show','--commit',commit],['diff'],['diff','--staged','--path','text.txt']):
            value=call(['git',*args,'--workspace',ws]);assert value['workspace_id']==ws and value['version']==1
        call(['file','save','--document-id',doc,'--workspace',ws],2,body=b'forbidden alternate target')
        call(['file','read','--workspace',ws,'--path','../outside'],2)
        call(['file','save','--document-id',doc],2,body=b'X'*(512*1024+1))
        call(['file','save','--document-id',doc],2,body=b'\xff')
        assert (project/'text.txt').read_bytes()==replacement.encode()
        second=call(['file','read','--workspace',ws,'--path','text.txt'])['result']['document_id']
        (project/'text.txt').write_bytes(b'external writer')
        reply=call(['file','save','--document-id',second],body=b'must not overwrite')
        deadline=time.monotonic()+5
        while True:
            conflict=call(['file','status','--document-id',second])
            if conflict['result']['state'] in ('saved','failed','cancelled','unknown'):break
            assert time.monotonic()<deadline;time.sleep(.01)
        assert conflict['result']['state']=='failed' and conflict['result']['error']=='file_changed'
        assert (project/'text.txt').read_bytes()==b'external writer'
        call(['project','clear','--workspace',ws])
        assert call(['file','status','--document-id',doc])['result']['state']=='saved'
        stop()
        (log/'result.json').write_text(json.dumps({'passed':True,'cli_calls':sequence,'qualification':'normal authenticated CLI file/Git API integration'},indent=2)+'\n')
        print('normal CLI files/Git smoke passed',sequence,'commands')
    finally:
        if server is not None and server.poll() is None:
            server.kill();server.communicate(timeout=5)


def case_edges(soda,cli,root,log):
    """LW04/05: read cancellation, input boundary, lost save and Signal."""
    state,env,program=setup(root,log,True)
    project=root/'project';project.mkdir();sample=project/'sample.txt';sample.write_bytes(b'first\r\nline\n')
    fixture.binary=soda
    with fixture.server(state,env,root) as (_,url,token):
        cookie=login(url,token);pane,run=create_pane(url,cookie,root,program)
        [workspace]=snapshot(url,cookie)['workspaces']
        env_cli=env.copy();env_cli['SODA_SESSION']=cookie.split('=',1)[1]
        p=subprocess.run([cli,'workspace','project','set','--workspace',workspace['id'],'--path',str(project),'--url',url],env=env_cli,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=25)
        assert p.returncode==0 and not p.stderr
        with tapped_outer(soda,['--state-dir',str(state)],root/'viewer.pid',root,env,origin=url) as (tty,attrs):
            start,receipt=launch(tty,pane,root,log,True)
            offset=len(tty.data);send(tty,b'\x02w',log);frame(tty,'sample.txt',log,'edge-list',after=offset)
            gate=tty.git_tap.hold_http_response('POST /api/v1/files/read ')
            send(tty,b'\r',log);assert gate.held.wait(6), 'read reply not held'
            offset=len(tty.data);send(tty,b'\x12',log);frame(tty,'r check',log,'read-cancel-records',after=offset)
            gate.release.set()
            offset=len(tty.data);send(tty,b'\x1b',log);frame(tty,'sample.txt',log,'read-cancel-return',after=offset)
            offset=len(tty.data);send(tty,b'\r',log);frame(tty,'first',log,'edge-read',after=offset)
            offset=len(tty.data);send(tty,b'e',log);frame(tty,'Ctrl+S',log,'edge-editor',after=offset)
            send(tty,b'\x1b[F',log);offset=len(tty.data);send(tty,b'\x1b[200~-dirty\x1b[201~',log);frame(tty,'first-dirty',log,'edge-dirty',after=offset)
            offset=len(tty.data);send(tty,b'\x1b',log);frame(tty,'Discard changes?',log,'edge-confirm',after=offset)
            offset=len(tty.data);one_outer_read(tty,b'\rGHOST_TAIL\x1b[200~GHOST_PASTE\x1b[201~\x02q\x1b[<64;3;3M',root,log,'edge-confirm-tail')
            result=frame(tty,'first-dirty',log,'edge-kept',after=offset)
            assert not any('GHOST_TAIL' in line or 'GHOST_PASTE' in line for line in result['lines'])
            offset=len(tty.data);send(tty,b'\x1b',log);frame(tty,'Discard changes?',log,'edge-confirm-again',after=offset)
            offset=len(tty.data);send(tty,b'\x12',log);frame(tty,'r check',log,'nested-records',after=offset)
            offset=len(tty.data);send(tty,b'\x1b',log);frame(tty,'first-dirty',log,'nested-return',after=offset)
            gate=tty.git_tap.hold_http_response('POST /api/v1/files/save ')
            send(tty,b'\x13',log);assert gate.held.wait(6), 'save reply not held'
            fixture.until(lambda:sample.read_bytes()==b'first-dirty\r\nline\n',timeout=10)
            offset=len(tty.data);send(tty,b'\x12',log)
            rec=frame(tty,'Save ',log,'edge-save-record',after=offset)
            import re
            ids=re.findall(r'Save ([0-9a-f-]{36})','\n'.join(rec['lines']))
            assert len(ids)==1;document=ids[0]
            # Do not release: the existing ResponseGate closes after 8 seconds.
            offset=len(tty.data);frame(tty,'unknown',log,'edge-save-unknown',after=offset)
            offset=len(tty.data);send(tty,b'r',log);saved=frame(tty,'Saved',log,'edge-save-observed',after=offset)
            assert document in '\n'.join(saved['lines'])
            assert len([x for x in tty.git_tap.starts if b'POST /api/v1/files/save ' in x])==1
            # Close and reopen the overlay in the same viewer/session, then query again.
            offset=len(tty.data);send(tty,b'\x1b',log);frame(tty,'first-dirty',log,'edge-after-record',after=offset)
            for index in range(3):
                offset=len(tty.data);send(tty,b'\x1b',log)
                if index==2:normal(tty,pane,log,'edge-normal',after=offset)
                else:frame(tty,'Local workspace',log,'edge-close-'+str(index),after=offset)
            fence(tty,receipt,log,'edge-ready');assert b'GHOST_TAIL' not in receipt.read_bytes() and b'GHOST_PASTE' not in receipt.read_bytes()
            offset=len(tty.data);send(tty,b'\x02w',log);frame(tty,'Local workspace',log,'edge-reopen',after=offset)
            offset=len(tty.data);send(tty,b'\x12',log);rec=frame(tty,document,log,'edge-reopen-record',after=offset)
            offset=len(tty.data);send(tty,b'r',log);frame(tty,'Saved',log,'edge-reopen-status',after=offset)
            assert len([x for x in tty.git_tap.starts if b'POST /api/v1/files/save ' in x])==1
            # Signal while a tracked record exists; capture original process status/report.
            offset=len(tty.data);os.kill(int((root/'viewer.pid').read_text()),signal.SIGTERM)
            tty.until(b'VIEWER_STATUS_',offset)
            tail=tty.data[offset:]
            assert document.encode() in tail and workspace['id'].encode() in tail
            assert b'--document-id' in tail and b'VIEWER_STATUS_0' in tail
            (log/'edge-result.json').write_text(json.dumps({'document':document,'workspace':workspace['id'],'pane':pane,'run':run,'save_posts':1})+'\n')


def case_owner(soda,cli,root,log):
    """LW06 representative: PJ ABA retires a delayed old read."""
    state,env,program=setup(root,log,True)
    project=root/'old';project.mkdir();(project/'old-only.txt').write_text('old secret')
    new=root/'new';new.mkdir();(new/'new-only.txt').write_text('new')
    fixture.binary=soda
    with fixture.server(state,env,root) as (_,url,token):
        cookie=login(url,token);pane,run=create_pane(url,cookie,root,program);[workspace]=snapshot(url,cookie)['workspaces']
        env_cli=env.copy();env_cli['SODA_SESSION']=cookie.split('=',1)[1]
        def set_project(path):
            p=subprocess.run([cli,'workspace','project','set','--workspace',workspace['id'],'--path',str(path),'--url',url],env=env_cli,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=25)
            assert p.returncode==0 and not p.stderr
        set_project(project)
        with tapped_outer(soda,['--state-dir',str(state)],root/'viewer.pid',root,env,origin=url) as (tty,attrs):
            start,receipt=launch(tty,pane,root,log,True)
            offset=len(tty.data);send(tty,b'\x02w',log);frame(tty,'old-only.txt',log,'owner-old-list',after=offset)
            gate=tty.git_tap.hold_http_response('POST /api/v1/files/read ')
            send(tty,b'\r',log);assert gate.held.wait(6)
            offset=len(tty.data);set_project(new);frame(tty,'Target changed',log,'owner-invalid',after=offset)
            set_project(project)  # ABA never reauthorizes the held read.
            gate.release.set()
            offset=len(tty.data);send(tty,b'\x12',log);frame(tty,'r check',log,'owner-records',after=offset)
            offset=len(tty.data);send(tty,b'\x1b',log);invalid=frame(tty,'Target changed',log,'owner-return-invalid',after=offset)
            assert not any('old secret' in row or 'old-only.txt' in row for row in invalid['lines'])
            offset=len(tty.data);send(tty,b'\x1b',log);normal(tty,pane,log,'owner-normal',after=offset)
            fence(tty,receipt,log,'owner-ready');assert b'old secret' not in receipt.read_bytes()
            leave(tty,start,attrs)


def set_project(cli, env, workspace, path, url):
    result=subprocess.run([cli,'workspace','project','set','--workspace',workspace,'--path',str(path),'--url',url],env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=25)
    assert result.returncode==0 and not result.stderr, result.stderr
    return json.loads(result.stdout)


def setup_project(soda, cli, root, log):
    state,env,program=setup(root,log,True)
    old=root/'old';old.mkdir();(old/'old-only.txt').write_text('OLD_DOCUMENT\n')
    desired=root/'desired';desired.mkdir();(desired/'desired-only.txt').write_text('DESIRED_DOCUMENT\n')
    third=root/'third';third.mkdir();(third/'third-only.txt').write_text('THIRD_DOCUMENT\n')
    fixture.binary=soda
    return state,env,program,old,desired,third


def aba(soda,cli,root,log):
    """Hold our app change response, observe B then C then B; no auto-adopt."""
    state,env,program,old,desired,third=setup_project(soda,cli,root,log)
    with fixture.server(state,env,root) as (_,url,token):
        cookie=login(url,token);pane,run=create_pane(url,cookie,root,program);[workspace]=snapshot(url,cookie)['workspaces']
        cli_env=env.copy();cli_env['SODA_SESSION']=cookie.split('=',1)[1]
        set_project(cli,cli_env,workspace['id'],old,url)
        with tapped_outer(soda,['--state-dir',str(state)],root/'viewer.pid',root,env,origin=url) as (tty,attrs):
            start,receipt=launch(tty,pane,root,log,True)
            offset=len(tty.data);send(tty,b'\x02w',log);frame(tty,'old-only.txt',log,'aba-old-list',after=offset)
            offset=len(tty.data);send(tty,b'p',log);frame(tty,'Project:',log,'aba-project',after=offset)
            offset=len(tty.data);send(tty,b's',log);frame(tty,'Project path:',log,'aba-path',after=offset)
            send(tty,b'\x1b[200~'+os.fsencode(desired)+b'\x1b[201~',log)
            offset=len(tty.data);send(tty,b'\r',log);frame(tty,'Set project to',log,'aba-confirm',after=offset)
            send(tty,b'\x1b[C',log)
            gate=tty.git_tap.hold_http_response('POST /api/v1/apps/change ')
            offset=len(tty.data);send(tty,b'\r',log);assert gate.held.wait(6), 'own change reply not held'
            fixture.until(lambda:snapshot(url,cookie)['workspaces'][0]['project_dir']==str(desired),timeout=5)
            frame(tty,'Target changed',log,'aba-first-generation',after=offset)
            list_before=sum(b'POST /api/v1/files/list ' in x for x in tty.git_tap.starts)
            set_project(cli,cli_env,workspace['id'],third,url)
            fixture.until(lambda:snapshot(url,cookie)['workspaces'][0]['project_dir']==str(third),timeout=5)
            set_project(cli,cli_env,workspace['id'],desired,url)
            fixture.until(lambda:snapshot(url,cookie)['workspaces'][0]['project_dir']==str(desired),timeout=5)
            offset=len(tty.data);gate.release.set()
            screen=frame(tty,'Project result recorded; confirm current target',log,'aba-not-adopted',after=offset)
            assert not any('old-only.txt' in x or 'desired-only.txt' in x or 'third-only.txt' in x for x in screen['lines'])
            assert sum(b'POST /api/v1/files/list ' in x for x in tty.git_tap.starts)==list_before
            offset=len(tty.data);send(tty,b'\x12',log);record=frame(tty,'Project ',log,'aba-record',after=offset)
            assert any('Project ' in x for x in record['lines'])
            assert b'OLD_DOCUMENT' not in receipt.read_bytes()
            # Manual exit; no mutation is issued on our behalf.
            offset=len(tty.data);send(tty,b'\x1b',log);frame(tty,'Project result recorded; confirm current target',log,'aba-invalid-return',after=offset)
            offset=len(tty.data);send(tty,b'\x1b',log);normal(tty,pane,log,'aba-normal',after=offset)
            fence(tty,receipt,log,'aba-ready');assert pane_run(url,cookie,pane)==run
            leave(tty,start,attrs)


def disconnect(soda,cli,root,log):
    """Cut the real management socket with a dirty draft, then reconnect."""
    state,env,program,old,_,_=setup_project(soda,cli,root,log)
    with fixture.server(state,env,root) as (_,url,token):
        cookie=login(url,token);pane,run=create_pane(url,cookie,root,program);[workspace]=snapshot(url,cookie)['workspaces']
        cli_env=env.copy();cli_env['SODA_SESSION']=cookie.split('=',1)[1];set_project(cli,cli_env,workspace['id'],old,url)
        with tapped_outer(soda,['--state-dir',str(state)],root/'viewer.pid',root,env,origin=url) as (tty,attrs):
            start,receipt=launch(tty,pane,root,log,True);tap=tty.git_tap
            offset=len(tty.data);send(tty,b'\x02w',log);frame(tty,'old-only.txt',log,'disconnect-list',after=offset)
            offset=len(tty.data);send(tty,b'\r',log);frame(tty,'OLD_DOCUMENT',log,'disconnect-read',after=offset)
            offset=len(tty.data);send(tty,b'e',log);frame(tty,'Ctrl+S',log,'disconnect-edit',after=offset)
            send(tty,b'\x1b[F',log);offset=len(tty.data);send(tty,b'-DRAFT',log);frame(tty,'OLD_DOCUMENT-DRAFT',log,'disconnect-dirty',after=offset)
            peer=displayed_on(tap,pane);before=len(tap.physical_commands)
            offset=len(tty.data);tap.connections[peer].shutdown(socket.SHUT_RDWR)
            fixture.until(lambda:peer in tap.closed_connections,timeout=5)
            normal(tty,pane,log,'disconnect-return',after=offset);fence(tty,receipt,log,'disconnect-ready')
            assert pane_run(url,cookie,pane)==run
            assert any(p!=peer and row.get('method')=='pane_ack' and row.get('params',{}).get('pane_id')==pane for p,row in tap.physical_commands[before:])
            offset=len(tty.data);send(tty,b'\x02w',log);frame(tty,'Local workspace',log,'disconnect-reopen',after=offset)
            offset=len(tty.data);send(tty,b'\x12',log);frame(tty,'unsaved',log,'disconnect-records',after=offset)
            offset=len(tty.data);send(tty,b'v',log);frame(tty,'OLD_DOCUMENT-DRAFT',log,'disconnect-old-draft',after=offset)
            offset=len(tty.data);send(tty,b'e',log);frame(tty,'Document is not editable',log,'disconnect-retired-edit',after=offset)
            before=len(tap.starts);send(tty,b'\x13',log);offset=len(tty.data);send(tty,b'\x12',log);frame(tty,'unsaved',log,'disconnect-save-refused',after=offset)
            assert not any(b'POST /api/v1/files/save ' in x for x in tap.starts[before:])
            assert (old/'old-only.txt').read_text()=='OLD_DOCUMENT\n' and b'-DRAFT' not in receipt.read_bytes()
            # Exit through the dirty-quit confirmation and verify original TTY settings.
            offset=len(tty.data);send(tty,b'\x02q',log);frame(tty,'Discard changes and quit?',log,'disconnect-quit-confirm',after=offset)
            send(tty,b'\x1b[C',log);send(tty,b'\r',log);tty.until(b'VIEWER_STATUS_0',offset)
            import termios
            assert termios.tcgetattr(tty.fd)==attrs
            (log/'result.json').write_text(json.dumps({'pane':pane,'run':run,'old_peer':peer,'draft_retained':True})+'\n')


def run_change(soda,cli,root,log):
    """Stop/start same pane while its read reply is held; stale read cannot appear."""
    state,env,program,old,_,_=setup_project(soda,cli,root,log)
    with fixture.server(state,env,root) as (_,url,token), ExitStack() as stack:
        cookie=login(url,token);pane,run=create_pane(url,cookie,root,program);[workspace]=snapshot(url,cookie)['workspaces']
        cli_env=env.copy();cli_env['SODA_SESSION']=cookie.split('=',1)[1];set_project(cli,cli_env,workspace['id'],old,url)
        control=setup_screen(stack,url,cookie)
        with tapped_outer(soda,['--state-dir',str(state)],root/'viewer.pid',root,env,origin=url) as (tty,attrs):
            start,receipt=launch(tty,pane,root,log,True)
            offset=len(tty.data);send(tty,b'\x02w',log);frame(tty,'old-only.txt',log,'run-list',after=offset)
            gate=tty.git_tap.hold_http_response('POST /api/v1/files/read ')
            send(tty,b'\r',log);assert gate.held.wait(6)
            offset=len(tty.data)
            call(url,f'/api/v1/panes/{pane}/stop',cookie=cookie,method='POST',connection=control.connection,run=run)
            call(url,f'/api/v1/panes/{pane}/start',cookie=cookie,method='POST')
            new=pane_run(url,cookie,pane);assert new!=run
            gate.release.set()
            screen=frame(tty,'Target changed',log,'run-invalid',after=offset)
            assert not any('OLD_DOCUMENT' in row or 'old-only.txt' in row for row in screen['lines'])
            assert b'OLD_DOCUMENT' not in receipt.read_bytes()
            offset=len(tty.data);send(tty,b'\x1b',log);frame(tty,'Ctrl+B Tab',log,'run-choose-current',after=offset)
            before=receipt.read_bytes();one_outer_read(tty,b'GHOST_UNSELECTED',root,log,'run-unselected-input')
            # The choice header may be drawn before finish_switch releases navigation.
            # Retry only a fresh single-pane selection chord; success is a painted
            # input header, then a real new-run ACK and receipt fence below.
            from smoke_terminal_viewer import screen
            import select
            deadline=time.monotonic()+8;attempts=0
            while True:
                assert time.monotonic()<deadline, 'current run never became selectable'
                attempts+=1;offset=len(tty.data);send(tty,b'\x02\t',log)
                end=min(deadline,time.monotonic()+.3)
                while time.monotonic()<end:
                    if select.select([tty.fd],[],[],min(.05,max(0,end-time.monotonic())))[0]:tty.receive(.1,b'new run selection')
                    shown=screen(tty.data,(132,43))
                    if len(tty.data)>offset and 'input '+pane[:8] in shown['lines'][0]:break
                if 'input '+pane[:8] in shown['lines'][0]:
                    (log/'run-normal.screen.json').write_text(json.dumps(shown)+'\n');break
            (log/'run-selection-attempts.json').write_text(json.dumps({'attempts':attempts})+'\n')
            fixture.until(lambda:any(row.get('method')=='pane_ack' and row.get('params',{}).get('run_id')==new for row in tty.git_tap.commands),timeout=5)
            from smoke_terminal_tab_management import receipt_for
            new_receipt=receipt_for(tty,root,log,'run-new-child');assert new_receipt!=receipt
            fence(tty,new_receipt,log,'run-ready');assert pane_run(url,cookie,pane)==new
            assert receipt.read_bytes()==before and b'GHOST_UNSELECTED' not in new_receipt.read_bytes()
            leave(tty,start,attrs)
            (log/'result.json').write_text(json.dumps({'pane':pane,'old_run':run,'new_run':new})+'\n')



def case_editor(soda,cli,root,log):
    """Actual narrow/wide rendering, line navigation and split Unicode paste."""
    from smoke_terminal_viewer import resize,screen
    import select
    state,env,program=setup(root,log,True)
    project=root/'project';project.mkdir();sample=project/'sample.txt'
    original=('A\t日本語'+'x'*160+'\r\n'+''.join(f'line {n} 日本語\n' for n in range(80))).encode()
    sample.write_bytes(original);fixture.binary=soda
    def sized(tty,dims,text,name,after):
        deadline=time.monotonic()+12
        while True:
            value=screen(tty.data,dims)
            if len(tty.data)>after and text in '\n'.join(value['lines']):
                assert 0<=value['cursor'][0]<dims[0] and 2<=value['cursor'][1]<dims[1]-2
                assert not value['cursorHidden']
                (log/(name+'.screen.json')).write_text(json.dumps(value,ensure_ascii=False)+'\n');return value
            remaining=deadline-time.monotonic();assert remaining>0,(name,value['lines'])
            if select.select([tty.fd],[],[],min(remaining,.1))[0]:tty.receive(remaining,text.encode())
    with fixture.server(state,env,root) as (_,url,token):
        cookie=login(url,token);pane,run=create_pane(url,cookie,root,program);[workspace]=snapshot(url,cookie)['workspaces']
        cli_env=env.copy();cli_env['SODA_SESSION']=cookie.split('=',1)[1]
        set_project(cli,cli_env,workspace['id'],project,url)
        with tapped_outer(soda,['--state-dir',str(state)],root/'viewer.pid',root,env,origin=url) as (tty,attrs):
            start,receipt=launch(tty,pane,root,log,True)
            offset=len(tty.data);send(tty,b'\x02w',log);frame(tty,'sample.txt',log,'editor-list',after=offset)
            offset=len(tty.data);send(tty,b'\r',log);frame(tty,'A',log,'editor-read',after=offset)
            offset=len(tty.data);send(tty,b'e',log);frame(tty,'Ctrl+S',log,'editor-open',after=offset)
            send(tty,b'\x1b[200~\xe6',log)
            offset=len(tty.data);send(tty,b'\x97\xa5\x1b[201~',log);frame(tty,'日A',log,'editor-split-paste',after=offset)
            offset=len(tty.data);resize(tty.fd,40,8);sized(tty,(40,8),'Ctrl+S','editor-narrow',offset)
            offset=len(tty.data);send(tty,b'\x1b[F',log);sized(tty,(40,8),'Ctrl+S','editor-horizontal',offset)
            offset=len(tty.data);send(tty,b'\x1b[6~',log);sized(tty,(40,8),'Ctrl+S','editor-page',offset)
            offset=len(tty.data);resize(tty.fd,132,43);frame(tty,'Ctrl+S',log,'editor-wide',after=offset)
            send(tty,b'\x13',log);fixture.until(lambda:sample.read_bytes()=='日'.encode()+original,timeout=10)
            offset=len(tty.data);send(tty,b'\x12',log);frame(tty,'Save ',log,'editor-record',after=offset)
            offset=len(tty.data);send(tty,b'r',log);frame(tty,'Saved',log,'editor-saved',after=offset)
            for index in range(4):
                offset=len(tty.data);send(tty,b'\x1b',log)
                if index==3:normal(tty,pane,log,'editor-normal',after=offset)
                else:frame(tty,'Local workspace',log,'editor-close-'+str(index),after=offset)
            fence(tty,receipt,log,'editor-ready');assert b'\xe6\x97\xa5' not in receipt.read_bytes()
            assert pane_run(url,cookie,pane)==run
            leave(tty,start,attrs)

def main():
    if len(sys.argv)<4:
        raise SystemExit(__doc__)
    soda,cli,output=map(lambda s:Path(s).resolve(),sys.argv[1:4])
    assert soda.is_file() and cli.is_file() and not output.exists()
    selected=sys.argv[4:] or ['basic','project','cli-workspace','cli-files','edges','owner','aba','disconnect','run','editor']
    allowed={'basic','project','cli-workspace','cli-files','edges','owner','aba','disconnect','run','editor'}
    assert set(selected)<=allowed, selected
    output.mkdir(); root=Path(tempfile.mkdtemp(prefix='soda-owned-local-workspace-'))
    if 'basic' in selected:
        for explicit in (True,False):case_basic(str(soda),str(cli),root/('basic-'+str(explicit)),output/('basic-'+str(explicit)),explicit)
    if 'project' in selected:case_project(str(soda),output/'project')
    if 'cli-workspace' in selected:case_cli_workspace(soda,cli,output/'cli-workspace')
    if 'cli-files' in selected:case_cli_files(soda,cli,output/'cli-files')
    if 'edges' in selected:case_edges(str(soda),str(cli),root/'edges',output/'edges')
    if 'owner' in selected:case_owner(str(soda),str(cli),root/'owner',output/'owner')
    for name in ('aba','disconnect','run'):
        if name in selected: {'aba':aba,'disconnect':disconnect,'run':run_change}[name](str(soda),str(cli),root/name,output/name)
    if 'editor' in selected:case_editor(str(soda),str(cli),root/'editor',output/'editor')
    print('Selected local workspace cases completed:', ', '.join(selected))

if __name__ == '__main__':main()
