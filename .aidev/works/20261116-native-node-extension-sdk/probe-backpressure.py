import json,os,selectors,subprocess,sys,tempfile
from pathlib import Path
script=Path(__file__).resolve().parent/'probe-node.mjs'
for node in sys.argv[1:]:
    with tempfile.TemporaryDirectory(prefix='soda-node-sdk-pipe-') as directory:
        env={k:os.environ[k] for k in ('PATH','LANG','LC_ALL','TZ') if k in os.environ};env['HOME']=directory
        process=subprocess.Popen([node,str(script),'blocked'],env=env,cwd=directory,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        try:
            with selectors.DefaultSelector() as selector:
                selector.register(process.stderr,selectors.EVENT_READ)
                assert selector.select(3),'no timer while stdout blocked'
                report=json.loads(process.stderr.readline())
            assert report['accepted'] is False and report['timer_before_write'] is True and report['queued']==2*1024*1024
            assert process.stdout.read(2*1024*1024)==b'x'*(2*1024*1024)
            assert process.wait(timeout=3)==0
            assert process.stderr.read()==b'write callback completed\n'
            print(node+': '+json.dumps(report)+'; actual pipe drain resumed callback/process exit',flush=True)
        finally:
            if process.poll() is None:process.kill();process.wait(timeout=3)
            for pipe in (process.stdin,process.stdout,process.stderr):pipe.close()
