from pathlib import Path
import hashlib,subprocess
root=Path(__file__).resolve().parents[4];work=Path(__file__).resolve().parent
path=root/'crates/server/src/runtime/extensions/registration.rs';original=path.read_bytes()
needle=b'        #[serde(deserialize_with = "canonical_workspace_id")]\n'
assert original.count(needle)==1
command=['/home/asaomaro/.cargo/bin/cargo','test','--locked','-p','sodashitsu-server','--features','test-support','--test','extension_registrations','raw_current_json_and_target_shapes','--','--nocapture']
try:
 path.write_bytes(original.replace(needle,b''))
 result=subprocess.run(command,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
 (work/'registration-uuid-negative.txt').write_bytes(result.stdout)
 assert result.returncode!=0 and b'left: 404' in result.stdout and b'right: 400' in result.stdout,result.stdout[-4000:]
finally:
 path.write_bytes(original)
 assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
result=subprocess.run(command,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
(work/'registration-uuid-positive.txt').write_bytes(result.stdout)
assert result.returncode==0,result.stdout[-4000:]
print('canonical workspace UUID field guard only reverted: rebuilt negative failed; exact bytes/SHA restored; rebuilt positive passed')
