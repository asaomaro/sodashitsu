"""Actual EACCES acceptance, isolated current state; never print credentials."""
from pathlib import Path
import json, os, selectors, subprocess, sys, tempfile, time, urllib.request, urllib.error

assert os.geteuid() != 0, 'requires an ordinary user for a real permission denial'
binary = Path(sys.argv[1]).resolve()
opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
env = {k: v for k, v in os.environ.items() if k not in ('SODA_TOKEN', 'SODA_SESSION')}
with tempfile.TemporaryDirectory(prefix='soda-registration-eacces-') as directory:
 state = Path(directory)/'state'
 state.mkdir(mode=0o700)
 path = state/'extensions.json'
 original = b'{"schema_version":1,"extensions":[]}'
 path.write_bytes(original)
 path.chmod(0o600)
 p = subprocess.Popen([str(binary), 'serve', '--state-dir', str(state), '--listen', '127.0.0.1:0'],
                      stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env)
 try:
  with selectors.DefaultSelector() as selector:
   selector.register(p.stdout, selectors.EVENT_READ)
   assert selector.select(8), 'ready timeout'
   ready = json.loads(p.stdout.readline())
  assert ready['event'] == 'ready'
  with selectors.DefaultSelector() as selector:
   selector.register(p.stderr, selectors.EVENT_READ)
   assert selector.select(3), 'credential timeout'
   issued = json.loads(p.stderr.readline())
  assert issued['event'] == 'token_created'
  def post(endpoint, body, cookie=None):
   headers = {'Content-Type':'application/json'}
   if cookie: headers['Cookie'] = cookie
   request = urllib.request.Request(ready['url']+endpoint, data=json.dumps(body).encode(), headers=headers)
   return opener.open(request, timeout=4)
  with post('/api/v1/login', {'token':issued['token']}) as response:
   cookie = response.headers['Set-Cookie'].split(';')[0]
  def read():
   deadline = time.monotonic()+6
   while True:
    try:
     with post('/api/v1/extension-registrations/read', {'target':{'scope':'user'}}, cookie) as response:
      assert response.headers['Cache-Control'] == 'no-store'
      return json.load(response)
    except urllib.error.HTTPError as error:
     if error.code not in (429,503) or time.monotonic() >= deadline: raise
     time.sleep(0.01)
  initial = read()
  assert initial['status'] == 'ready', initial
  path.chmod(0)
  try:
   denied = read()
   assert denied['status'] == 'unreadable' and denied['problem'] == 'configuration_unreadable', denied
   assert all(denied[key] is None for key in ('exists','version','document'))
   assert path.stat().st_mode & 0o777 == 0
  finally:
   path.chmod(0o600)
  assert path.read_bytes() == original
  assert read()['status'] == 'ready'
  p.terminate()
  _, stderr = p.communicate(timeout=12)
  assert p.returncode == 0, (p.returncode, stderr)
  print(json.dumps({'uid':os.geteuid(), 'actual_eacces':True, 'status':'unreadable',
                   'problem':'configuration_unreadable', 'bytes_preserved':True,
                   'mode_preserved_during_denial':True, 'restored_ready':True, 'shutdown':0}))
 finally:
  if p.poll() is None:
   p.kill()
   p.communicate(timeout=5)
