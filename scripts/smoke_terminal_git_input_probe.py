import os, sys, tempfile, subprocess, time
from pathlib import Path
from contextlib import ExitStack
sys.path.insert(0,str(Path(__file__).resolve().parent))
from smoke_operator_requests import server, login, call, configure, setup_screen
from terminal_git_readiness import outer, ready
from smoke_terminal_tab_navigation import started
from smoke_terminal_input import INNER
from smoke_terminal_viewer import resize
soda=str(Path(sys.argv[1]).resolve())
def git(repo,*args): subprocess.run(['/usr/bin/git','-c','user.name=T','-c','user.email=t@invalid',*args],cwd=repo,check=True,stdout=subprocess.PIPE)
def see(tty,key,marker):
    at=len(tty.data); os.write(tty.fd,key); tty.until(marker,at,timeout=20); return at
with tempfile.TemporaryDirectory(prefix='soda-git-input-') as tmp:
  root=Path(tmp); repo=root/'repo'; repo.mkdir(); git(repo,'init','-q'); (repo/'file').write_text('INPUT_DIFF_MARK\n'); git(repo,'add','file'); git(repo,'commit','-qm','INPUT_COMMIT_MARK')
  received=root/'received'; probe=root/'probe'; probe.write_text(INNER.replace('os.open("received",',f'os.open({str(received)!r},')); probe.chmod(0o700)
  with server(root) as (url,token), ExitStack() as stack:
    cookie=login(url,token); created=call(url,'/api/v1/workspaces',{'cwd':str(repo),'shell':str(probe)},cookie=cookie,expected=201)[1]
    ws=setup_screen(stack,url,cookie); configure(url,cookie,ws,created['workspace_id'],repo); pane=created['pane_id']
    env={'PATH':os.defpath,'HOME':str(root),'LANG':'C.UTF-8','TERM':'xterm-256color','XDG_STATE_HOME':str(root)}
    tty,_=stack.enter_context(outer(soda,['--state-dir',str(root/'state')],root/'tui.pid',root,env,origin=url)); os.write(tty.fd,b'\n'); at=started(tty,b'INPUT_READY'); baseline=ready(tty,pane,132,40,received=received)
    see(tty,b'\x02G',b'INPUT_COMMIT_MARK'); assert received.read_bytes()==baseline
    see(tty,b'\r',b'INPUT_DIFF_MARK'); os.write(tty.fd,b'\x1b[200~PASTE_LEAK\x1b[201~\x1b[<64;20;10M'); see(tty,b'\x1b',b'INPUT_COMMIT_MARK')
    assert received.read_bytes()==baseline,repr(received.read_bytes())
    at=see(tty,b'\x1b',('input '+pane[:8]).encode()); tty.until(b'\x1b[?25h',at,timeout=20); time.sleep(1)
    os.write(tty.fd,b'AFTER_GIT_MARK'); deadline=time.monotonic()+5
    while received.read_bytes()!=baseline+b'AFTER_GIT_MARK' and time.monotonic()<deadline: time.sleep(.01)
    assert received.read_bytes()==baseline+b'AFTER_GIT_MARK',repr(received.read_bytes())
    print('PASS raw PTY received zero Git keys/paste/wheel; after close received exact marker',flush=True)
