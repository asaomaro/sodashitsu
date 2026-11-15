from pathlib import Path
import hashlib,subprocess,os
root=Path(__file__).resolve().parents[3];work=Path(__file__).resolve().parent
path=root/'web/src/components/ExtensionManager.vue';original=path.read_bytes();needle=b' @keydown="keyboard"'
assert original.count(needle)==1
env=dict(os.environ,SODA_SERVER_BIN=str(root/'target/debug/soda'),SODA_TEST_EXTENSION_BIN=str(root/'target/debug/soda-extension-fixture'))
def run(name):
 out=b''
 commands=[['pnpm','--dir','web','build'],['/home/asaomaro/.cargo/bin/cargo','build','-p','sodashitsu-server','--bin','soda'],['pnpm','--dir','web','exec','playwright','test','extensions-browser.spec.ts','-g','modal traps keyboard']]
 for command in commands:
  r=subprocess.run(command,cwd=root,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=120)
  out+=r.stdout
  if r.returncode:break
 (work/name).write_bytes(out)
 return r.returncode,out
try:
 path.write_bytes(original.replace(needle,b''))
 code,out=run('dialog-focus-negative.txt')
 assert code!=0 and b'1 failed' in out,out[-3000:]
finally:
 path.write_bytes(original)
 assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
code,out=run('dialog-focus-positive.txt')
assert code==0,out[-2000:]
print('dialog focus: fix-only negative failed after Vue/Rust rebuild / exact source restored / rebuilt positive passed')
