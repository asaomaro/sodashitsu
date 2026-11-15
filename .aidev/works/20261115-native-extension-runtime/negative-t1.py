from pathlib import Path
import hashlib, subprocess
root=Path(__file__).resolve().parents[3]
work=Path(__file__).resolve().parent
cargo='/home/asaomaro/.cargo/bin/cargo'
cases=[
 ('abort-lease','crates/server/src/runtime/extensions.rs',
  'tokio::spawn(async move {\n                let _ = drain(&cleanup).await;\n            });',
  'drop(cleanup);','aborted_owner_transfers_lease'),
 ('accepted-future','crates/server/src/runtime/extensions.rs',
  'future.await.map_err(controller_error)', 'Err(Error::Closed)', 'stop_notification_keeps_polled_management_future'),
 ('auth-cleanup','crates/server/src/runtime/transport.rs',
  'let panes = shared.panes.wait_stopped().await;\n        let extensions = shared.extensions.wait_stopped().await;\n        let auth = super::finish_auth(&shared.auth, &shared.files).await;\n        panes?;\n        extensions?;\n        auth?;',
  'shared.panes.wait_stopped().await?;\n        shared.extensions.wait_stopped().await?;\n        super::finish_auth(&shared.auth, &shared.files).await?;',
  'extension_owner_failure_still_finishes_auth'),
]
for name, target, old, new, test in cases:
 path=root/target
 original=path.read_bytes()
 assert original.decode().count(old)==1,(name,'anchor')
 try:
  path.write_text(original.decode().replace(old,new))
  result=subprocess.run([cargo,'test','-p','sodashitsu-server','--lib',test,'--','--nocapture'],cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
  (work/(name+'-negative.txt')).write_bytes(result.stdout)
  assert result.returncode!=0 and b'test result: FAILED' in result.stdout,(name,result.returncode,result.stdout[-2000:])
 finally:
  path.write_bytes(original)
  assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
 result=subprocess.run([cargo,'test','-p','sodashitsu-server','--lib',test],cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
 (work/(name+'-positive.txt')).write_bytes(result.stdout)
 assert result.returncode==0,(name,result.stdout[-2000:])
 print(name, 'negative failed / exact source restored / rebuilt positive passed',flush=True)
