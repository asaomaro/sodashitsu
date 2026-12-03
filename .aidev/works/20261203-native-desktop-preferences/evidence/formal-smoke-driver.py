"""Root-owned formal aidev smoke over committed external worktree inputs."""
from pathlib import Path
import hashlib,json,os,shlex,stat,subprocess,sys,time
ROOT=Path('/workspaces/sodashiitsu-rust')
PRIVATE=ROOT/'.git/aidev-notification-fixtures/desktop-preferences-primary'
worktree=Path(sys.argv[1]).resolve(strict=True)
label,head=sys.argv[2:4]
candidate=Path(sys.argv[4]).resolve(strict=True)
result_dir=PRIVATE/('formal-'+label)
result_dir.mkdir(exist_ok=False)
manifest_path=PRIVATE/('source-freeze-'+label+'.json')
manifest=json.loads(manifest_path.read_text())
def digest(path):
 h=hashlib.sha256()
 with path.open('rb') as stream:
  for chunk in iter(lambda:stream.read(1048576),b''):h.update(chunk)
 return h.hexdigest()
def git_head(base):return subprocess.check_output(['git','rev-parse','HEAD'],cwd=base,text=True).strip()
assert git_head(ROOT)==head and git_head(worktree)==head
runtime={}
for relative in subprocess.check_output(['git','ls-files','-z','.claude/skills/aidev-docs'],cwd=ROOT).decode().split('\0'):
 if relative and (ROOT/relative).is_file():
  path=ROOT/relative
  runtime[relative]={'sha256':digest(path),'mode':stat.S_IMODE(path.stat().st_mode)}
inputs={**manifest,**runtime}
def matches(base):
 for relative,item in inputs.items():
  path=base/relative
  assert path.is_file() and digest(path)==item['sha256'] and stat.S_IMODE(path.stat().st_mode)==item['mode'],relative
 return True
assert matches(ROOT) and matches(worktree)
binaries=json.loads(candidate.with_suffix('.json').read_text())
assert set(binaries)=={'soda','sodactl','soda-desktop-assistant'}
def binaries_match():
 for name,item in binaries.items():
  path=candidate/name
  assert digest(path)==item['sha256'] and stat.S_IMODE(path.stat().st_mode)==item['mode'] and path.stat().st_size==item['bytes'],name
 return True
assert binaries_match()
config=ROOT/'.aidev/config.yml'
original=config.read_bytes();mode=stat.S_IMODE(config.stat().st_mode)
backup=result_dir/'config.before.yml';backup.write_bytes(original);backup.chmod(mode)
lines=original.decode().splitlines(keepends=True)
start=lines.index('smokeCommands:\n');end=start+1
while end<len(lines) and lines[end].startswith('  - '):end+=1
q=shlex.quote
commands=[
 'cd '+q(str(worktree))+' && ./scripts/smoke --desktop-preferences',
 'cd '+q(str(worktree))+' && /usr/bin/python3 -B scripts/smoke_desktop_connection_settings.py '+q(str(candidate/'soda'))+' '+q(str(candidate/'soda-desktop-assistant')),
 'cd '+q(str(worktree))+' && /usr/bin/python3 -B scripts/smoke_desktop_portrait.py '+q(str(candidate/'soda-desktop-assistant')),
]
selected=''.join(lines[:start+1]+['  - '+command+'\n' for command in commands]+lines[end:])
env=dict(os.environ,PYTHONDONTWRITEBYTECODE='1',PYTHONPATH='/home/asaomaro/.local/lib/python3.12/site-packages',SODA_TEST_FIXED_BIN_DIR=str(candidate),SODA_TEST_GUI_PYTHON='/usr/bin/python3',SODA_TEST_PORTRAIT_GUI_ROOT=str(ROOT/'.git/aidev-notification-fixtures/live-portrait/gui-root'),SODA_TEST_XVFB=str(ROOT/'.git/aidev-notification-fixtures/gui/usr/bin/Xvfb'),SODA_TEST_VOICE_HOME='/home/asaomaro/.local/share/sodashitsu/voice-core',SODA_TEST_APLAY=str(ROOT/'.git/aidev-notification-fixtures/reminders-primary/alsa/usr/bin/aplay'))
for name in list(env):
 if name.startswith(('SODA_DESKTOP_ACTIONS_','SODA_CONVERSATION_ACTIONS_','SODA_REMINDER_')) or name in ('SODA_SESSION','SODA_TEST_ASSET_OVERRIDE'):env.pop(name,None)
started=time.monotonic();result=None
try:
 config.write_text(selected)
 with (result_dir/'smoke.log').open('w') as output:
  result=subprocess.run(['./scripts/aidev','smoke'],cwd=ROOT,env=env,stdout=output,stderr=subprocess.STDOUT)
finally:
 config.write_bytes(original);config.chmod(mode)
 assert config.read_bytes()==backup.read_bytes() and stat.S_IMODE(config.stat().st_mode)==mode
receipt={'head':head,'worktree':str(worktree),'commands':commands,'binaries':binaries,'sourceManifestSHA256':digest(manifest_path),'sourceInputs':len(manifest),'runtimeInputs':len(runtime),'allInputsMatchBeforeAndAfter':matches(ROOT) and matches(worktree),'binariesMatchBeforeAndAfter':binaries_match(),'headsMatchBeforeAndAfter':git_head(ROOT)==head and git_head(worktree)==head,'smokeExit':result.returncode if result else None,'elapsedSeconds':round(time.monotonic()-started,3),'configRestoreSHA256':digest(config),'configRestoreMode':oct(mode),'logSHA256':digest(result_dir/'smoke.log'),'scope':'committed external worktree scripts; fixed ordinary release soda/sodactl/desktop; private namespaces/X11/D-Bus/state and ALSA file/null or FIFO; real CORE/aplay and clearly separated controlled fixtures; no product build/install/live credentials/hardware'}
(result_dir/'receipt.json').write_text(json.dumps(receipt,ensure_ascii=False,indent=2)+'\n')
print(json.dumps(receipt,ensure_ascii=False,indent=2))
assert result is not None and result.returncode==0
