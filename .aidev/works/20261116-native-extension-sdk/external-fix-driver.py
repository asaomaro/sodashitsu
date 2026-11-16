from pathlib import Path
import hashlib,json,os,subprocess,sys
root=Path('/workspaces/sodashiitsu-rust')
external=Path('/tmp/soda-native-live-external-omw5fkrr/worktree')
work=Path(__file__).resolve().parent
head=sys.argv[1]
def git(directory,*args):return subprocess.check_output(['git','-C',str(directory),*args],text=True).strip()
assert git(external,'status','--porcelain')==''
assert git(external,'rev-parse','HEAD')==head==git(root,'rev-parse','HEAD')
config=root/'.aidev/config.yml';original=config.read_bytes()
assert original==subprocess.check_output(['git','show',head+':.aidev/config.yml'],cwd=root)
assert original.count(b'  - ./scripts/smoke')==19
target=external/'target';assert target.resolve()!=(root/'target').resolve()
env={**os.environ,'CARGO_TARGET_DIR':str(target)}
record={'head':head,'scope':'--sdk only; unchanged previous18 reused from external-env.json','worktree':str(external),'isolated_target':str(target),'config_sha256':hashlib.sha256(original).hexdigest()}
with (work/'external-fix-smoke.txt').open('wb') as log:
 result=subprocess.run(['./scripts/smoke','--sdk'],cwd=external,env=env,stdout=log,stderr=subprocess.STDOUT)
record.update(exit=result.returncode,external_status=git(external,'status','--porcelain'),external_head=git(external,'rev-parse','HEAD'),config_exact_bytes_unchanged=config.read_bytes()==original)
(work/'external-fix-env.json').write_text(json.dumps(record,indent=2)+'\n')
assert result.returncode==0 and record['external_status']=='' and record['external_head']==head and record['config_exact_bytes_unchanged']
print('committed external SDK smoke passed; actual process/server/IO verified; previous unchanged18 not repeated',flush=True)
