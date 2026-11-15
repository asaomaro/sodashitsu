#!/usr/bin/env python3
"""Current TLS binaries against an owned CA, files, processes and loopback ports."""
from pathlib import Path
import base64,json,os,selectors,socket,ssl,subprocess,sys,tempfile,time,urllib.request,urllib.parse
assert len(sys.argv)==3,'expected soda and sodactl binaries'
soda,ctl=(str(Path(p).resolve()) for p in sys.argv[1:]);processes=[]
env={k:v for k,v in os.environ.items() if k not in ('SODA_TOKEN','SODA_SESSION')}
def openssl(root,args):
 result=subprocess.run(['openssl',*args],cwd=root,capture_output=True,timeout=10)
 assert result.returncode==0,'isolated certificate fixture failed'
def line(stream):
 with selectors.DefaultSelector() as selector:
  selector.register(stream,selectors.EVENT_READ)
  assert selector.select(8),'TLS server ready timeout'
  value=stream.readline();assert value,'TLS server exited before ready'
 return json.loads(value)
def start(root,state):
 args=[soda,'serve','--state-dir',str(state),'--listen','0.0.0.0:0','--tls-cert',str(root/'server.pem'),'--tls-key',str(root/'server.key'),'--tls-host','localhost','--tls-host','127.0.0.1']
 process=subprocess.Popen(args,env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True);processes.append(process)
 ready=line(process.stdout);assert ready['event']=='ready' and ready['api_version']==1
 endpoint=urllib.parse.urlsplit(ready['url']);assert endpoint.scheme=='https' and endpoint.hostname=='localhost' and endpoint.port
 return process,ready['url'],args
def cli(action,url,ca=None,token=None,session=None,expected=0):
 with socket.socket() as proxy:
  proxy.bind(('127.0.0.1',0));blocked='http://127.0.0.1:'+str(proxy.getsockname()[1])
  child=dict(env,NO_PROXY='',no_proxy='')
  for name in ('HTTP_PROXY','http_proxy','HTTPS_PROXY','https_proxy','ALL_PROXY','all_proxy'):child[name]=blocked
  if token is not None:child['SODA_TOKEN']=token
  if session is not None:child['SODA_SESSION']=session
  args=[ctl,action,'--url',url]+(['--ca-file',str(ca)] if ca is not None else [])
  result=subprocess.run(args,env=child,capture_output=True,text=True,timeout=12)
 assert result.returncode==expected,(action,result.returncode,result.stderr)
 if expected:assert not result.stdout
 assert 'PRIVATE_DO_NOT_ECHO_ME' not in result.stderr
 return result.stdout.strip()
def stop(process):
 process.terminate();_,error=process.communicate(timeout=12);assert process.returncode==0,(process.returncode,error)
try:
 with tempfile.TemporaryDirectory(prefix='soda-tls-process-') as temporary:
  root=Path(temporary);state=root/'state'
  for name in ('ca','wrong'):
   openssl(root,['req','-x509','-newkey','ec','-pkeyopt','ec_paramgen_curve:P-256','-nodes','-days','2','-subj','/CN=Isolated '+name,'-keyout',name+'.key','-out',name+'.pem'])
  openssl(root,['req','-new','-newkey','ec','-pkeyopt','ec_paramgen_curve:P-256','-nodes','-subj','/CN=localhost','-keyout','server.key','-out','server.csr'])
  (root/'extensions').write_text('subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n')
  openssl(root,['x509','-req','-in','server.csr','-CA','ca.pem','-CAkey','ca.key','-CAcreateserial','-days','2','-extfile','extensions','-out','server.pem'])
  ca=root/'ca.pem';process,url,args=start(root,state);token=line(process.stderr)['token']
  session=cli('login',url,ca,token=token)
  assert len(session)==43
  assert json.loads(cli('session',url,ca,session=session))=={'authenticated':True}
  snapshot=json.loads(cli('state',url,ca,session=session));assert snapshot['schema_version']==1
  cli('state',url,None,session=session,expected=1) # Owned CA is not an OS trust root.
  cli('state',url,root/'wrong.pem',session=session,expected=1)
  cli('state',url.replace('localhost','127.0.0.1'),ca,session=session,expected=1)
  (root/'bad.pem').write_text('PRIVATE_DO_NOT_ECHO_ME')
  cli('state',url,root/'bad.pem',session=session,expected=2)
  (root/'large.pem').write_bytes(b'A'*(256*1024+1))
  cli('state',url,root/'large.pem',session=session,expected=2)
  (root/'link.pem').symlink_to(ca)
  cli('state',url,root/'link.pem',session=session,expected=2)
  cli('state','http://127.0.0.1:9',ca,session=session,expected=2)
  context=ssl.create_default_context(cafile=str(ca));endpoint=urllib.parse.urlsplit(url)
  opener=urllib.request.build_opener(urllib.request.ProxyHandler({}),urllib.request.HTTPSHandler(context=context))
  request=urllib.request.Request(url+'/api/v1/login',data=json.dumps({'token':token}).encode(),headers={'Content-Type':'application/json'})
  with opener.open(request,timeout=3) as response:
   assert response.status==200 and '; Secure' in response.headers['Set-Cookie']
  # A verified WSS upgrade remains connected until the current session is revoked.
  with context.wrap_socket(socket.create_connection(('127.0.0.1',endpoint.port),timeout=3),server_hostname='localhost') as ws:
   key=base64.b64encode(os.urandom(16)).decode()
   ws.sendall((f'GET /api/v1/ws HTTP/1.1\r\nHost: {endpoint.netloc}\r\nOrigin: {url}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Protocol: soda.v1\r\nCookie: soda_rust_session={session}\r\n\r\n').encode())
   headers=b''
   while not headers.endswith(b'\r\n\r\n'):
    part=ws.recv(1);assert part;headers+=part;assert len(headers)<=16384
   assert headers.startswith(b'HTTP/1.1 101 ') and b'soda.v1' in headers
   assert json.loads(cli('logout',url,ca,session=session))=={'authenticated':False}
   closed=ws.recv(2);assert not closed or closed[0]&15==8
  cli('session',url,ca,session=session,expected=3)
  before=(state/'session.json').read_bytes();stop(process)
  process,url,args=start(root,state)
  # Normal restart keeps the current token, instead of importing or rotating credentials.
  session=cli('login',url,ca,token=token);assert before==(state/'session.json').read_bytes()
  def operation(method,path,payload=None,raw=None,expected=200):
   headers={'Cookie':'soda_rust_session='+session}
   if payload is not None:headers['Content-Type']='application/json';data=json.dumps(payload).encode()
   elif raw is not None:headers['Content-Type']='application/octet-stream';data=raw
   else:data=None
   request=urllib.request.Request(url+path,data=data,headers=headers,method=method)
   with opener.open(request,timeout=5) as response:
    assert response.status==expected
    return json.load(response)
  created=operation('POST','/api/v1/workspaces',{'cwd':str(root),'shell':'/bin/sh'},expected=201)
  pane=created['pane_id'];workspace=created['workspace_id']
  current=json.loads(cli('state',url,ca,session=session))
  assert current['snapshot']['workspaces'][0]['id']==workspace
  operation('POST','/api/v1/panes/'+pane+'/resize',{'cols':40,'rows':5,'pixel_width':360,'pixel_height':85})
  command=b"printf '%s%s\\n' TLS_ EXECUTED\n"
  accepted=operation('POST','/api/v1/panes/'+pane+'/input',raw=command,expected=202)
  assert accepted['accepted_bytes']==len(command)
  deadline=time.monotonic()+4
  while True:
   info=operation('GET','/api/v1/panes/'+pane)
   if any(row.strip()=='TLS_EXECUTED' for row in info['terminal']['screen']):break
   assert time.monotonic()<deadline,'native shell did not execute the split output marker'
   time.sleep(.01)
  assert info['terminal']['cols']==40 and info['terminal']['rows']==5
  stopped=operation('POST','/api/v1/panes/'+pane+'/stop')
  assert stopped['stopped'] and stopped['exit']['leader_reaped'] and stopped['exit']['io_drained']
  operation('POST','/api/v1/panes/'+pane+'/start')
  assert operation('GET','/api/v1/panes/'+pane)['status']=='running'
  operation('DELETE','/api/v1/workspaces/'+workspace)
  assert not json.loads(cli('state',url,ca,session=session))['snapshot']['workspaces']
  # Partial handshakes are interrupted during normal process shutdown.
  pending=[socket.create_connection(('127.0.0.1',urllib.parse.urlsplit(url).port),timeout=3) for _ in range(3)]
  try:stop(process)
  finally:
   for peer in pending:peer.close()
  before={name:(state/name).read_bytes() for name in ('auth.json','session.json')}
  (root/'server.key').write_text('PRIVATE_DO_NOT_ECHO_ME')
  failed=subprocess.run(args,env=env,capture_output=True,text=True,timeout=8)
  assert failed.returncode==2 and not failed.stdout and 'PRIVATE_DO_NOT_ECHO_ME' not in failed.stderr
  for name,data in before.items():assert (state/name).read_bytes()==data
 print('native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle')
finally:
 for process in processes:
  if process.poll() is None:process.kill();process.communicate(timeout=5)
