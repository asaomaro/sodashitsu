from pathlib import Path
import hashlib,subprocess,os
root=Path(__file__).resolve().parents[3];work=Path(__file__).resolve().parent
path=root/'crates/server/src/runtime/extensions/control.rs';original=path.read_bytes()
assert original.decode().count('Approve {}')==2
cmd=['/home/asaomaro/.cargo/bin/cargo','test','-p','sodashitsu-server','--features','test-support','--test','extension_controls','administrative_change_rejects_invalid_shape_origin_and_missing_live_capability_before_admission','--','--nocapture']
env=dict(os.environ,SODA_TEST_EXTENSION_BIN=str(root/'target/debug/soda-extension-fixture'))
try:
 path.write_text(original.decode().replace('Approve {}','Approve'))
 result=subprocess.run(cmd,cwd=root,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
 (work/'change-shape-negative.txt').write_bytes(result.stdout)
 assert result.returncode!=0 and b'test result: FAILED' in result.stdout,result.stdout[-2000:]
finally:
 path.write_bytes(original)
 assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
result=subprocess.run(cmd,cwd=root,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
(work/'change-shape-positive.txt').write_bytes(result.stdout)
assert result.returncode==0,result.stdout[-2000:]
print('change shape: negative failed / exact source restored / rebuilt positive passed',flush=True)
