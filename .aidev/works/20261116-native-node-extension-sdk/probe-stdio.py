import os,subprocess,sys,tempfile
from pathlib import Path
script=Path(__file__).resolve().parent/'probe-node.mjs'
for node in sys.argv[1:]:
    with tempfile.TemporaryDirectory(prefix='soda-node-sdk-probe-') as directory:
        env={k:os.environ[k] for k in ('PATH','LANG','LC_ALL','TZ') if k in os.environ};env['HOME']=directory
        subprocess.run([node,str(script),'numbers'],env=env,cwd=directory,check=True)
        process=subprocess.Popen([node,str(script),'unref'],env=env,cwd=directory,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        try:
            # Keep stdin open after sending. Waiting must not depend on its EOF.
            process.stdin.write(b'release\n');process.stdin.flush()
            assert process.wait(timeout=3)==0
            assert process.stdout.read()==b'flushed\n'
            assert process.stderr.read()==b'ready\nreleased without destroy or process.exit\n'
            print(node+': actual open-stdin process exited after public pause + active write callback + setImmediate + socket.unref',flush=True)
        finally:
            if process.poll() is None:process.kill();process.wait(timeout=3)
            for pipe in (process.stdin,process.stdout,process.stderr):pipe.close()
