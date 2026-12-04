from pathlib import Path
import hashlib,json,os,subprocess,sys
root=Path('/workspaces/sodashiitsu-rust')
wt=Path('/workspaces/sodashitsu-local-work-smoke-dec04')
base=Path(__file__).resolve().parent
manifest=json.loads((base/'candidate/manifest.json').read_text())
def verify():
 for info in manifest['files'].values():
  with open(info['path'],'rb') as f: assert hashlib.file_digest(f,'sha256').hexdigest()==info['sha256']
def head(path):return subprocess.check_output(['git','rev-parse','HEAD'],cwd=path,text=True).strip()
expected=head(root);assert head(wt)==expected
assert not subprocess.check_output(['git','diff','--name-only','HEAD','--','.',':!.aidev'],cwd=root)
assert not subprocess.check_output(['git','diff','--name-only','HEAD'],cwd=wt)
verify()
config=root/'.aidev/config.yml';saved=config.read_bytes();mode=config.stat().st_mode&0o777
os.environ['SODA_TEST_FIXED_BIN_DIR']=str(base/'candidate')
try:
 config.write_text('smokeCommand: cd '+str(wt)+' && ./scripts/smoke --agent-monitor-cli\nsmokeTimeoutSec: 60\n')
 result=subprocess.run(['./scripts/aidev','smoke'],cwd=root,timeout=65)
finally:
 config.write_bytes(saved);os.chmod(config,mode)
 assert config.read_bytes()==saved and config.stat().st_mode&0o777==mode
verify();assert head(root)==head(wt)==expected
assert not subprocess.check_output(['git','diff','--name-only','HEAD','--','.',':!.aidev'],cwd=root)
assert not subprocess.check_output(['git','diff','--name-only','HEAD'],cwd=wt)
print('formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored',flush=True)
sys.exit(result.returncode)
