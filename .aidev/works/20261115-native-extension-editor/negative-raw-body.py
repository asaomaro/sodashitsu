"""Exclusive one-change negative control, actual build, exact-byte restoration."""
from pathlib import Path
import hashlib,json,subprocess
root=Path('/workspaces/sodashiitsu-rust');work=Path(__file__).resolve().parent
source=root/'web/src/registrations.ts';original=source.read_bytes()
old=b"+e.raw)+'}}'";new=b"+JSON.stringify(parseJSON(e.raw,65536)))+'}}'"
assert original.count(old)==1
record={'original_sha256':hashlib.sha256(original).hexdigest(),'protection':'preserve raw entry tokens for native validation'}
def run(args,name):
 with (work/name).open('wb') as output:
  return subprocess.run(args,cwd=root,stdout=output,stderr=subprocess.STDOUT).returncode
try:
 source.write_bytes(original.replace(old,new))
 record['negative_build']=run(['pnpm','--dir','web','build'],'t1-negative-build.txt')
 assert record['negative_build']==0
 record['negative_test']=run(['pnpm','--dir','web','exec','vitest','run','tests/registrations.test.ts','-t','preserves exact duplicate keys'],'t1-negative-raw.txt')
 assert record['negative_test']!=0
 assert b'preserves exact duplicate keys' in (work/'t1-negative-raw.txt').read_bytes()
finally:
 source.write_bytes(original)
 record['restored_sha256']=hashlib.sha256(source.read_bytes()).hexdigest()
 record['exact_bytes_restored']=source.read_bytes()==original
 (work/'t1-negative-env.json').write_text(json.dumps(record,indent=2)+'\n')
assert record['exact_bytes_restored']
record['positive_build']=run(['pnpm','--dir','web','build'],'t1-build.txt');assert record['positive_build']==0
record['positive_test']=run(['pnpm','--dir','web','test'],'t1-tests.txt')
(work/'t1-negative-env.json').write_text(json.dumps(record,indent=2)+'\n')
assert record['positive_test']==0
print('negative failed at raw-preservation assertion; exact source restored; actual rebuild and all frontend tests passed')
