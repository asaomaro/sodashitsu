from pathlib import Path
import hashlib,subprocess
root=Path(__file__).resolve().parents[3];work=Path(__file__).resolve().parent
path=root/'crates/server/tests/terminal_stream.rs';original=path.read_bytes()
needle=b'    current.until("normal", "RED").await;\n'
assert original.count(needle)==1
cmd=['/home/asaomaro/.cargo/bin/cargo','test','-p','sodashitsu-server','--features','test-support','--test','terminal_stream','native_restart_keeps_uuid_but_rejects_old_connection_and_run_without_adopting_a_child','--','--nocapture']
try:
 path.write_bytes(original.replace(needle,b''))
 result=subprocess.run(cmd,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
 (work/'stream-readiness-negative.txt').write_bytes(result.stdout)
 assert result.returncode!=0 and b'stream event timeout' in result.stdout,result.stdout[-2000:]
finally:
 path.write_bytes(original)
 assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
result=subprocess.run(cmd,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
(work/'stream-readiness-positive.txt').write_bytes(result.stdout)
assert result.returncode==0,result.stdout[-2000:]
print('readiness: negative failed / exact source restored / rebuilt positive passed',flush=True)
