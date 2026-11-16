#!/usr/bin/env python3
"""Current Rust/Node app example over literal private stdio, not server integration."""
import json, os, selectors, subprocess, sys, tempfile, time, uuid
from pathlib import Path
command = [str(Path(sys.argv[1]).resolve(strict=True)), *sys.argv[2:]]
uid = lambda: str(uuid.uuid4())
run, version, workspace, tab, pane, other, main, view, band = [uid() for _ in range(9)]
key = 'user:sdk-app'
hello = {'type':'ext.hello','v':1,'runId':run,'extension':{'id':'sdk-app','scope':'user'},'allow':[], 'onUnresponsive':'pass', 'methods':['ext.features','ext.panes','display.set','app.register','app.result'], 'events':['ext.hello','ext.result','ext.error','ext.dropped','ext.panes','display.action','display.closed','app.call'], 'display':{'features':[],'scriptEnabled':False,'limits':{}}, 'limits':{'lineBytes':4194304,'requestsPerSec':50,'inputBytesPerSec':2097152,'outQueueLines':512,'displays':16,'displayBytes':8388608}}
panes = [ {'id':pane,'workspaceId':workspace,'tabId':tab,'label':None,'project_dir':None,'content':{'kind':'app','binding':{'id':main,'extension_key':key}},'views':[{'id':view,'extension_key':key,'view_id':'details','target':'pane','pane_id':pane,'placement':'right'}]}, {'id':other,'workspaceId':workspace,'tabId':tab,'label':None,'project_dir':None,'content':{'kind':'terminal','cwd':'/tmp','shell':'/bin/sh'},'views':[{'id':band,'extension_key':key,'view_id':'progress','target':'tab','pane_id':other,'placement':'band-top'}]} ]
with tempfile.TemporaryDirectory(prefix='soda-app-sdk-') as private:
    env = {k:os.environ[k] for k in ('PATH','LANG','LC_ALL','TZ') if k in os.environ}
    env.update(HOME=private,SODA_EXTENSION_ID='sdk-app',SODA_EXTENSION_RUN_ID=run)
    p = subprocess.Popen(command,cwd=private,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    pending = bytearray(); seen=set(); faces={}
    def send(value):
        p.stdin.write((json.dumps(value,ensure_ascii=False)+'\n').encode());p.stdin.flush()
    def read():
        end=time.monotonic()+10
        with selectors.DefaultSelector() as selector:
            selector.register(p.stdout,selectors.EVENT_READ)
            while b'\n' not in pending:
                remaining=end-time.monotonic()
                assert remaining>0 and selector.select(remaining),'app SDK request timeout'
                chunk=os.read(p.stdout.fileno(),8192);assert chunk,'early SDK EOF'
                pending.extend(chunk);assert len(pending)<=4*1024*1024
        line,_,rest=pending.partition(b'\n');pending[:]=rest
        v=json.loads(line);assert set(v)=={'id','method','params'} or set(v)=={'id','method'}
        assert str(uuid.UUID(v['id']))==v['id'] and v['id'] not in seen
        seen.add(v['id']);return v
    def reply(v,result):send({'type':'ext.result','id':v['id'],'ok':True,'result':result})
    def refresh(count):
        updated=set()
        for _ in range(3):
            v=read();assert v['method']=='display.set';params=v['params'];name=params['name']
            assert name in ('sdk-app',view.replace('-',''),band.replace('-','')) and name not in updated
            updated.add(name)
            assert str(count) in params['content']
            assert params['kind']==('band' if name==band.replace('-','') else 'panel')
            assert params['format']==('text' if params['kind']=='band' else 'html')
            identity={'id':faces[name][1]['id'] if name in faces else uid(),'version':uid()};faces[name]=(params['paneId'],identity)
            reply(v,{'display':identity})
    def call(operation,params,instance=view,target_pane=pane,target_run=run):
        call_id=uid()
        send({'type':'app.call','call_id':call_id,'operation':operation,'params':params,'target':{'workspace_id':workspace,'tab_id':tab,'pane_id':target_pane,'instance_id':instance,'run_id':target_run,'registration_version':version,'extension_key':key}})
        return call_id
    try:
        send(hello)
        v=read();assert v['method']=='app.register'
        assert [op['name'] for op in v['params']['operations']]==['increment','echo']
        reply(v,{'key':key,'version':version,'changed':True})
        v=read();assert v['method']=='ext.panes';reply(v,panes)
        refresh(0)
        old=faces['sdk-app'][1].copy()
        send({'type':'display.action','paneId':pane,'displayId':old['id'],'version':old['version'],'operationId':uid(),'name':'sdk-app','action':'increment','at':'2026-11-17T00:00:00Z'})
        refresh(1)
        cid=call('increment',{'amount':4});refresh(5)
        v=read();assert v['method']=='app.result' and v['params']=={'call_id':cid,'ok':True,'result':{'count':5,'max':18446744073709551615}};reply(v,{'accepted':True})
        cid=call('echo',{'max':18446744073709551615},band,other);refresh(5)
        v=read();assert v['method']=='app.result' and v['params']=={'call_id':cid,'ok':True,'result':{'max':18446744073709551615}};reply(v,{'accepted':True})
        cid=call('increment',{'amount':-1})
        v=read();assert v['method']=='app.result' and v['params']['call_id']==cid and v['params']['ok'] is False and isinstance(v['params']['error'],str);reply(v,{'accepted':True})
        cid=call('increment',{'amount':100},target_run=uid())
        v=read();assert v['method']=='app.result' and v['params']['call_id']==cid and v['params']['ok'] is False;reply(v,{'accepted':True})
        # Late old face version must not increment. Echo provides the ordering barrier.
        send({'type':'display.action','paneId':pane,'displayId':old['id'],'version':old['version'],'operationId':uid(),'name':'sdk-app','action':'increment','at':'2026-11-17T00:00:00Z'})
        cid=call('echo',{});refresh(5)
        v=read();assert v['method']=='app.result' and v['params']['call_id']==cid;reply(v,{'accepted':True})
        send({'type':'ext.panes','panes':[]});p.stdin.close()
        assert p.wait(timeout=5)==0
        assert not pending and p.stdout.read()==b'' and p.stderr.read()==b''
        print('app SDK stdio contract: actual example process; register key/version; main and UUID panel/band; shared visible/semantic increment; exact u64 echo/result; invalid input; stale action; current panes removal and clean EOF: pass')
    finally:
        if p.poll() is None:p.kill();p.wait(timeout=3)
        for stream in (p.stdin,p.stdout,p.stderr):stream.close()
