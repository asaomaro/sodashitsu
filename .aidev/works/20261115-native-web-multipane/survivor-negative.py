from pathlib import Path
import subprocess,hashlib,json
root=Path('/workspaces/sodashiitsu-rust');w=root/'.aidev/works/20261115-native-web-multipane';p=root/'web/src/App.vue';fixed=p.read_bytes();guard=b' if(selected.value&&!current.value&&items.value.length)return;\n';assert fixed.count(guard)==1
assets={str(path):hashlib.sha256(path.read_bytes()).hexdigest() for path in [root/'web/dist/assets/app.js',root/'web/dist/assets/app.css',root/'web/dist/index.html']}
def run(args,name):
 with (w/name).open('wb') as log:return subprocess.run(args,cwd=root,stdout=log,stderr=subprocess.STDOUT).returncode
def build(prefix):
 assert run(['pnpm','--dir','web','build'],prefix+'-build.txt')==0
 assert run(['/home/asaomaro/.cargo/bin/cargo','build','--release','-p','sodashitsu-server','--bin','soda'],prefix+'-release.txt')==0
try:
 p.write_bytes(fixed.replace(guard,b''));build('negative-survivor')
 code=run(['pnpm','--dir','web','test:browser','--grep','closing the selected pane'],'negative-survivor-browser.txt');assert code!=0
finally:p.write_bytes(fixed)
assert p.read_bytes()==fixed
build('positive-survivor')
assert run(['pnpm','--dir','web','test:browser','--grep','closing the selected pane|keyboard alone manages'],'positive-survivor-browser.txt')==0
restored={path:hashlib.sha256(Path(path).read_bytes()).hexdigest() for path in assets};assert restored==assets
(w/'survivor-restoration.json').write_text(json.dumps({'negative_exit':code,'fixed_sha256':hashlib.sha256(fixed).hexdigest(),'restored_sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'assets_before':assets,'assets_restored':restored},indent=2)+'\n')
