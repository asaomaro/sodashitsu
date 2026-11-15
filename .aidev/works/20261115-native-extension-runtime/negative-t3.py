from pathlib import Path
import hashlib,subprocess,os
root=Path(__file__).resolve().parents[3];work=Path(__file__).resolve().parent
path=root/'crates/server/src/runtime/extensions.rs'
cargo='/home/asaomaro/.cargo/bin/cargo'
env=dict(os.environ,SODA_TEST_EXTENSION_BIN=str(root/'target/debug/soda-extension-fixture'))
cases=[('log-observation','!matches!(&job.operation, Operation::Log(_)) && ','','log_observation_does_not_reload'),('non-utf8-diagnostic','problem.path.to_string_lossy()','problem.path','non_utf8_state_directory_reports')]
for name,old,new,test in cases:
 original=path.read_bytes();assert original.decode().count(old)==1
 try:
  path.write_text(original.decode().replace(old,new))
  result=subprocess.run([cargo,'test','-p','sodashitsu-server','--features','test-support','--test','extension_runtime',test,'--','--nocapture'],cwd=root,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
  (work/(name+'-negative.txt')).write_bytes(result.stdout)
  assert result.returncode!=0 and b'test result: FAILED' in result.stdout,(name,result.stdout[-2000:])
 finally:
  path.write_bytes(original)
  assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
 result=subprocess.run([cargo,'test','-p','sodashitsu-server','--features','test-support','--test','extension_runtime',test],cwd=root,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
 (work/(name+'-positive.txt')).write_bytes(result.stdout)
 assert result.returncode==0,(name,result.stdout[-2000:])
 print(name,'negative failed / exact source restored / rebuilt positive passed',flush=True)
