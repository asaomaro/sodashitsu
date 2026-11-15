from pathlib import Path
import subprocess,hashlib,json,difflib
root=Path('/workspaces/sodashiitsu-rust');p=root/'web/src/components/PaneLayout.vue';w=root/'.aidev/works/20261115-native-web-multipane'
fixed=p.read_bytes();assets={str(path):hashlib.sha256(path.read_bytes()).hexdigest() for path in [root/'web/dist/assets/app.js',root/'web/dist/assets/app.css',root/'web/dist/index.html']}
before=b''' if(props.disabled||event.button!==0)return;cancel();const target=event.currentTarget as HTMLElement;
 // focus() synchronously blurs the previous separator, whose cancel handler
 // must run before this gesture takes ownership of pointer capture.
 target.focus();pointer=event.pointerId;drag=divider;captured=target;
 target.setPointerCapture(pointer);event.preventDefault();event.stopPropagation();'''
after=b''' if(props.disabled||event.button!==0)return;cancel();pointer=event.pointerId;drag=divider;captured=event.currentTarget as HTMLElement;
 captured.focus();captured.setPointerCapture(pointer);event.preventDefault();event.stopPropagation();'''
assert fixed.count(before)==1
baseline=fixed.replace(before,after)
def run(args,name):
 with (w/name).open('wb') as log:return subprocess.run(args,cwd=root,stdout=log,stderr=subprocess.STDOUT).returncode
def build(prefix):
 assert run(['pnpm','--dir','web','build'],prefix+'-build.txt')==0
 assert run(['/home/asaomaro/.cargo/bin/cargo','build','--release','-p','sodashitsu-server','--bin','soda'],prefix+'-release.txt')==0
try:
 p.write_bytes(baseline);build('negative-pointer-owner')
 code=run(['pnpm','--dir','web','test:browser','--grep','nested panes'],'negative-pointer-owner-browser.txt')
 assert code!=0
finally:p.write_bytes(fixed)
assert p.read_bytes()==fixed
build('positive-pointer-owner')
assert run(['pnpm','--dir','web','test:browser','--grep','nested panes'],'positive-pointer-owner-browser.txt')==0
restored={path:hashlib.sha256(Path(path).read_bytes()).hexdigest() for path in assets}
assert restored==assets
(w/'pointer-owner-restoration.json').write_text(json.dumps({'negative_exit':code,'fixed_sha256':hashlib.sha256(fixed).hexdigest(),'baseline_sha256':hashlib.sha256(baseline).hexdigest(),'restored_sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'assets_before':assets,'assets_restored':restored},indent=2)+'\n')
(w/'pointer-owner-fix.diff').write_text(''.join(difflib.unified_diff(baseline.decode().splitlines(True),fixed.decode().splitlines(True),fromfile='baseline/PaneLayout.vue',tofile='fixed/PaneLayout.vue')))
