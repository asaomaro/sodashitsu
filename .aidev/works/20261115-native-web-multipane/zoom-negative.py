from pathlib import Path
import subprocess,hashlib,json
root=Path('/workspaces/sodashiitsu-rust');w=root/'.aidev/works/20261115-native-web-multipane';p=root/'web/src/App.vue';fixed=p.read_bytes()
line=next(line for line in fixed.splitlines(True) if line.startswith(b'async function zoom()'))
old=subprocess.check_output(['git','show','24998fd:web/src/App.vue'],cwd=root)
oldline=next(line for line in old.splitlines(True) if line.startswith(b'async function zoom()'))
assets={str(path):hashlib.sha256(path.read_bytes()).hexdigest() for path in [root/'web/dist/assets/app.js',root/'web/dist/assets/app.css',root/'web/dist/index.html']}
def run(args,name):
 with (w/name).open('wb') as log:return subprocess.run(args,cwd=root,stdout=log,stderr=subprocess.STDOUT).returncode
def build(prefix):
 assert run(['pnpm','--dir','web','build'],prefix+'-build.txt')==0
 assert run(['/home/asaomaro/.cargo/bin/cargo','build','--release','-p','sodashitsu-server','--bin','soda'],prefix+'-release.txt')==0
records=[]
for name,baseline,test in [('zoom-restore',fixed.replace(line,oldline),'pane mouse and paste'),('zoom-attention',fixed.replace(line,line.replace(b'&&focusBefore===focusRevision',b'')),'delayed zoom reply')]:
 assert baseline!=fixed
 try:
  p.write_bytes(baseline);build('negative-'+name)
  code=run(['pnpm','--dir','web','test:browser','--grep',test],'negative-'+name+'-browser.txt');assert code!=0
 finally:p.write_bytes(fixed)
 assert p.read_bytes()==fixed
 records.append({'case':name,'negative_exit':code,'fixed_sha256':hashlib.sha256(fixed).hexdigest(),'baseline_sha256':hashlib.sha256(baseline).hexdigest(),'restored_sha256':hashlib.sha256(p.read_bytes()).hexdigest()})
build('positive-zoom')
assert run(['pnpm','--dir','web','test:browser','--grep','pane mouse and paste|delayed zoom reply'],'positive-zoom-browser.txt')==0
restored={path:hashlib.sha256(Path(path).read_bytes()).hexdigest() for path in assets};assert restored==assets
(w/'zoom-restoration.json').write_text(json.dumps({'cases':records,'assets_before':assets,'assets_restored':restored},indent=2)+'\n')
