from pathlib import Path
import hashlib,subprocess,os
root=Path(__file__).resolve().parents[3];work=Path(__file__).resolve().parent
path=root/'crates/server/src/runtime/extensions.rs';original=path.read_bytes()
needle='        ControllerError::Busy\n        | ControllerError::Check(\n            sodashitsu_extension_host::controller::reconcile::CheckError::WritePending,\n        ) => Error::Busy,'
assert original.decode().count(needle)==1
cmd=['/home/asaomaro/.cargo/bin/cargo','test','-p','sodashitsu-server','--features','test-support','--test','extension_controls','a_known_operation_survives_an_unread_http_reply_and_a_closed_screen_until_real_io_finishes','--','--nocapture']
env=dict(os.environ,SODA_TEST_EXTENSION_BIN=str(root/'target/debug/soda-extension-fixture'))
try:
 path.write_text(original.decode().replace(needle,'        ControllerError::Busy => Error::Busy,'))
 result=subprocess.run(cmd,cwd=root,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
 (work/'pending-write-negative.txt').write_bytes(result.stdout)
 assert result.returncode!=0 and b'test result: FAILED' in result.stdout,result.stdout[-2000:]
finally:
 path.write_bytes(original)
 assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
result=subprocess.run(cmd,cwd=root,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
(work/'pending-write-positive.txt').write_bytes(result.stdout)
assert result.returncode==0,result.stdout[-2000:]
print('pending write: negative failed / exact source restored / rebuilt positive passed',flush=True)
