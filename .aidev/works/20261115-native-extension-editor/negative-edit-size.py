"""Exclusive canonical->editable size guard negative; exact source restoration."""
from pathlib import Path
import hashlib,json,os,subprocess
root=Path('/workspaces/sodashiitsu-rust');work=Path(__file__).resolve().parent
source=root/'web/src/components/RegistrationEditor.vue';original=source.read_bytes()
needle=b'if(new TextEncoder().encode(pretty).length>65536)';assert original.count(needle)==1
record={'original_sha256':hashlib.sha256(original).hexdigest(),'protection':'canonical formatting stays within current raw input bound'}
env=dict(os.environ,SODA_TEST_EXTENSION_BIN=str(root/'target/release/soda-extension-fixture'),SODA_SERVER_BIN=str(root/'target/release/soda'))
build=['/home/asaomaro/.cargo/bin/cargo','build','--release','--locked','-p','sodashitsu-server','--bin','soda']
def run(args,name,environment=None):
 with (work/name).open('wb') as output:return subprocess.run(args,cwd=root,stdout=output,stderr=subprocess.STDOUT,env=environment).returncode
browser=['pnpm','--dir','web','exec','playwright','test','registrations-browser.spec.ts','--grep','one full document-sized']
try:
 source.write_bytes(original.replace(needle,b'if(false)'))
 record['negative_web_build']=run(['pnpm','--dir','web','build'],'t3-size-negative-web.txt');assert record['negative_web_build']==0
 record['negative_server_build']=run(build,'t3-size-negative-server.txt');assert record['negative_server_build']==0
 record['negative_test']=run(browser,'t3-size-negative.txt',env);assert record['negative_test']!=0
 assert b'65591' in (work/'t3-size-negative.txt').read_bytes()
finally:
 source.write_bytes(original);record['exact_bytes_restored']=source.read_bytes()==original;record['restored_sha256']=hashlib.sha256(source.read_bytes()).hexdigest()
 (work/'t3-size-negative-env.json').write_text(json.dumps(record,indent=2)+'\n')
assert record['exact_bytes_restored']
record['positive_web_build']=run(['pnpm','--dir','web','build'],'t3-build.txt');assert record['positive_web_build']==0
record['positive_server_build']=run(build,'t3-server-build.txt');assert record['positive_server_build']==0
record['positive_test']=run(browser,'t3-size-positive.txt',env)
(work/'t3-size-negative-env.json').write_text(json.dumps(record,indent=2)+'\n')
assert record['positive_test']==0
print('size guard negative failed; source bytes restored exactly; actual web/native rebuild and maximum single-entry browser passed')
