from pathlib import Path
import os,hashlib,subprocess,json,shlex
root=Path('/workspaces/sodashiitsu-rust');external=Path('/tmp/soda-native-live-external-omw5fkrr/worktree');w=root/'.aidev/works/20261115-native-web-multipane';config=root/'.aidev/config.yml'
def git(*args):return subprocess.check_output(['git','-C',str(external),*args],text=True).strip()
assert git('status','--porcelain')==''
head=git('rev-parse','HEAD');assert head.startswith('b76cc7a')
original=config.read_bytes();original_sha=hashlib.sha256(original).hexdigest();assert original_sha=='eb7779f56045934ab2cd15f50a130dab104cb99abc90d500e339069c74d60851'
target=external/'target';assert target.resolve()!=(root/'target').resolve()
prefix=f'cd {shlex.quote(str(external))} && CARGO_TARGET_DIR={shlex.quote(str(target))} '
rewritten=original.replace(b'  - ./scripts/smoke',('  - '+prefix+'./scripts/smoke').encode());assert rewritten!=original
record={'worktree':str(external),'product_head':head,'config_original_sha256':original_sha,'isolated_target':str(target.resolve()),'root_target':str((root/'target').resolve()),'entrypoints':17,'status':'running'}
(w/'external-env.json').write_text(json.dumps(record,indent=2)+'\n')
try:
 config.write_bytes(rewritten)
 with (w/'external-smoke.txt').open('wb') as log:
  result=subprocess.run(['./scripts/aidev','smoke'],cwd=root,stdout=log,stderr=subprocess.STDOUT)
 record['exit']=result.returncode;record['status']='pass' if result.returncode==0 else 'fail'
finally:
 config.write_bytes(original)
 record['config_exact_bytes_restored']=config.read_bytes()==original
 record['config_restored_sha256']=hashlib.sha256(config.read_bytes()).hexdigest()
 record['external_status']=git('status','--porcelain');record['external_head']=git('rev-parse','HEAD')
 (w/'external-env.json').write_text(json.dumps(record,indent=2)+'\n')
assert record['config_exact_bytes_restored'] and record['external_status']=='' and record['external_head']==head
assert result.returncode==0
