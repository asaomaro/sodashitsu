from pathlib import Path
import os,subprocess,json,hashlib,sys
root=Path('/workspaces/sodashiitsu-rust')
primary=root/'.git/aidev-notification-fixtures/tui-scrollback-primary'
label=sys.argv[1] if len(sys.argv)>1 else 'r1'
out=primary/('terminal-probe-'+label);out.mkdir(exist_ok=False)
prefix=root/'.git/aidev-notification-fixtures/tui-images-primary/extracted/usr'
env=dict(os.environ)
env.update(SODA_TEST_XVFB=str(root/'.git/aidev-notification-fixtures/gui/usr/bin/Xvfb'),SODA_TEST_SCROLLBACK_PROBE_LOGDIR=str(out),TERMINFO=str(prefix/'share/terminfo'),PYTHONDONTWRITEBYTECODE='1',PYTHONPATH='/home/asaomaro/.local/lib/python3.12/site-packages')
if label=='r2':env['SODA_TEST_SCROLLBACK_PROBE_SEED']='1'
if label in ('r3','r4'):env['SODA_TEST_SCROLLBACK_PROBE_DENY']='1'
import shutil
shutil.copy2(primary/'terminal-probe.py',out/'driver.py')
shutil.copy2(__file__,out/'runner.py')
argv=['/usr/bin/python3',str(primary/'terminal-probe.py'),str(prefix/'bin/kitty')]
with (out/'run.log').open('wb') as log:r=subprocess.run(argv,cwd=root,env=env,stdout=log,stderr=subprocess.STDOUT)
(out/'run.exit').write_text(str(r.returncode)+'\n')
(out/'command.json').write_text(json.dumps({'argv':argv,'exit':r.returncode,'driver_sha256':hashlib.sha256((primary/'terminal-probe.py').read_bytes()).hexdigest(),'product_started':False},indent=2)+'\n')
print((out/'run.log').read_text(),flush=True)
sys.exit(r.returncode)
