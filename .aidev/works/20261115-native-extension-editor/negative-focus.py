"""Exclusive, separate single-protection negatives; rebuild native embedded UI."""
from pathlib import Path
import hashlib,json,os,subprocess
root=Path('/workspaces/sodashiitsu-rust');work=Path(__file__).resolve().parent
source=root/'web/src/components/RegistrationEditor.vue';original=source.read_bytes()
record={'original_sha256':hashlib.sha256(original).hexdigest(),'negatives':[]}
cargo='/home/asaomaro/.cargo/bin/cargo'
build=[cargo,'build','--release','--locked','-p','sodashitsu-server','--bin','soda']
env=dict(os.environ,SODA_TEST_EXTENSION_BIN=str(root/'target/release/soda-extension-fixture'),SODA_SERVER_BIN=str(root/'target/release/soda'))
def save(): (work/'t2-negative-focus-env.json').write_text(json.dumps(record,indent=2)+'\n')
def run(args,name,environment=None):
 with (work/name).open('wb') as output:return subprocess.run(args,cwd=root,stdout=output,stderr=subprocess.STDOUT,env=environment).returncode
browser=['pnpm','--dir','web','exec','playwright','test','registrations-browser.spec.ts','--grep']
protections=[
 ('removed-owner',b' void focusRemoved(owner,g);\n try{\n  const value=await props.client.registrationSource',b' void owner;\n try{\n  const value=await props.client.registrationSource','acknowledging a result'),
 ('manual-aria',b':aria-disabled="!ready||loading||observed.sending"',b':disabled="!ready||loading||observed.sending"','manual result read'),
]
try:
 for label,needle,replacement,grep in protections:
  item={'protection':label};record['negatives'].append(item);assert original.count(needle)==1
  try:
   source.write_bytes(original.replace(needle,replacement))
   item['web_build']=run(['pnpm','--dir','web','build'],f't2-negative-{label}-web.txt');assert item['web_build']==0
   item['server_build']=run(build,f't2-negative-{label}-server.txt');assert item['server_build']==0
   item['test']=run(browser+[grep],f't2-negative-{label}.txt',env);assert item['test']!=0
   assert grep.encode() in (work/f't2-negative-{label}.txt').read_bytes()
  finally:
   source.write_bytes(original)
   item['exact_bytes_restored']=source.read_bytes()==original;item['restored_sha256']=hashlib.sha256(source.read_bytes()).hexdigest();save()
  assert item['exact_bytes_restored']
finally:
 source.write_bytes(original);record['final_source_exact']=source.read_bytes()==original;save()
record['positive_web_build']=run(['pnpm','--dir','web','build'],'t2-build.txt');assert record['positive_web_build']==0
record['positive_server_build']=run(build,'t2-server-build.txt');assert record['positive_server_build']==0
record['positive_test']=run(browser+['acknowledging a result|manual result read|loss during confirmation|connection renewal|lost reply'],'t2-focus-positive.txt',env);save()
assert record['positive_test']==0
print('two single-protection negatives failed; exact Vue bytes restored; web/native rebuilt; five relevant browser cases passed')
