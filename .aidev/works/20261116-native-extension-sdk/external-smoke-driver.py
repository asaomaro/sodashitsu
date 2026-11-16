from pathlib import Path
import hashlib,subprocess,json,shlex,sys
root=Path('/workspaces/sodashiitsu-rust')
external=Path('/tmp/soda-native-live-external-omw5fkrr/worktree')
work=Path(__file__).resolve().parent
config=root/'.aidev/config.yml'
def git(directory,*args): return subprocess.check_output(['git','-C',str(directory),*args],text=True).strip()
head=sys.argv[1]
assert git(external,'status','--porcelain')==''
assert git(external,'rev-parse','HEAD')==head==git(root,'rev-parse','HEAD')
original=config.read_bytes()
assert original==subprocess.check_output(['git','show',head+':.aidev/config.yml'],cwd=root)
assert original.count(b'  - ./scripts/smoke')==19
sha=hashlib.sha256(original).hexdigest()
target=external/'target'
assert target.resolve()!=(root/'target').resolve()
# Build the unchanged Vue sources here, so embedded assets have this worktree's provenance.
with (work/'external-web-build.txt').open('wb') as log:
 result=subprocess.run(['pnpm','--dir','web','build'],cwd=external,stdout=log,stderr=subprocess.STDOUT)
assert result.returncode==0
prefix=f'cd {shlex.quote(str(external))} && CARGO_TARGET_DIR={shlex.quote(str(target))} '
rewritten=original.replace(b'  - ./scripts/smoke',('  - '+prefix+'./scripts/smoke').encode())
record={'worktree':str(external),'product_head':head,'config_original_sha256':sha,'isolated_target':str(target.resolve()),'root_target':str((root/'target').resolve()),'entrypoints':19,'status':'running'}
(work/'external-env.json').write_text(json.dumps(record,indent=2)+'\n')
try:
 config.write_bytes(rewritten)
 with (work/'external-smoke.txt').open('wb') as log:
  result=subprocess.run(['./scripts/aidev','smoke'],cwd=root,stdout=log,stderr=subprocess.STDOUT)
 record['exit']=result.returncode;record['status']='pass' if result.returncode==0 else 'fail'
finally:
 config.write_bytes(original)
 record['config_exact_bytes_restored']=config.read_bytes()==original
 record['config_restored_sha256']=hashlib.sha256(config.read_bytes()).hexdigest()
 record['external_status']=git(external,'status','--porcelain');record['external_head']=git(external,'rev-parse','HEAD')
 (work/'external-env.json').write_text(json.dumps(record,indent=2)+'\n')
assert record['config_exact_bytes_restored'] and record['external_status']=='' and record['external_head']==head
assert result.returncode==0
print('19 external smokes passed; config restored exactly; worktree clean',flush=True)
