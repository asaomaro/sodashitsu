import os, sys, tempfile, subprocess, time
from pathlib import Path
from contextlib import ExitStack
sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke_operator_requests import server, login, call, configure, setup_screen
from smoke_terminal_default_launch import outer, pane_run
from smoke_terminal_tab_navigation import started
from smoke_terminal_cycle import edit
from smoke_terminal_viewer import resize
soda=str(Path(sys.argv[1]).resolve())
def git(repo,*args):
    return subprocess.run(['git','-c','user.name=T','-c','user.email=t@invalid',*args],cwd=repo,check=True,stdout=subprocess.PIPE).stdout.decode().strip()
def see(tty,key,marker):
    at=len(tty.data); os.write(tty.fd,key)
    try: tty.until(marker,at,timeout=20)
    except BaseException:
        sys.stderr.write(repr(bytes(tty.data[at:]))+'\n'); raise
    return at
with tempfile.TemporaryDirectory(prefix='soda-git-run-') as tmp:
  root=Path(tmp); repo=root/'repo'; repo.mkdir(); git(repo,'init','-q'); (repo/'file').write_text('RUN_COMMIT\n'); git(repo,'add','file'); git(repo,'commit','-qm','RUN_COMMIT')
  with server(root) as (url,token), ExitStack() as stack:
    cookie=login(url,token); created=call(url,'/api/v1/workspaces',{'cwd':str(repo),'shell':'/bin/sh'},cookie=cookie,expected=201)[1]
    ws=setup_screen(stack,url,cookie); configure(url,cookie,ws,created['workspace_id'],repo)
    edit(url,cookie,{'op':'add_tab','workspace_id':created['workspace_id'],'cwd':str(repo),'shell':'/bin/sh'})
    edit(url,cookie,{'op':'focus_pane','pane_id':created['pane_id']})
    pane=created['pane_id']; old=pane_run(url,cookie,pane)
    env={'PATH':os.defpath,'HOME':str(root),'LANG':'C.UTF-8','TERM':'xterm-256color','XDG_STATE_HOME':str(root)}
    tty,_=stack.enter_context(outer(soda,['--state-dir',str(root/'state')],root/'tui.pid',root,env)); os.write(tty.fd,b'\n'); at=started(tty,b'$'); resize(tty.fd,132,40); tty.until(('input '+pane[:8]).encode(),at,timeout=20)
    see(tty,b'\x02G',b'RUN_COMMIT')
    os.write(tty.fd,b'\x1b[200~echo RUN_LEAKED\x1b[201~\x1b[<64;20;10M')
    call(url,f'/api/v1/panes/{pane}/stop',cookie=cookie,method='POST',connection=ws.connection,run=old)
    call(url,f'/api/v1/panes/{pane}/start',cookie=cookie,method='POST')
    new=pane_run(url,cookie,pane); assert new != old
    time.sleep(.5)
    os.write(tty.fd,b'\x1b'); time.sleep(.5)
    at=see(tty,b'\x02n',b'input '); tty.until(b'\x1b[?25h',at,timeout=20); time.sleep(.5)
    at=see(tty,b'\x02p',('input '+pane[:8]).encode()); tty.until(b'\x1b[?25h',at,timeout=20)
    time.sleep(1)
    see(tty,b"printf 'RUN_NEW_%s\\n' MARKER\r",b'RUN_NEW_MARKER')
    assert b'RUN_LEAKED' not in tty.data
    assert pane_run(url,cookie,pane)==new
    print('PASS run changed; reselected existing tab; current drawing and input restored; paste isolated')
