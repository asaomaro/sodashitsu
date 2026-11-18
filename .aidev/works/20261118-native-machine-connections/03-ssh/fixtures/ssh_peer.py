# Private authenticated SSH contract peer; not a replacement for B acceptance.
import json,os,socket,struct,sys,threading,uuid
from pathlib import Path
import paramiko
root=Path(sys.argv[1]);mode=sys.argv[2];root.mkdir(mode=0o700,exist_ok=True)
os.chdir(root);os.environ.clear();os.environ.update(HOME=str(root),TMPDIR=str(root),PATH='/usr/bin:/bin',LANG='C.UTF-8')
host=paramiko.RSAKey.generate(2048);identity=paramiko.RSAKey.generate(2048)
key=root/'identity';identity.write_private_key_file(str(key));os.chmod(key,0o600)
listener=socket.socket();listener.bind(('127.0.0.1',0));listener.listen(1);listener.settimeout(15);port=listener.getsockname()[1]
known=root/'known_hosts';known.write_text('' if mode=='unknown-host' else f'[127.0.0.1]:{port} {host.get_name()} {host.get_base64()}\n');os.chmod(known,0o600)
config=root/'ssh_config';config.write_text(f'Host fixture\n HostName 127.0.0.1\n Port {port}\n User fixture\n IdentityFile {key}\n IdentitiesOnly yes\n IdentityAgent none\n UserKnownHostsFile {known}\n GlobalKnownHostsFile /dev/null\n StrictHostKeyChecking {"no" if mode=="unknown-host" else "yes"}\n BatchMode yes\n');os.chmod(config,0o600)
peer=str(uuid.uuid4());ready=threading.Event();commands=[]
class Peer(paramiko.ServerInterface):
 def get_allowed_auths(self,user):return 'publickey'
 def check_auth_publickey(self,user,key):return paramiko.AUTH_SUCCESSFUL if user=='fixture' and key==identity else paramiko.AUTH_FAILED
 def check_channel_request(self,kind,channel):return paramiko.OPEN_SUCCEEDED if kind=='session' else paramiko.OPEN_FAILED_ADMINISTRATIVELY_PROHIBITED
 def check_channel_exec_request(self,channel,command):
  commands.append(command);ready.set();return command==b'soda bridge'
def read(channel,n):
 value=bytearray()
 while len(value)<n:
  b=channel.recv(n-len(value))
  if not b:raise EOFError()
  value.extend(b)
 return bytes(value)
def frame(kind,channel,seq,payload):
 payload=json.dumps(payload,separators=(',',':'),ensure_ascii=False).encode()
 return b'SDB1'+bytes([kind])+bytes(3)+struct.pack('>I',len(payload))+channel+struct.pack('>Q',seq)+payload
print(json.dumps({'config':str(config),'peer':peer}),flush=True)
transport=None
try:
 sock,_=listener.accept();transport=paramiko.Transport(sock);transport.add_server_key(host)
 try:transport.start_server(server=Peer())
 except (EOFError,paramiko.SSHException):
  if mode=='unknown-host':sys.exit(0)
  raise
 channel=transport.accept(10)
 if mode=='unknown-host':
  assert channel is None and not commands;sys.exit(0)
 assert channel is not None and ready.wait(5) and commands==[b'soda bridge']
 header=read(channel,36);assert header[:8]==b'SDB1\x01\x00\x00\x00' and struct.unpack('>Q',header[28:])[0]==1
 n=struct.unpack('>I',header[8:12])[0];assert n<=8192
 connect=json.loads(read(channel,n));assert set(connect)=={'version','state_dir'} and connect['version']==1
 (root/'observed.json').write_text(json.dumps({'command_fixed':True,'state_dir':connect['state_dir']}))
 if mode=='eof':channel.send_exit_status(1);channel.close();sys.exit(0)
 if mode=='stderr-overflow':
  channel.send_stderr(b'x'*8193)
  while channel.recv(1024):pass
  sys.exit(0)
 if mode=='cancel':
  while channel.recv(1024):pass
  sys.exit(0)
 nonce=header[12:28];caps=['workspace-v1','terminal-v1','files-read-v1','work-read-v1','agent-observe-v1']
 if mode=='bad-nonce':nonce=uuid.uuid4().bytes
 if mode=='unknown-capability':caps.append('not-supported')
 hello=frame(3,nonce,1,{'version':1,'api_version':1,'server_instance_id':peer,'capabilities':caps})
 # Fragment framing; coalesce following bytes to prove bootstrap reads exactly one.
 following=frame(16,nonce,2,{'id':peer}) if mode=='ok' else b''
 packet=hello+following
 for offset in range(0,len(packet),7):channel.sendall(packet[offset:offset+7])
 if mode=='ok':
  h=read(channel,36);assert h[:5]==b'SDB1\x11' and h[12:28]==nonce and struct.unpack('>Q',h[28:])[0]==2
  n=struct.unpack('>I',h[8:12])[0];assert n<=4096 and json.loads(read(channel,n))=={'id':peer}
  channel.sendall(frame(17,nonce,3,{'id':peer}));channel.send_exit_status(0);channel.shutdown_write()
  while channel.recv(1024):pass
 else:
  while channel.recv(1024):pass
except (EOFError,ConnectionError):
 if mode=='ok':raise
finally:
 if transport:transport.close()
 listener.close()
