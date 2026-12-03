from pathlib import Path
import hashlib,json,os,select,subprocess,sys,tempfile,time,uuid
R=Path('/workspaces/sodashiitsu-rust');E=R/'.git/aidev-notification-fixtures/desktop-preferences-primary';A=R/'crates/server/assets/voice-core';I=Path('/home/asaomaro/.local/share/sodashitsu/voice-core')
if '--isolated' not in sys.argv:
 with tempfile.TemporaryDirectory(prefix='soda-speakers-probe-session-') as td:
  env={k:v for k,v in os.environ.items() if k not in ('SODA_SESSION','DISPLAY','WAYLAND_DISPLAY','DBUS_SESSION_BUS_ADDRESS')}
  for k in ('HOME','XDG_CONFIG_HOME','XDG_DATA_HOME','XDG_STATE_HOME','XDG_CACHE_HOME','XDG_RUNTIME_DIR'):
   d=Path(td)/k;d.mkdir(mode=0o700);env[k]=str(d)
  namespaces=[os.readlink('/proc/self/ns/'+k) for k in ('mnt','net','pid')]
  result=subprocess.run(['unshare','--user','--map-root-user','--mount','--propagation','private','--net','--pid','--fork','--kill-child','--mount-proc','/usr/bin/python3','-B',str(Path(__file__).resolve()),'--isolated',*namespaces],env=env)
  sys.exit(result.returncode)
assert len(sys.argv)==5
assert all(os.readlink('/proc/self/ns/'+k)!=old for k,old in zip(('mnt','net','pid'),sys.argv[2:],strict=True))
def assets():return {str(p.relative_to(A)):hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(A.glob('*.py'))}
before=assets();start=time.monotonic()
with tempfile.TemporaryDirectory(prefix='soda-speakers-probe-') as td:
 with (E/'speaker-worker.stderr.log').open('wb') as errors:
  child=subprocess.Popen(['/usr/bin/python3','-B','-u',str(A/'resident.py')],env={'PYTHONUTF8':'1','PYTHONNOUSERSITE':'1','PYTHONDONTWRITEBYTECODE':'1','PYTHONPATH':str(I/'python')},stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=errors,start_new_session=True)
  def write(packet):child.stdin.write(json.dumps(packet).encode()+b'\n');child.stdin.flush()
  def read(maximum):
   data=bytearray();deadline=time.monotonic()+45
   while len(data)<=maximum:
    assert select.select([child.stdout],[],[],max(0,deadline-time.monotonic()))[0],'metadata reply deadline'
    b=os.read(child.stdout.fileno(),1);assert b,'metadata reply EOF';data+=b
    if b==b'\n':return json.loads(data),len(data)
   raise AssertionError('metadata reply exceeded 1 MiB')
  try:
   write({'runtimeDir':str(I/'runtime'),'dataDir':str(Path(td)/'data'),'threads':2,'accelerationMode':'CPU','version':'0.17.1'})
   ready,_=read(8192);assert ready=={'ready':True,'version':'0.17.1','gpu':False},ready
   replies=[];lengths=[]
   for _ in range(2):
    request=str(uuid.uuid4());write({'id':request,'request':{'operation':'speakers'}})
    response,length=read(1024*1024)
    assert response['id']==request and response['ok'] is True and response['result']['kind']=='json'
    rows=response['result']['value'];assert isinstance(rows,list) and rows
    choices=[{'id':s['id'],'name':m['name'],'style':s['name']} for m in rows for s in m['styles']]
    assert choices and len({c['id'] for c in choices})==len(choices) and all(isinstance(c['id'],int) and c['id']>=0 and c['name'] and c['style'] for c in choices)
    replies.append(choices);lengths.append(length)
   assert replies[0]==replies[1]
   write({'shutdown':True});assert child.wait(timeout=8)==0
  finally:
   if child.poll() is None:child.kill();child.wait(timeout=5)
 assert before==assets()
 receipt={'kind':'isolated unchanged Python dependency feasibility; not Rust feature acceptance','ready':ready,'characters':len(rows),'styles':len(replies[0]),'replyBytes':lengths,'sample':replies[0][:2],'twoRequestsSameWorkerStable':True,'unchangedPythonAssets':before,'exit':child.returncode,'privateState':True,'audioPlayback':False,'elapsedSeconds':time.monotonic()-start}
 (E/'probe-speakers-receipt.json').write_text(json.dumps(receipt,ensure_ascii=False,indent=2)+'\n');print(json.dumps(receipt,ensure_ascii=False))
