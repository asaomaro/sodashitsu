import os, sys, tempfile, subprocess, hashlib
from pathlib import Path
from contextlib import ExitStack
sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke_operator_requests import server, login, call, configure, setup_screen
from smoke_terminal_default_launch import outer
from smoke_terminal_tab_navigation import started
from smoke_terminal_viewer import resize
soda=str(Path(sys.argv[1]).resolve())
def run(path,*args):
    return subprocess.run(['git','-c','user.name=T','-c','user.email=t@invalid',*args],cwd=path,check=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE).stdout.decode().strip()
def snapshot(repo):
    files = {str(p.relative_to(repo)): hashlib.sha256(p.read_bytes()).hexdigest()
             for p in repo.rglob('*') if p.is_file() and '.git' not in p.relative_to(repo).parts}
    return (run(repo, 'status', '--porcelain=v1'), run(repo, 'show-ref'),
            (repo / '.git/index').read_bytes(), files)

def see(tty,key,marker):
    at=len(tty.data); os.write(tty.fd,key)
    try:
        tty.until(marker,at,timeout=20)
        return at
    except BaseException:
        sys.stderr.write(repr(bytes(tty.data[at:])) + '\n')
        raise
with tempfile.TemporaryDirectory(prefix='soda-git-t3-') as tmp:
    root=Path(tmp); repo=root/'repo'; repo.mkdir()
    scoped=os.environ.get('SODA_GIT_PROJECT_SUBDIR') == '1'; project=repo/'subset' if scoped else repo
    if scoped: project.mkdir()
    prefix='subset/' if scoped else ''
    run(repo,'init','-q','-b','master'); (project/'file').write_text('base\n'); run(repo,'add',prefix+'file'); run(repo,'commit','-qm','base')
    run(repo,'checkout','-qb','side'); (project/'side').write_text('side\n');
    if scoped: (repo/'OUTSIDE_COMMITTED_MARK').write_text('OUTSIDE_COMMITTED_MARK\n')
    run(repo,'add',prefix+'side');
    if scoped: run(repo,'add','OUTSIDE_COMMITTED_MARK')
    run(repo,'commit','-qm','side')
    run(repo,'checkout','-q','master'); (project/'main').write_text('main\n'); run(repo,'add',prefix+'main'); run(repo,'commit','-qm','main'); run(repo,'merge','--no-ff','-qm','MERGE_MARK','side')
    merge=run(repo,'rev-parse','HEAD'); parents=run(repo,'show','-s','--format=%P','HEAD'); run(repo,'rm','-q',prefix+'file'); (project/'file').write_text('UNTRACKED_MARK\n')
    if scoped: (repo/'OUTSIDE_UNTRACKED_MARK').write_text('OUTSIDE_UNTRACKED_MARK\n')
    before=snapshot(repo)
    with server(root) as (url,token):
      cookie=login(url,token); created=call(url,'/api/v1/workspaces',{'cwd':str(repo),'shell':'/bin/sh'},cookie=cookie,expected=201)[1]
      with ExitStack() as stack:
        ws=setup_screen(stack,url,cookie); configure(url,cookie,ws,created['workspace_id'],project)
        env={'PATH':os.defpath,'HOME':str(root),'LANG':'C.UTF-8','TERM':'xterm-256color','XDG_STATE_HOME':str(root)}
        tty,_=stack.enter_context(outer(soda,['--state-dir',str(root/'state')],root/'tui.pid',root,env)); os.write(tty.fd,b'\n'); at=started(tty,b'$'); resize(tty.fd,int(os.environ.get('SODA_GIT_TTY_COLS', '132')),int(os.environ.get('SODA_GIT_TTY_ROWS', '40'))); tty.until(('input '+created['pane_id'][:8]).encode(),at,timeout=20)
        git_start=len(tty.data); see(tty,b'\x02G',merge.encode()); tty.until(b'MERGE_MARK',0,timeout=20)
        for i in range(7): see(tty,b'\x1b[C',b'Git')
        tty.until(parents.split()[-1].encode(), 0, timeout=20)
        see(tty,b'\r',b'+side')
        see(tty,b'\x1b',b'MERGE_MARK')
        for i in range(7): see(tty,b'\x1b[D',b'Git')
        tty.until(merge.encode(),0,timeout=20)
        see(tty,b'c',b'D  file'); tty.until(b'?? file',0,timeout=20)
        see(tty,b'\r',b'-base')
        see(tty,b'\x1b',b'D  file'); see(tty,b'\x1b[B',b'> ?? file')
        see(tty,b'\r',b'UNTRACKED_MARK')
        if scoped:
            visible=bytes(tty.data[git_start:]); assert b'OUTSIDE_COMMITTED_MARK' not in visible and b'OUTSIDE_UNTRACKED_MARK' not in visible
            assert b'subset/file' not in visible and b'D  file' in visible
        os.write(tty.fd,b'\x1b[200~echo T3_LEAKED\x1b[201~'); see(tty,b'\x1b',b'?? file'); restored = see(tty,b'\x1b',('input '+created['pane_id'][:8]).encode()); tty.until(b'\x1b[?25h',restored,timeout=20)
        see(tty,b"printf 'T3_OK_%s\\n' RETURNED\r",b'T3_OK_RETURNED'); assert b'T3_LEAKED' not in tty.data
        after=snapshot(repo)
        assert before == after, 'Git state changed during read-only viewing'
        print('PASS merge/parents, history selection, worktree diff, paste isolation, same pane restored' + ('; partial project excluded outside files' if scoped else ''))
