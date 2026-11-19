from pathlib import Path
import contextlib, json, os, signal, struct, subprocess, sys, tempfile, uuid
import http.client as http_client
from native_bridge_fixture import Bridge, enc, exact
binary=str(Path(sys.argv[1]).resolve(strict=True))
def line(stream):
    data=bytearray()
    for _ in range(4096):
        char=exact(stream,1);data.extend(char)
        if char==b'\n':return bytes(data)
    raise AssertionError('line limit')
@contextlib.contextmanager
def child(args,environment,cwd):
    p=subprocess.Popen([binary,*args],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,bufsize=0,env=environment,cwd=cwd)
    try:yield p
    finally:
        if p.poll() is None:
            p.terminate()
            try:p.wait(timeout=15)
            except subprocess.TimeoutExpired:p.kill()
        p.wait(timeout=10)
        for stream in (p.stdin,p.stdout,p.stderr):
            if stream and not stream.closed:stream.close()
def http(url,method,path,value=None,cookie=None):
    from urllib.parse import urlsplit
    target=urlsplit(url);connection=http_client.HTTPConnection(target.hostname,target.port,timeout=6)
    body=json.dumps(value).encode() if value is not None else None
    headers={'Content-Type':'application/json'} if value is not None else {}
    if cookie:headers['Cookie']=cookie
    try:
        connection.request(method,path,body,headers);response=connection.getresponse();raw=response.read(4*1024*1024+1)
        return response.status,dict(response.getheaders()),json.loads(raw)
    finally:connection.close()
# Avoid exposing fixture credentials, raw controls, paths or process stderr in evidence.
with tempfile.TemporaryDirectory(prefix='soda-bridge-process-') as temporary:
    root=Path(temporary);os.chmod(root,0o700)
    env={'HOME':str(root),'TMPDIR':str(root),'PATH':'/usr/bin:/bin','LANG':'C.UTF-8'}
    state=root/('状態 '+ 'あ'*40+' $(inert)')
    with child(['serve','--state-dir',str(state)],env,root) as server:
        ready=json.loads(line(server.stdout));assert ready['event']=='ready'
        initial=json.loads(line(server.stderr));assert initial['event']=='token_created';token=initial['token'];del initial
        status,headers,_=http(ready['url'],'POST','/api/v1/login',{'token':token});assert status==200
        cookie=headers['set-cookie'].split(';')[0]
        status,_,created=http(ready['url'],'POST','/api/v1/workspaces',{'cwd':str(root),'shell':'/bin/cat'},cookie);assert status==201
        pane=created['pane_id'];workspace=created['workspace_id']
        status,_,before=http(ready['url'],'GET',f'/api/v1/panes/{pane}/status',cookie=cookie);assert status==200;run=before['run_id'];assert run
        with child(['bridge'],env,root) as cli:
            bridge=Bridge(cli,state);instance=bridge.hello['server_instance_id'];realm=bridge.realm()
            if len(list(Path(f'/proc/{cli.pid}/task').iterdir())) > 2:
                print('current-thread-runtime ... FAILED',flush=True);raise AssertionError('current-thread-runtime')
            response=bridge.http(realm['realm_id'],'/api/v1/state')
            assert response.startswith(b'HTTP/1.1 200') and workspace.encode() in response and b'set-cookie' not in response.lower()
            response=bridge.http(realm['realm_id'],'/api/v1/pane-invocation')
            assert response.startswith(b'HTTP/1.1 404'), 'terminal-client bridge admitted local pane invocation'
            report_scope={'workspace_id':workspace,'pane_id':pane,'run_id':run}
            for path in ('reported','report','subagents'):
                response=bridge.http(realm['realm_id'],f'/api/v1/agents/{path}','POST',report_scope)
                assert response.startswith(b'HTTP/1.1 404'), 'bridge admitted a local agent report route'
            response=bridge.http(realm['realm_id'],'/api/v1/agents/usage','POST',report_scope)
            assert response.startswith(b'HTTP/1.1 404'), 'bridge admitted a local agent usage route'
            response=bridge.http(realm['realm_id'],'/api/v1/work/binding','POST',dict(report_scope,action='read'))
            assert response.startswith(b'HTTP/1.1 404'), 'bridge admitted a local work binding route'
            response=bridge.http(realm['realm_id'],'/api/v1/work/memory','POST',dict(report_scope,action='list'))
            assert response.startswith(b'HTTP/1.1 404'), 'bridge admitted a local work memory route'
            response=bridge.http(realm['realm_id'],'/api/v1/files/git-history','POST',{'workspace_id':workspace})
            assert response.startswith(b'HTTP/1.1 404'), 'bridge admitted a local Git history route'
            response=bridge.http(realm['realm_id'],'/api/v1/files/git-commit-diff','POST',
                                 {'workspace_id':workspace,'commit_id':'0'*40,'path':None})
            assert response.startswith(b'HTTP/1.1 404'), 'bridge admitted a local Git commit diff route'
            response=bridge.http(realm['realm_id'],'/api/v1/files/git-status','POST',{'workspace_id':workspace})
            assert response.startswith(b'HTTP/1.1 404'), 'bridge admitted a local Git status route'
            response=bridge.http(realm['realm_id'],'/api/v1/files/git-worktree-diff','POST',
                                 {'workspace_id':workspace,'mode':'unstaged','path':None})
            assert response.startswith(b'HTTP/1.1 404'), 'bridge admitted a local Git working tree diff route'
            response=bridge.http(realm['realm_id'],'/api/v1/work/operator-request','POST',
                                 {'action':'list','workspace_id':workspace})
            assert response.startswith(b'HTTP/1.1 404'), 'bridge admitted a local operator request route'
            # Closing the link does not stop the actual B PTY.
            cli.stdin.close();assert cli.wait(timeout=8)==0;assert cli.stderr.read()==b''
        status,_,after=http(ready['url'],'GET',f'/api/v1/panes/{pane}/status',cookie=cookie);assert status==200 and after['run_id']==run
        with child(['bridge'],env,root) as cli:
            bridge=Bridge(cli,state);assert bridge.hello['server_instance_id']==instance
            # Keep this writer open. Remote EOF must still terminate soda bridge.
            server.send_signal(signal.SIGTERM);assert server.wait(timeout=15)==0
            assert cli.wait(timeout=8)==0 and not cli.stdin.closed;assert cli.stderr.read()==b''
        assert server.stderr.read()==b'' and not (state/'bridge.json').exists()
    with child(['serve','--state-dir',str(state)],env,root) as server:
        ready=json.loads(line(server.stdout))
        with child(['bridge'],env,root) as cli:
            bridge=Bridge(cli,state);assert bridge.hello['server_instance_id']!=instance
            request=uuid.uuid4();bridge.control(6,bridge.nonce,{'request_id':str(request),'realm_id':realm['realm_id'],'resume_token':realm['resume_token']})
            assert bridge.response(18,request)['code']=='unauthorized'
            cli.stdin.close();assert cli.wait(timeout=8)==0;assert cli.stderr.read()==b''
        status,_,snapshot=http(ready['url'],'GET','/api/v1/state',cookie=cookie);assert status==200
        assert snapshot['snapshot']['workspaces'][0]['id']==workspace and snapshot['snapshot']['workspaces'][0]['tabs'][0]['panes'][0]['id']==pane
        server.send_signal(signal.SIGTERM);assert server.wait(timeout=15)==0;assert server.stderr.read()==b''
        assert not (state/'bridge.json').exists()
    channel=uuid.uuid4()
    invalid={
      'empty':b'',
      'unknown-version':enc(1,channel,1,b'{"version":2,"state_dir":"/absent"}'),
      'truncated':enc(1,channel,1,b'{"version":1,"state_dir":"/absent"}')[:-1],
      'oversize-header':b'SDB1'+bytes([1,0,0,0])+struct.pack('>I',8193)+channel.bytes+struct.pack('>Q',1),
      'missing-native-server':enc(1,channel,1,json.dumps({'version':1,'state_dir':str(root/'absent')}).encode()),
    }
    for name,data in invalid.items():
        result=subprocess.run([binary,'bridge'],input=data,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env=env,cwd=root,timeout=8)
        assert result.returncode==1 and not result.stdout and result.stderr==b'{"error":{"code":"bridge_unavailable"}}\n',name
    assert not (root/'absent').exists()
    for args in [['bridge','--state-dir',str(root/'DO_NOT_ECHO')],['bridge','extra']]:
        result=subprocess.run([binary,*args],input=b'',stdout=subprocess.PIPE,stderr=subprocess.PIPE,env=env,cwd=root,timeout=8)
        assert result.returncode==2 and not result.stdout and b'DO_NOT_ECHO' not in result.stderr
    print(json.dumps({'scope':'actual native server/stdio CLI/Unix kernel peer/current auth/HTTP/PTY','server_processes':2,'positive_bridge_processes':3,'rejection_processes':7,'binary_stdout_only':True,'private_home_cwd_path':True,'long_unicode_inert_state_path':True,'remote_eof_with_stdin_open':True,'bridge_at_most_two_threads':True,'bridge_disconnect_preserves_pty_run':True,'restart_preserves_entity_uuids':True,'new_boot_rejects_old_realm':True,'terminal_client_pane_invocation_denied':True,'terminal_client_agent_report_routes_denied':True,'terminal_client_subagent_reports_denied':True,'terminal_client_work_binding_denied':True,'terminal_client_work_memory_denied':True,'terminal_client_git_history_denied':True,'terminal_client_git_commit_diff_denied':True,'terminal_client_git_status_denied':True,'terminal_client_git_worktree_diff_denied':True,'terminal_client_agent_usage_denied':True,'terminal_client_operator_requests_denied':True}))
