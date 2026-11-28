import os, sys, tempfile, subprocess, time
from pathlib import Path
from contextlib import ExitStack, contextmanager
sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke_operator_requests import server, login, call, configure, setup_screen
from smoke_terminal_default_launch import outer
from smoke_terminal_tab_navigation import started
from smoke_terminal_viewer import resize
soda=str(Path(sys.argv[1]).resolve())
def git(repo,*args):
    return subprocess.run(['/usr/bin/git','-c','user.name=T','-c','user.email=t@invalid',*args],cwd=repo,check=True,stdout=subprocess.PIPE).stdout.decode().strip()
def see(tty,key,marker):
    at=len(tty.data); os.write(tty.fd,key)
    try: tty.until(marker,at,timeout=20)
    except BaseException:
        sys.stderr.write(repr(bytes(tty.data[at:]))+'\n'); raise
    return at
def running_git(pid):
    for children in Path(f'/proc/{pid}/task').glob('*/children'):
        try:
            for child in children.read_text().split():
                proc=Path('/proc')/child
                try:
                    if (proc/'exe').resolve(strict=True)==Path('/usr/bin/git').resolve(): return proc/'stat'
                except FileNotFoundError: pass
        except FileNotFoundError: pass
    return None
def wait_git(pid):
    until=time.monotonic()+5
    while time.monotonic()<until:
        proc=running_git(pid)
        if proc: return proc
        time.sleep(.01)
    raise AssertionError('Git child did not start')
@contextmanager
def blocked(repo):
    config=repo/'.git/config'; original=config.read_bytes(); config.unlink(); os.mkfifo(config,0o600)
    try: yield
    finally: config.unlink(); config.write_bytes(original)
with tempfile.TemporaryDirectory(prefix='soda-git-pending-') as tmp:
  root=Path(tmp); repo=root/'repo'; repo.mkdir(); git(repo,'init','-q'); (repo/'file').write_text('PENDING_PATCH_MARK\n'); git(repo,'add','file'); git(repo,'commit','-qm','PENDING_HISTORY_MARK')
  other=root/'other'; other.mkdir(); git(other,'init','-q'); (other/'file').write_text('OTHER\n'); git(other,'add','file'); git(other,'commit','-qm','OTHER_HISTORY_MARK')
  with server(root,observe_disconnect=True) as (url,token,process), ExitStack() as stack:
    cookie=login(url,token); created=call(url,'/api/v1/workspaces',{'cwd':str(repo),'shell':'/bin/sh'},cookie=cookie,expected=201)[1]
    ws=setup_screen(stack,url,cookie); configure(url,cookie,ws,created['workspace_id'],repo)
    pane=created['pane_id']; env={'PATH':os.defpath,'HOME':str(root),'LANG':'C.UTF-8','TERM':'xterm-256color','XDG_STATE_HOME':str(root)}
    tty,_=stack.enter_context(outer(soda,['--state-dir',str(root/'state')],root/'tui.pid',root,env)); os.write(tty.fd,b'\n'); at=started(tty,b'$'); resize(tty.fd,132,40); tty.until(('input '+pane[:8]).encode(),at,timeout=20)
    see(tty,b'\x02G',b'PENDING_HISTORY_MARK')
    with blocked(repo):
        os.write(tty.fd,b'\r'); child=wait_git(process.pid)
        at=see(tty,b'\x1b',b'PENDING_HISTORY_MARK'); time.sleep(.3)
        assert b'PENDING_PATCH_MARK' not in tty.data[at:]
    until=time.monotonic()+5
    while child.exists() and time.monotonic()<until: time.sleep(.01)
    assert not child.exists(), 'cancelled Git child did not finish'
    see(tty,b'\r',b'PENDING_PATCH_MARK'); see(tty,b'\x1b',b'PENDING_HISTORY_MARK')
    print('PASS pending actual Git HTTP cancelled by back; later current diff succeeds',flush=True)
    with blocked(repo):
        os.write(tty.fd,b'\r'); child=wait_git(process.pid)
        at=len(tty.data); tty.until(b'Git request: Rejected("file_timeout")',at,timeout=15)
        until=time.monotonic()+5
        while child.exists() and time.monotonic()<until: time.sleep(.01)
        assert not child.exists(), 'timed-out Git child was not reaped'
        print('deadline display:',repr(bytes(tty.data[at:])[-500:]),flush=True)
    see(tty,b'\x1b',b'PENDING_HISTORY_MARK')
    print('PASS actual Git HTTP deadline returned to TUI',flush=True)
    with blocked(repo):
        os.write(tty.fd,b'\r'); wait_git(process.pid); at=len(tty.data)
        configure(url,cookie,ws,created['workspace_id'],other)
        tty.until(b'Project changed; close and reopen Git',at,timeout=5)
        assert b'PENDING_PATCH_MARK' not in tty.data[at:]
    see(tty,b'\x1b',b'Project changed; close and reopen Git')
    at=see(tty,b'\x1b',('input '+pane[:8]).encode()); tty.until(b'\x1b[?25h',at,timeout=20)
    see(tty,b'\x02G',b'OTHER_HISTORY_MARK')
    print('PASS management WS project change while HTTP pending; old diff absent and new project reopens',flush=True)
