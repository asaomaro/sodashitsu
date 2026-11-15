from pathlib import Path
import hashlib, subprocess
root=Path(__file__).resolve().parents[4]; work=Path(__file__).resolve().parent
path=root/'crates/extension-host/src/store/edit.rs'; original=path.read_bytes()
needle=b'\n        | Kind::Io(std::io::ErrorKind::NotADirectory)'
assert original.count(needle)==1
cmd=['/home/asaomaro/.cargo/bin/cargo','test','-p','sodashitsu-extension-host','--all-features','--test','config_edit','invalid_unsafe_and_nonregular_current_sources_are_never_replaced','--','--nocapture']
try:
 path.write_bytes(original.replace(needle,b''))
 result=subprocess.run(cmd,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
 (work/'config-symlink-negative.txt').write_bytes(result.stdout)
 assert result.returncode!=0 and b'failed: soda-link' in result.stdout,result.stdout[-3000:]
finally:
 path.write_bytes(original)
 assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
result=subprocess.run(cmd,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
(work/'config-symlink-positive.txt').write_bytes(result.stdout)
assert result.returncode==0,result.stdout[-3000:]
print('fix-only symlink classification negative failed; exact bytes/SHA restored; rebuilt positive passed')
