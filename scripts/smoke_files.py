#!/usr/bin/env python3
"""Current native binaries, actual WS project setup, isolated files and sessions."""
from pathlib import Path
from native_ws import WebSocket
import json,os,selectors,subprocess,sys,tempfile,time,urllib.request,urllib.error,uuid
assert len(sys.argv)==2,'expected an absolute soda binary'
binary=Path(sys.argv[1]).resolve();processes=[]
def line(stream):
 with selectors.DefaultSelector() as selector:
  selector.register(stream,selectors.EVENT_READ)
  assert selector.select(10),'owned files server ready timeout'
  value=stream.readline();assert value,'owned files server exited before ready'
 return json.loads(value)
def start(state,env):
 p=subprocess.Popen([str(binary),'serve','--state-dir',str(state),'--listen','127.0.0.1:0'],cwd=env['HOME'],env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True);processes.append(p)
 ready=line(p.stdout);assert ready['event']=='ready' and ready['api_version']==1
 return p,ready['url']
def stop(p):
 p.terminate();p.communicate(timeout=12);assert p.returncode==0,'owned files server shutdown failed'
try:
 with tempfile.TemporaryDirectory(prefix='soda-files-process-') as temporary:
  root=Path(temporary);project=root/'project';project.mkdir();file=project/'sample.txt';file.write_bytes('first\n日本語\n'.encode())
  home=root/'home';home.mkdir();env={'PATH':os.defpath,'HOME':str(home),'XDG_CONFIG_HOME':str(root/'config'),'XDG_DATA_HOME':str(root/'data'),'XDG_CACHE_HOME':str(root/'cache'),'LANG':'C.UTF-8'}
  shell=root/'owned-shell';shell.write_text('#!/bin/sh\nexec /bin/cat\n');shell.chmod(0o700)
  p,url=start(root/'state',env);issued=line(p.stderr);assert issued['event']=='token_created';token=issued['token'];cookie=None
  opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
  def request(path,payload=None,expected=200,grant=None,cookie_override=None):
   headers={};current=cookie if cookie_override is None else cookie_override
   if current:headers['Cookie']=current
   if grant:headers['Soda-Connection-Id']=grant
   data=None
   if payload is not None:headers['Content-Type']='application/json';data=json.dumps(payload,ensure_ascii=False,separators=(',',':')).encode()
   req=urllib.request.Request(url+path,data=data,headers=headers,method='POST' if payload is not None else 'GET')
   try:response=opener.open(req,timeout=6)
   except urllib.error.HTTPError as failure:response=failure
   with response:
    assert response.status==expected,'unexpected native files HTTP status'
    raw=response.read(4*1024*1024+16385);assert len(raw)<=4*1024*1024+16384
    value=json.loads(raw)
    return value,response.headers
  _,headers=request('/api/v1/login',{'token':token});cookie=headers['Set-Cookie'].split(';',1)[0];session=cookie.split('=',1)[1]
  created,_=request('/api/v1/workspaces',{'cwd':str(project),'shell':str(shell)},expected=201);workspace=created['workspace_id']
  live=WebSocket(url,session)
  def project_change(value):
   catalog,_=request('/api/v1/apps/catalog',{'workspace_id':workspace},grant=live.connection)
   operation=str(uuid.uuid4());accepted,_=request('/api/v1/apps/change',{'operation_id':operation,'expected_revision':catalog['source_revision'],'change':{'kind':'set_project','workspace_id':workspace,'project_dir':value}},expected=202,grant=live.connection)
   assert accepted['operation_id']==operation
   deadline=time.monotonic()+4
   while True:
    result,_=request('/api/v1/apps/operation',{'operation_id':operation},grant=live.connection)
    if result['status'] in ('succeeded','rejected','uncertain'):break
    assert time.monotonic()<deadline,'owned project setup did not settle';time.sleep(.01)
   assert result['status']=='succeeded' and result['effect']=='applied','actual project setting failed'
  project_change(str(project))
  def files(method,value,expected=200):return request('/api/v1/files/'+method,value,expected)[0]
  scope=files('scope',{'workspace_id':workspace});scope_id=scope['scope_id'];assert files('scope',{'workspace_id':workspace})==scope
  listed=files('list',{'scope_id':scope_id,'path':''});assert listed=={'path':'','entries':[{'name':'sample.txt','kind':'file'}],'limited':False,'skipped':0}
  found=files('search',{'scope_id':scope_id,'path':'','query':'日本語','mode':'text','case_sensitive':True});assert found['matches']==[{'path':'sample.txt','line':2,'snippet':'日本語'}]
  document=files('read',{'scope_id':scope_id,'path':'sample.txt'});assert document['text']=='first\n日本語\n' and document['writable']
  document_id=document['document_id'];accepted=files('save',{'document_id':document_id,'text':'saved\r\n'});assert accepted['state']=='queued'
  def terminal(document):
   deadline=time.monotonic()+4
   while True:
    result=files('status',{'document_id':document})
    if result['state'] in ('saved','failed','cancelled','unknown'):return result
    assert time.monotonic()<deadline,'owned save did not settle';time.sleep(.01)
  saved=terminal(document_id);assert saved['state']=='saved' and saved['effect']=='replaced' and not saved['cleanup_incomplete'];assert file.read_bytes()==b'saved\r\n'
  file.write_bytes(b'external edit');assert files('save',{'document_id':document_id,'text':'must not replay'})==saved;assert file.read_bytes()==b'external edit'
  draft=files('read',{'scope_id':scope_id,'path':'sample.txt'});file.write_bytes(b'another writer');files('save',{'document_id':draft['document_id'],'text':'stale draft'});conflict=terminal(draft['document_id']);assert conflict['state']=='failed' and conflict['error']=='file_changed' and conflict['effect']=='none';assert file.read_bytes()==b'another writer'
  project_change(None);assert files('list',{'scope_id':scope_id,'path':''},409)=={'error':{'code':'file_stale'}};assert files('status',{'document_id':document_id})==saved
  project_change(str(project));new_scope=files('scope',{'workspace_id':workspace});assert new_scope['scope_id']!=scope_id
  remaining=files('read',{'scope_id':new_scope['scope_id'],'path':'sample.txt'});live.close();stop(p)
  p,url=start(root/'state',env)
  assert files('save',{'document_id':remaining['document_id'],'text':'restart must not recreate'},404)=={'error':{'code':'file_not_found'}};assert file.read_bytes()==b'another writer'
  restored,_=request('/api/v1/state');assert restored['snapshot']['workspaces'][0]['project_dir']==str(project)
  stop(p)
 print('native files process smoke passed: actual WS project setup, session, list/search/read/save/status, once-only receipt, conflict, project loss/ABA, normal restart, no replay and joined shutdown')
finally:
 for p in processes:
  if p.poll() is None:p.kill();p.communicate(timeout=5)
