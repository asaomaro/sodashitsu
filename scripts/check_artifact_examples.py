#!/usr/bin/env python3
"""Actual SDK example stdio processes. This is not server/browser authorization proof."""
import json, os, selectors, subprocess, sys, tempfile, time, uuid
from pathlib import Path
commands=[[str(Path(sys.argv[1]).resolve(strict=True))],[str(Path(sys.argv[2]).resolve(strict=True)),str(Path(sys.argv[3]).resolve(strict=True))]]
uid=lambda:str(uuid.uuid4())
for command in commands:
    run,pane,instance,view,workspace,tab,registration=[uid() for _ in range(7)]
    key='user:sdk-artifact'
    with tempfile.TemporaryDirectory(prefix='soda-artifact-example-') as directory:
        root=Path(directory);project=root/'project';project.mkdir(mode=0o700);report=project/'report.html';report.write_text('<h1>actual artifact</h1>')
        env={k:os.environ[k] for k in ('PATH','LANG','LC_ALL','TZ') if k in os.environ};env.update(HOME=directory,SODA_EXTENSION_ID='sdk-artifact',SODA_EXTENSION_RUN_ID=run)
        process=subprocess.Popen(command,cwd=directory,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        buffer=bytearray();seen=set()
        def send(value):process.stdin.write((json.dumps(value)+'\n').encode());process.stdin.flush()
        def read():
            end=time.monotonic()+10
            with selectors.DefaultSelector() as selector:
                selector.register(process.stdout,selectors.EVENT_READ)
                while b'\n' not in buffer:
                    left=end-time.monotonic();assert left>0 and selector.select(left),'example timeout'
                    chunk=os.read(process.stdout.fileno(),8192);assert chunk,'early EOF';buffer.extend(chunk);assert len(buffer)<65536
            line,_,tail=buffer.partition(b'\n');buffer[:]=tail;v=json.loads(line)
            assert str(uuid.UUID(v['id']))==v['id'] and v['id'] not in seen;seen.add(v['id']);return v
        def reply(v,result):send(dict(type='ext.result',id=v['id'],ok=True,result=result))
        def panes(main=True):return [dict(id=pane,workspaceId=workspace,tabId=tab,label=None,project_dir=str(project),content=dict(kind='app',binding=dict(id=instance,extension_key=key)) if main else dict(kind='terminal',cwd=str(project),shell='/bin/sh'),views=[] if main else [dict(id=view,extension_key=key,view_id='artifact',target='pane',pane_id=pane,placement='right')])]
        current={};name='sdk-artifact';nonce='b'*32
        def display():
            v=read();assert v['method']=='display.set';params=v['params'];assert params['name']==name and params['format']=='script-html' and params['kind']=='panel';assert '成果物を開く' in params['content'] and '成果物を閉じる' in params['content']
            current.update(id=uid(),version=uid());reply(v,{'display':current.copy()})
        def action(kind,epoch,version=None):send(dict(type='display.action',paneId=pane,displayId=current['id'],version=version or current['version'],operationId=uid(),name=name,action=kind,data=dict(nonce=nonce,epoch=str(epoch)),at='2026-11-17T00:00:00Z'))
        def opening(epoch,success=True):
            v=read();assert v['method']=='artifact.open';params=v['params'];assert params['pane_id']==pane and params['instance_id']==(instance if name=='sdk-artifact' else view) and params['path']=='report.html' and params['kind']=='html'
            stat=report.stat();seconds,nanos=divmod(stat.st_mtime_ns,1000000000)
            assert params['stamp']==dict(size=str(stat.st_size),device=str(stat.st_dev),inode=str(stat.st_ino),modified_seconds=str(seconds),modified_nanos=nanos)
            if success:reply(v,dict(token='a'*64,path='/display-artifacts/'+'a'*64,expires_in_ms=900000))
            else:send(dict(type='ext.result',id=v['id'],ok=False,error=dict(code='changed',message='private path must not be logged')))
            v=read();assert v['method']=='display.send';assert v['params']['data']==dict(nonce=nonce,epoch=str(epoch),status='opened',path='/display-artifacts/'+'a'*64) if success else v['params']['data']==dict(nonce=nonce,epoch=str(epoch),status='error')
            reply(v,dict(queued=0)) # Handoff, never author execution evidence.
        try:
            send(dict(type='ext.hello',v=1,runId=run,extension=dict(id='sdk-artifact',scope='user'),allow=['script-html'],onUnresponsive='pass',methods=['ext.features','ext.panes','app.register','app.result','display.set','display.send','artifact.open','artifact.close'],events=['ext.hello','ext.result','ext.error','ext.dropped','ext.panes','display.action','display.closed','app.call'],display=dict(features=[],scriptEnabled=True,limits={}),limits=dict(lineBytes=4194304,requestsPerSec=50,inputBytesPerSec=2097152,outQueueLines=512,displays=16,displayBytes=8388608)))
            v=read();assert v['method']=='app.register';reply(v,dict(key=key,version=registration,changed=True))
            v=read();assert v['method']=='ext.panes';reply(v,panes());display()
            action('open',1);opening(1)
            action('close',2);v=read();assert v['method']=='artifact.close' and v['params']==dict(token='a'*64);reply(v,{})
            action('open',3,uid());action('open',4);opening(4,False)
            name=view.replace('-','');send(dict(type='ext.panes',panes=panes(False)));display()
            action('open',5);opening(5)
            send(dict(type='display.closed',paneId=pane,displayId=current['id'],version=current['version'],name=name,reason='closed',at='2026-11-17T00:00:00Z'))
            v=read();assert v['method']=='artifact.close';reply(v,{})
            process.stdin.close();assert process.wait(timeout=5)==0;assert not buffer and process.stdout.read()==b'' and process.stderr.read()==b''
            print(('Rust' if len(command)==1 else 'Node')+' artifact example: actual stdio; exact filesystem stamp; current main/view; known close; stale display version rejected; failed open status; clean EOF: pass')
        finally:
            if process.poll() is None:process.kill();process.wait(timeout=3)
            for stream in (process.stdin,process.stdout,process.stderr):stream.close()
