from pathlib import Path
import hashlib,subprocess
root=Path(__file__).resolve().parents[4];work=Path(__file__).resolve().parent
path=root/'crates/server/src/runtime/transport.rs';original=path.read_bytes();s=original.decode()
start=s.index('async fn wait_transport_resources(');body=s.index('{',start);end=s.index('\n}\npub(super) async fn run(',body)
negative=s[:body+1]+'''
    if slots.available_permits() != CONNECTIONS || handshakes.available_permits() != HANDSHAKES {
        return Err(Error::ShutdownIncomplete);
    }
    Ok(())'''+s[end:]
command=['/home/asaomaro/.cargo/bin/cargo','test','--locked','-p','sodashitsu-server','--lib','runtime::transport::tests::shutdown_waits','--','--nocapture']
try:
 path.write_text(negative)
 result=subprocess.run(command,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
 (work/'stop-resource-negative.txt').write_bytes(result.stdout)
 assert result.returncode!=0 and b'shutdown returned before the actual TCP resource dropped' in result.stdout,result.stdout[-4000:]
finally:
 path.write_bytes(original)
 assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
result=subprocess.run(command,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
(work/'stop-resource-positive.txt').write_bytes(result.stdout)
assert result.returncode==0,result.stdout[-4000:]
print('only resource wait reverted to sampled count: rebuilt negative failed; exact bytes/SHA restored; rebuilt positive passed')
