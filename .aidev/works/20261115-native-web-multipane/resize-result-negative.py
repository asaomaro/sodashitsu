from pathlib import Path
import subprocess,hashlib,json
root=Path('/workspaces/sodashiitsu-rust');w=root/'.aidev/works/20261115-native-web-multipane';p=root/'web/src/resize.ts';fixed=p.read_bytes()
before=b'if (!this.disposed) this.error(error, job.pane, job.run);';after=b'if (!this.disposed && this.owners.get(pane)?.generation === job.generation) this.error(error, job.pane, job.run);';assert fixed.count(before)==1
assets={str(path):hashlib.sha256(path.read_bytes()).hexdigest() for path in [root/'web/dist/assets/app.js',root/'web/dist/assets/app.css',root/'web/dist/index.html']}
def run(args,name):
 with (w/name).open('wb') as log:return subprocess.run(args,cwd=root,stdout=log,stderr=subprocess.STDOUT).returncode
def build(prefix):
 assert run(['pnpm','--dir','web','build'],prefix+'-build.txt')==0
 assert run(['/home/asaomaro/.cargo/bin/cargo','build','--release','-p','sodashitsu-server','--bin','soda'],prefix+'-release.txt')==0
try:
 p.write_bytes(fixed.replace(before,after))
 unit=run(['pnpm','--dir','web','exec','vitest','run','tests/resize.test.ts','-t','reports the original accepted resize failure'],'negative-resize-result-unit.txt');assert unit!=0
 build('negative-resize-result')
 browser=run(['pnpm','--dir','web','test:browser','--grep','an accepted resize reports'],'negative-resize-result-browser.txt');assert browser!=0
finally:p.write_bytes(fixed)
assert p.read_bytes()==fixed
build('positive-resize-result')
assert run(['pnpm','--dir','web','test'],'positive-resize-result-unit.txt')==0
assert run(['pnpm','--dir','web','test:browser','--grep','an accepted resize reports'],'positive-resize-result-browser.txt')==0
restored={path:hashlib.sha256(Path(path).read_bytes()).hexdigest() for path in assets};assert restored==assets
(w/'resize-result-restoration.json').write_text(json.dumps({'negative_unit_exit':unit,'negative_browser_exit':browser,'fixed_sha256':hashlib.sha256(fixed).hexdigest(),'restored_sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'assets_before':assets,'assets_restored':restored},indent=2)+'\n')
