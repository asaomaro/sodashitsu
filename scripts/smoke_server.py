#!/usr/bin/env python3
"""Native binaries over isolated state/port; no existing server or credentials."""
from pathlib import Path
import os,json,subprocess,tempfile,selectors,urllib.request,urllib.parse,sys,socket,secrets,base64,hashlib,struct
assert len(sys.argv)==3,'expected soda and sodactl binaries'
server_bin=Path(sys.argv[1]).resolve();client_bin=Path(sys.argv[2]).resolve();processes=[]
base_env={k:v for k,v in os.environ.items() if k not in ('SODA_TOKEN','SODA_SESSION')}
def ready(state):
 p=subprocess.Popen([str(server_bin),'serve','--state-dir',str(state),'--listen','127.0.0.1:0'],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=base_env)
 processes.append(p)
 with selectors.DefaultSelector() as selector:
  selector.register(p.stdout,selectors.EVENT_READ)
  assert selector.select(8),'ready timeout'
  line=p.stdout.readline();assert line,'server exited before ready'
 record=json.loads(line);assert record['event']=='ready' and record['api_version']==1
 endpoint=urllib.parse.urlsplit(record['url']);assert endpoint.scheme=='http' and endpoint.hostname=='127.0.0.1' and endpoint.port and not endpoint.username and not endpoint.password and not endpoint.query and not endpoint.fragment
 return p,record['url']
def cli(action,url,token=None,session=None,expected=0):
 with socket.socket() as refused_proxy:
  refused_proxy.bind(('127.0.0.1',0))
  proxy='http://127.0.0.1:'+str(refused_proxy.getsockname()[1])
  env=dict(base_env,NO_PROXY='',no_proxy='')
  for name in ('HTTP_PROXY','http_proxy','HTTPS_PROXY','https_proxy','ALL_PROXY','all_proxy'):env[name]=proxy
  if token is not None:env['SODA_TOKEN']=token
  if session is not None:env['SODA_SESSION']=session
  p=subprocess.run([str(client_bin),action,'--url',url],capture_output=True,text=True,timeout=12,env=env)
 assert p.returncode==expected,(action,p.returncode,p.stderr)
 return p.stdout.strip()
def stop(p):
 p.terminate();out,err=p.communicate(timeout=12);assert p.returncode==0,(p.returncode,err);return out,err
class WebSocket:
 def __init__(self,url,session):
  endpoint=urllib.parse.urlsplit(url);self.socket=socket.create_connection((endpoint.hostname,endpoint.port),timeout=3)
  key=base64.b64encode(secrets.token_bytes(16)).decode();authority=endpoint.netloc
  request=(f'GET /api/v1/ws HTTP/1.1\r\nHost: {authority}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: soda.v1\r\nOrigin: {url}\r\nCookie: soda_rust_session={session}\r\n\r\n')
  self.socket.sendall(request.encode());headers=b''
  while not headers.endswith(b'\r\n\r\n'):
   assert len(headers)<16384;headers+=self.exact(1)
  lines=headers.decode().split('\r\n');assert lines[0].startswith('HTTP/1.1 101 ')
  fields={k.lower():v.strip() for k,v in (line.split(':',1) for line in lines[1:] if ':' in line)}
  expected=base64.b64encode(hashlib.sha1((key+'258EAFA5-E914-47DA-95CA-C5AB0DC85B11').encode()).digest()).decode()
  assert fields['sec-websocket-accept']==expected and fields['sec-websocket-protocol']=='soda.v1'
 def exact(self,count):
  result=b''
  while len(result)<count:
   part=self.socket.recv(count-len(result));assert part,'unexpected websocket EOF';result+=part
  return result
 def send(self,opcode,payload):
  assert len(payload)<126;mask=secrets.token_bytes(4)
  self.socket.sendall(bytes([0x80|opcode,0x80|len(payload)])+mask+bytes(b^mask[i%4] for i,b in enumerate(payload)))
 def frame(self):
  header=self.exact(2);assert header[0]&0x80 and not header[1]&0x80
  length=header[1]&127
  if length==126:length=struct.unpack('!H',self.exact(2))[0]
  elif length==127:length=struct.unpack('!Q',self.exact(8))[0]
  assert length<=4*1024*1024+8192
  return header[0]&15,self.exact(length)
 def state(self):
  self.send(1,json.dumps({'id':1,'method':'state_read'}).encode());opcode,data=self.frame();assert opcode==1
  reply=json.loads(data);assert reply['id']==1;return reply['result']
 def closed(self):
  try:
   opcode,data=self.frame();assert opcode==8
   try:self.send(8,data)
   except OSError:pass
  finally:self.socket.close()

try:
 with tempfile.TemporaryDirectory(prefix='soda-native-cli-') as directory:
  state=Path(directory)/'state';p,url=ready(state)
  with selectors.DefaultSelector() as selector:
   selector.register(p.stderr,selectors.EVENT_READ);assert selector.select(3),'initial credential output timeout'
   issued=json.loads(p.stderr.readline())
  assert issued['event']=='token_created';token=issued['token'];assert len(token)==43
  session=cli('login',url,token=token);assert len(session)==43
  initial=json.loads(cli('state',url,session=session));assert initial['schema_version']==1
  assert json.loads(cli('session',url,session=session))=={'authenticated':True}
  ws=WebSocket(url,session);assert ws.state()==initial
  duplicate=subprocess.run([str(server_bin),'serve','--state-dir',str(state)],capture_output=True,text=True,timeout=5,env=base_env);assert duplicate.returncode==4 and not duplicate.stdout
  denied=subprocess.run([str(server_bin),'token','reset','--state-dir',str(state)],capture_output=True,text=True,timeout=5,env=base_env);assert denied.returncode==4
  stop(p);ws.closed()
  p,url=ready(state);assert json.loads(cli('state',url,session=session))==initial
  ws=WebSocket(url,session);assert ws.state()==initial
  assert json.loads(cli('logout',url,session=session))=={'authenticated':False};ws.closed()
  cli('state',url,session=session,expected=3)
  _,err=stop(p);assert not err,'restart regenerated credential'
  reset=subprocess.run([str(server_bin),'token','reset','--state-dir',str(state)],capture_output=True,text=True,timeout=8,env=base_env);assert reset.returncode==0;new=reset.stdout.strip();assert len(new)==43 and new!=token
  p,url=ready(state);cli('login',url,token=token,expected=3);new_session=cli('login',url,token=new)
  assert json.loads(cli('state',url,session=new_session))==initial
  p.kill();p.communicate(timeout=5)
  p,url=ready(state);assert json.loads(cli('state',url,session=new_session))==initial
  stop(p)
  invalid=Path(directory)/'invalid';invalid.mkdir(mode=0o700);path=invalid/'auth.json';data=b'{"schema_version":999,"preserve":true}';path.write_bytes(data);path.chmod(0o600)
  bad=subprocess.run([str(server_bin),'serve','--state-dir',str(invalid)],capture_output=True,text=True,timeout=5,env=base_env);assert bad.returncode==1 and not bad.stdout and path.read_bytes()==data
  no_lan=subprocess.run([str(server_bin),'serve','--state-dir',str(Path(directory)/'unused'),'--listen','0.0.0.0:0'],capture_output=True,text=True,timeout=5,env=base_env);assert no_lan.returncode==2 and not (Path(directory)/'unused').exists()
  print('native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass')
finally:
 for p in processes:
  if p.poll() is None:p.kill();p.communicate(timeout=5)
