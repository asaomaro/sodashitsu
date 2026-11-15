"""Only the 02-api registration consumer and existing extension runtime are smoke-tested here."""
from pathlib import Path
import hashlib, json, shlex, subprocess, sys
root=Path(__file__).resolve().parents[4]
work=Path(__file__).resolve().parent
external=Path('/tmp/soda-native-live-external-omw5fkrr/worktree')
config=root/'.aidev/config.yml'
def git(directory,*args):
 return subprocess.check_output(['git','-C',str(directory),*args],text=True).strip()
head=sys.argv[1]
assert git(external,'status','--porcelain')==''
assert git(external,'rev-parse','HEAD')==head==git(root,'rev-parse','HEAD')
original=config.read_bytes()
assert original==subprocess.check_output(['git','show',head+':.aidev/config.yml'],cwd=root)
assert original.count(b'  - ./scripts/smoke')==18
assert original.count(b'smokeCommands:\n')==1 and original.count(b'smokeTimeoutSec:')==1
prefix,rest=original.split(b'smokeCommands:\n',1)
_,tail=rest.split(b'smokeTimeoutSec:',1)
target=external/'target'
assert target.resolve()!=(root/'target').resolve()
command=f'cd {shlex.quote(str(external))} && CARGO_TARGET_DIR={shlex.quote(str(target))} ./scripts/smoke --extensions'
scoped=prefix+b'smokeCommands:\n  - '+command.encode()+b'\nsmokeTimeoutSec:'+tail
record={'worktree':str(external),'product_head':head,'scope':'02-api authenticated registration consumer and extension runtime only; full 18 smoke and existing Vue integration deferred to parent','entrypoints':1,'config_original_sha256':hashlib.sha256(original).hexdigest(),'isolated_target':str(target.resolve()),'root_target':str((root/'target').resolve()),'status':'running'}
(work/'external-env.json').write_text(json.dumps(record,indent=2)+'\n')
try:
 config.write_bytes(scoped)
 with (work/'external-smoke.txt').open('wb') as output:
  result=subprocess.run(['./scripts/aidev','smoke'],cwd=root,stdout=output,stderr=subprocess.STDOUT)
 record['exit']=result.returncode
 record['status']='pass' if result.returncode==0 else 'fail'
finally:
 config.write_bytes(original)
 record['config_exact_bytes_restored']=config.read_bytes()==original
 record['config_restored_sha256']=hashlib.sha256(config.read_bytes()).hexdigest()
 record['external_status']=git(external,'status','--porcelain')
 record['external_head']=git(external,'rev-parse','HEAD')
 (work/'external-env.json').write_text(json.dumps(record,indent=2)+'\n')
assert record['config_exact_bytes_restored'] and record['external_status']=='' and record['external_head']==head
assert result.returncode==0
print('02-api extensions smoke passed in committed external worktree; config bytes/SHA restored; worktree clean')
