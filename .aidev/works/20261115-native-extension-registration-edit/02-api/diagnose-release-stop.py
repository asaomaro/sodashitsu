from pathlib import Path
import subprocess,os,hashlib,json
work=Path(__file__).resolve().parent
external=Path('/tmp/soda-native-live-external-omw5fkrr/worktree')
assert subprocess.check_output(['git','status','--porcelain'],cwd=external)==b''
transport=external/'crates/server/src/runtime/transport.rs'
extensions=external/'crates/server/src/runtime/extensions.rs'
originals={path:path.read_bytes() for path in [transport,extensions]}
s=originals[transport].decode()
needle='''        panes?;
        extensions?;
        auth?;'''
assert s.count(needle)==1
s=s.replace(needle,'''        if let Err(error)=&panes { eprintln!("STOP-DIAG panes {error:?}"); }
        if let Err(error)=&extensions { eprintln!("STOP-DIAG extensions {error:?}"); }
        if let Err(error)=&auth { eprintln!("STOP-DIAG auth {error:?}"); }
        panes?;
        extensions?;
        auth?;''')
needle='''            return Err(Error::ShutdownIncomplete);
        }
        if shared.clients.status()'''
assert s.count(needle)==1
s=s.replace(needle,'''            eprintln!("STOP-DIAG resource slots={} handshakes={}",slots.available_permits(),handshakes.available_permits());
            return Err(Error::ShutdownIncomplete);
        }
        if shared.clients.status()''')
t=originals[extensions].decode()
needle='''                Err(Error::ShutdownIncomplete)
            };'''
assert t.count(needle)==1
t=t.replace(needle,'''                eprintln!("STOP-DIAG extension report complete={} write={}",report.complete,report.write.is_some());
                Err(Error::ShutdownIncomplete)
            };''')
env=os.environ.copy();env['CARGO_TARGET_DIR']=str(external/'target');env['SODA_TEST_EXTENSION_BIN']=str(external/'target/release/soda-extension-fixture')
try:
 transport.write_text(s);extensions.write_text(t)
 for n in range(1,4):
  result=subprocess.run(['/home/asaomaro/.cargo/bin/cargo','test','--release','--locked','-p','sodashitsu-server','--features','test-support','--test','extension_registrations','--','--nocapture'],cwd=external,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=120)
  (work/f'stop-diagnostic-r{n}.txt').write_bytes(result.stdout)
  print(f'diagnostic round {n}: exit {result.returncode}',flush=True)
  if result.returncode!=0: break
finally:
 for path,original in originals.items():
  path.write_bytes(original)
  assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
 assert subprocess.check_output(['git','status','--porcelain'],cwd=external)==b''
 (work/'stop-diagnostic-restored.json').write_text(json.dumps({str(p.relative_to(external)):hashlib.sha256(v).hexdigest() for p,v in originals.items()},indent=2)+'\n')
print('diagnostic source bytes/SHA restored; external worktree clean',flush=True)
