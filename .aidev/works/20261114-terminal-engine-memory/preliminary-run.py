from pathlib import Path
import subprocess,select,sys,json,time,importlib.util,hashlib
root=Path('/workspaces/sodashiitsu-rust');w=root/'.aidev/works/20261114-terminal-engine-memory';spec=importlib.util.spec_from_file_location('sample',root/'tools/perf/sample_linux.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);results=[]
for n in [1,32]:
 for impl,cmd in [('reference',['node','--expose-gc','/tmp/soda-engine-memory-node.mjs',str(n)]),('candidate',[str(root/'target/release/soda-engine-memory-probe'),str(n)])]:
  p=subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True);r={'implementation':impl,'panes':n,'command':cmd,'gc':'two explicit full GCs before readiness' if impl=='reference' else 'not applicable'}
  try:
   if not select.select([p.stdout],[],[],45)[0]:raise RuntimeError('readiness timeout')
   ready=p.stdout.readline().strip();r['ready']=ready
   if not ready.startswith('READY '):raise RuntimeError('readiness failed '+p.stderr.read())
   r['measurement']=m.collect([p.pid],count=3,interval=.05,warmup=.1)
   p.communicate(input='exit\n',timeout=10);r['exit']=p.returncode
  except Exception as e:r['failure']=str(e)
  finally:
   if p.poll() is None:p.kill();p.communicate()
  results.append(r);(w/'preliminary-memory.json').write_text(json.dumps({'note':'research probe only; not formal performance; Mirror6 only; finite candidate includes journal','results':results},indent=2)+'\n')
  print(impl,n,r.get('ready'),[round(s['memoryBytes']/1048576,2) for s in r.get('measurement',{}).get('trial',{}).get('samples',[])],r.get('failure'),flush=True)
