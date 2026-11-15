"""Exclusive single focus-protection mutation, rebuild native embedded UI."""
from pathlib import Path
import hashlib,json,os,subprocess
root=Path('/workspaces/sodashiitsu-rust');work=Path(__file__).resolve().parent
source=root/'web/src/components/RegistrationEditor.vue';original=source.read_bytes()
needle=b' void focusRemoved(owner,g);\n try{\n  const value=await props.client.registrationSource'
replacement=b' void owner;\n try{\n  const value=await props.client.registrationSource'
assert original.count(needle)==1
record={'original_sha256':hashlib.sha256(original).hexdigest(),'protection':'readSource rescues focus only from a removed or disabled owner'}
def run(args,name,env=None):
 with (work/name).open('wb') as output:return subprocess.run(args,cwd=root,stdout=output,stderr=subprocess.STDOUT,env=env).returncode
cargo='/home/asaomaro/.cargo/bin/cargo'
build=[cargo,'build','--release','--locked','-p','sodashitsu-server','--bin','soda']
env=dict(os.environ,SODA_TEST_EXTENSION_BIN=str(root/'target/release/soda-extension-fixture'),SODA_SERVER_BIN=str(root/'target/release/soda'))
browser=['pnpm','--dir','web','exec','playwright','test','registrations-browser.spec.ts','--grep','acknowledging a result']
try:
 source.write_bytes(original.replace(needle,replacement))
 record['negative_web_build']=run(['pnpm','--dir','web','build'],'t2-negative-web-build.txt');assert record['negative_web_build']==0
 record['negative_server_build']=run(build,'t2-negative-server-build.txt');assert record['negative_server_build']==0
 record['negative_test']=run(browser,'t2-negative-focus.txt',env);assert record['negative_test']!=0
 assert b'acknowledging a result' in (work/'t2-negative-focus.txt').read_bytes()
finally:
 source.write_bytes(original)
 record['exact_bytes_restored']=source.read_bytes()==original;record['restored_sha256']=hashlib.sha256(source.read_bytes()).hexdigest()
 (work/'t2-negative-focus-env.json').write_text(json.dumps(record,indent=2)+'\n')
assert record['exact_bytes_restored']
record['positive_web_build']=run(['pnpm','--dir','web','build'],'t2-build.txt');assert record['positive_web_build']==0
record['positive_server_build']=run(build,'t2-server-build.txt');assert record['positive_server_build']==0
browser[-1]='acknowledging a result|manual result read|loss during confirmation|connection renewal|lost reply'
record['positive_test']=run(browser,'t2-focus-positive.txt',env)
(work/'t2-negative-focus-env.json').write_text(json.dumps(record,indent=2)+'\n')
assert record['positive_test']==0
print('negative focus assertion failed; exact Vue bytes restored; web/native rebuilt; five relevant browser cases passed')
