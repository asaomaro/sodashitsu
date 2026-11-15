from pathlib import Path
import hashlib,subprocess
root=Path(__file__).resolve().parents[4];work=Path(__file__).resolve().parent
path=root/'crates/server/src/runtime/extensions.rs';original=path.read_bytes()
needle=b' | Operation::RegistrationRead(_)'
assert original.count(needle)==1
command=['/home/asaomaro/.cargo/bin/cargo','test','-p','sodashitsu-server','--lib','runtime::extensions::tests::registration::registration_read_never_publishes','--','--nocapture']
try:
 path.write_bytes(original.replace(needle,b''))
 result=subprocess.run(command,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
 (work/'registration-read-negative.txt').write_bytes(result.stdout)
 assert result.returncode!=0 and b'registration read published the unnotified workspace' in result.stdout,result.stdout[-3000:]
finally:
 path.write_bytes(original)
 assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
result=subprocess.run(command,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
(work/'registration-read-positive.txt').write_bytes(result.stdout)
assert result.returncode==0,result.stdout[-3000:]
print('read-side publish guard only reverted: rebuilt negative failed; exact bytes/SHA restored; rebuilt positive passed')
