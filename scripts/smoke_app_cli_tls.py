#!/usr/bin/env python3
"""Isolated literal HTTPS endpoint; validates CLI transport, not app integration."""
from pathlib import Path
import http.server,json,os,ssl,subprocess,sys,tempfile,threading
binary=str(Path(sys.argv[1]).resolve(strict=True))
ID='11111111-1111-4111-8111-111111111111'
with tempfile.TemporaryDirectory(prefix='soda-app-cli-tls-') as directory:
 root=Path(directory)
 def openssl(args):
  subprocess.run(['openssl',*args],cwd=root,check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=10)
 for name in ('ca','wrong'):
  openssl(['req','-x509','-newkey','ec','-pkeyopt','ec_paramgen_curve:P-256','-nodes','-days','2','-subj','/CN=Isolated '+name,'-keyout',name+'.key','-out',name+'.pem'])
 openssl(['req','-new','-newkey','ec','-pkeyopt','ec_paramgen_curve:P-256','-nodes','-subj','/CN=localhost','-keyout','server.key','-out','server.csr'])
 (root/'extensions').write_text('subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n')
 openssl(['x509','-req','-in','server.csr','-CA','ca.pem','-CAkey','ca.key','-CAcreateserial','-days','2','-extfile','extensions','-out','server.pem'])
 seen=[]
 class Handler(http.server.BaseHTTPRequestHandler):
  def log_message(self,*args):pass
  def do_POST(self):
   assert self.path=='/api/v1/plugin-operations/call'
   assert self.headers.get('Cookie')=='soda_rust_session='+'A'*43
   assert not self.headers.get('Soda-Connection-Id')
   length=int(self.headers['Content-Length']);assert 0<length<=70*1024
   request=json.loads(self.rfile.read(length));assert request['call_id']==ID;seen.append(ID)
   body=json.dumps({'operation_id':ID,'domain':'call','status':'queued','effect':'none','delivery':'queued','cleanup_incomplete':False,'error':None,'result_json':None,'author_error':None}).encode()
   self.send_response(202);self.send_header('Content-Type','application/json');self.send_header('Content-Length',str(len(body)));self.end_headers();self.wfile.write(body)
 class Server(http.server.ThreadingHTTPServer):
  daemon_threads=True
  def handle_error(self,*args):pass
 server=Server(('127.0.0.1',0),Handler)
 context=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);context.load_cert_chain(root/'server.pem',root/'server.key');server.socket=context.wrap_socket(server.socket,server_side=True)
 thread=threading.Thread(target=server.serve_forever,daemon=True);thread.start()
 url=f'https://localhost:{server.server_port}'
 env={k:os.environ[k] for k in ('PATH','LANG','LC_ALL','TZ') if k in os.environ};env.update(HOME=directory,SODA_SESSION='A'*43)
 def cli(endpoint,ca,expected,unknown):
  command=[binary,'plugin','call','user:app','echo','--instance',ID,'--params','{}','--operation-id',ID,'--url',endpoint]
  if ca is not None:command+=['--ca-file',str(ca)]
  run=subprocess.run(command,env=env,cwd=directory,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=12)
  assert run.returncode==expected
  if expected:
   assert not run.stdout
   result=json.loads(run.stderr);assert result['operation_id']==ID and result['effect']==('unknown' if unknown else 'none')
   assert b'DO_NOT_ECHO_ME' not in run.stderr
  else:assert json.loads(run.stdout)['operation_id']==ID and not run.stderr
 try:
  cli(url,root/'ca.pem',0,False)
  cli(url,None,1,True)
  cli(url,root/'wrong.pem',1,True)
  cli(url.replace('localhost','127.0.0.1'),root/'ca.pem',1,True)
  (root/'bad.pem').write_text('DO_NOT_ECHO_ME');cli(url,root/'bad.pem',2,False)
  (root/'large.pem').write_bytes(b'x'*(256*1024+1));cli(url,root/'large.pem',2,False)
  (root/'link.pem').symlink_to(root/'ca.pem');cli(url,root/'link.pem',2,False)
  assert seen==[ID]
  print('semantic CLI TLS contract: verified owned CA and hostname, unknown/wrong CA and hostname rejected, unsafe/oversized/invalid CA rejected before send, fixed ID/outcome retained, only one request: pass')
 finally:
  server.shutdown();server.server_close();thread.join(timeout=3)
