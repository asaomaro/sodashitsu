from pathlib import Path
import hashlib,subprocess,os
root=Path(__file__).resolve().parents[3];work=Path(__file__).resolve().parent
path=root/'web/src/components/ExtensionManager.vue';original=path.read_bytes();changes={
 b'function discardConfirmation(){confirmation.value=null;stage.value=\'list\';selected.value=null;candidate.value=null;log.value=null;message.value=\'\';}':b'function discardConfirmation(){}',
 b'if(usable(button??null))button!.focus();else heading.value?.focus();':b'heading.value?.focus();',
 b'    if(full){':b'    if(full||selected.value!==null){',
}
mutated=original
for a,b in changes.items():
 assert mutated.count(a)==1,a
 mutated=mutated.replace(a,b)
env=dict(os.environ,SODA_SERVER_BIN=str(root/'target/debug/soda'),SODA_TEST_EXTENSION_BIN=str(root/'target/debug/soda-extension-fixture'))
def run(name):
 out=b''
 commands=[['pnpm','--dir','web','build'],['/home/asaomaro/.cargo/bin/cargo','build','-p','sodashitsu-server','--bin','soda'],['pnpm','--dir','web','exec','playwright','test','extensions-browser.spec.ts','-g','closing an unsubmitted|returning from details|periodic observation']]
 for command in commands:
  r=subprocess.run(command,cwd=root,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=120)
  out+=r.stdout
  if r.returncode:break
 (work/name).write_bytes(out)
 return r.returncode,out
try:
 path.write_bytes(mutated)
 code,out=run('dialog-lifecycle-negative.txt')
 assert code!=0 and b'3 failed' in out,out[-3000:]
finally:
 path.write_bytes(original)
 assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
code,out=run('dialog-lifecycle-positive.txt')
assert code==0,out[-2000:]
print('dialog lifecycle: three reviewed fix-only negative failed after Vue/Rust rebuild / exact source restored / rebuilt positive passed')
