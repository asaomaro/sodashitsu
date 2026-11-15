from pathlib import Path
import hashlib,subprocess
root=Path(__file__).resolve().parents[3];work=Path(__file__).resolve().parent
path=root/'web/src/extensions.ts';original=path.read_bytes();s=original.decode()
changes={
 'label(v,0,200)':'text(v,200)',
 'label(m.title,1,80)':'text(m.title,80)',
 'label(w.title,1,80)':'text(w.title,80)',
 "  if(args.some(arg=>arg.includes('\\0'))||args.reduce((n,arg)=>n+new TextEncoder().encode(arg).length,0)>32768)fail();\n":'',
 'if(nonempty&&values.length===0||new Set(values).size!==values.length)fail();':'',
}
for a,b in changes.items():
 assert s.count(a)==1,a
 s=s.replace(a,b)
def run(name):
 output=b''
 for cmd in [['pnpm','build'],['pnpm','exec','vitest','run','tests/extensions.test.ts']]:
  r=subprocess.run(cmd,cwd=root/'web',stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=90)
  output+=r.stdout
  if r.returncode!=0:break
 (work/name).write_bytes(output)
 return r.returncode,output
try:
 path.write_text(s)
 code,out=run('candidate-validation-negative.txt')
 assert code!=0 and b'3 failed' in out,out[-3000:]
finally:
 path.write_bytes(original)
 assert hashlib.sha256(path.read_bytes()).digest()==hashlib.sha256(original).digest()
code,out=run('candidate-validation-positive.txt')
assert code==0,out[-2000:]
print('candidate validation: rebuilt negative caught all three cases / exact restore / rebuilt positive passed')
