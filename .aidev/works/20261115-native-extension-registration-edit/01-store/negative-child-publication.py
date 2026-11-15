from pathlib import Path
import hashlib,subprocess
root=Path(__file__).resolve().parents[4];work=Path(__file__).resolve().parent
path=root/'crates/persist/src/file.rs';original=path.read_bytes();s=original.decode()
needle='''        };
        context.ensure_live()?;
        let meta = descriptor_metadata(&file)?;'''
assert s.count(needle)==1
s=s.replace(needle,'''        };
        // Negative control: rediscover the public name instead of retaining our FD.
        let file = if created { open_relative(context, &parent.file, name, flags)? } else { file };
        context.ensure_live()?;
        let meta = descriptor_metadata(&file)?;''')
assert s.count('RenameFlags::RENAME_NOREPLACE')==1
s=s.replace('RenameFlags::RENAME_NOREPLACE','RenameFlags::empty()')
cmd=['/home/asaomaro/.cargo/bin/cargo','test','-p','sodashitsu-persist','--features','io','--lib','child_publication','--','--nocapture']
try:
 path.write_text(s)
 r=subprocess.run(cmd,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
 (work/'child-publication-negative.txt').write_bytes(r.stdout)
 assert r.returncode!=0 and b'2 failed' in r.stdout,r.stdout[-3000:]
finally:
 path.write_bytes(original)
 assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
r=subprocess.run(cmd,cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
(work/'child-publication-positive.txt').write_bytes(r.stdout)
assert r.returncode==0,r.stdout[-3000:]
print('child publication: two fix-only negative cases failed / exact source restored / rebuilt positive passed')
