from pathlib import Path
import hashlib,os,socket,subprocess,tempfile,threading
import paramiko
root=Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory(prefix='soda-machine-ssh-research-') as h:
 home=Path(h);os.chmod(home,0o700);os.environ.clear();os.environ.update(HOME=h,TMPDIR=h,PATH="/usr/bin:/bin",LANG="C.UTF-8");os.chdir(home)
 host=paramiko.RSAKey.generate(2048);identity=paramiko.RSAKey.generate(2048)
 key=home/'identity';identity.write_private_key_file(str(key));os.chmod(key,0o600)
 listener=socket.socket();listener.bind(('127.0.0.1',0));listener.listen(1);listener.settimeout(10);port=listener.getsockname()[1]
 known=home/'known_hosts';known.write_text(f'[127.0.0.1]:{port} {host.get_name()} {host.get_base64()}\n');os.chmod(known,0o600)
 config=home/'ssh_config';config.write_text(f'Host fixture\n HostName 127.0.0.1\n Port {port}\n User fixture\n IdentityFile {key}\n IdentitiesOnly yes\n IdentityAgent none\n UserKnownHostsFile {known}\n GlobalKnownHostsFile /dev/null\n StrictHostKeyChecking yes\n BatchMode yes\n ConnectTimeout 5\n ForwardAgent no\n ForwardX11 no\n ClearAllForwardings yes\n RequestTTY no\n');os.chmod(config,0o600)
 ready=threading.Event();commands=[];errors=[]
 class Peer(paramiko.ServerInterface):
  def get_allowed_auths(self,username):return 'publickey'
  def check_auth_publickey(self,username,key):return paramiko.AUTH_SUCCESSFUL if username=='fixture' and key==identity else paramiko.AUTH_FAILED
  def check_channel_request(self,kind,chanid):return paramiko.OPEN_SUCCEEDED if kind=='session' else paramiko.OPEN_FAILED_ADMINISTRATIVELY_PROHIBITED
  def check_channel_exec_request(self,channel,command):
   commands.append(command);ready.set();return command==b'soda bridge'
 def serve():
  transport=None
  try:
   sock,_=listener.accept();transport=paramiko.Transport(sock);transport.add_server_key(host);transport.start_server(server=Peer());channel=transport.accept(5);assert channel is not None and ready.wait(5)
   total=0
   while True:
    chunk=channel.recv(4096)
    if not chunk:break
    total+=len(chunk);assert total<=65536;channel.sendall(chunk)
   channel.send_exit_status(0);channel.shutdown_write();channel.close()
  except Exception as error:errors.append(type(error).__name__)
  finally:
   if transport:transport.close()
   listener.close()
 thread=threading.Thread(target=serve);thread.start()
 env={'HOME':h,'TMPDIR':h,'PATH':'/usr/bin:/bin','LANG':'C.UTF-8'}
 payload=b'native bridge feasibility\x00\xff\n'
 try:result=subprocess.run(['/usr/bin/ssh','-T','-F',str(config),'--','fixture','soda','bridge'],input=payload,capture_output=True,env=env,cwd=h,timeout=12)
 finally:listener.close();thread.join(8)
 assert not thread.is_alive() and not errors,(errors,'fixture join')
 assert result.returncode==0 and result.stdout==payload and commands==[b'soda bridge'],(result.returncode,result.stderr[-1000:])
 ssh_version=subprocess.run(['/usr/bin/ssh','-V'],capture_output=True,text=True,env=env,timeout=4).stderr.split(',')[0].strip()
 report=f'{ssh_version} + Paramiko_{paramiko.__version__} private authenticated SSH exec: pass\nprivate known_hosts/publickey/identity + fixed remote command: pass\nbinary stdin/stdout exact sha256: '+hashlib.sha256(payload).hexdigest()+'\nno actual HOME/SSH settings/agent/credentials used; socket/thread joined\nresearch transport feasibility only; no Rust bridge product accepted\n'
 (root/'ssh-feasibility.log').write_text(report);print(report)
