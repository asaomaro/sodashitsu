"""Standalone Kitty feasibility probe; never starts Sodashitsu."""
from pathlib import Path
from contextlib import ExitStack
import json, os, secrets, subprocess, sys, tempfile
ROOT=Path('/workspaces/sodashiitsu-rust')
sys.path.insert(0,str(ROOT/'scripts'))
from smoke_desktop_webview_ime import run_isolated_ime
from smoke_terminal_clipboard import x11, terminate
from smoke_terminal_inline_images import terminal_environment
from smoke_terminal_viewer import fixture

CHILD=r'''
import base64,json,os,re,select,sys,termios,time,tty
from pathlib import Path
root=Path(sys.argv[1]); payload=sys.argv[2]
modes=[9,1000,1001,1002,1003,1005,1006,1015,1016]
original=termios.tcgetattr(0); result={'product_started':False}
def query():
    os.write(1,b''.join(f'\x1b[?{n}$p'.encode() for n in modes))
    raw=b''; deadline=time.monotonic()+2
    while time.monotonic()<deadline:
        ready,_,_=select.select([0],[],[],max(0,deadline-time.monotonic()))
        if not ready: break
        raw+=os.read(0,4096)
        values={int(n):int(v) for n,v in re.findall(rb'\x1b\[\?(\d+);(\d+)\$y',raw)}
        if len(values)==len(modes): break
    return {str(n):v for n,v in values.items()}
try:
    tty.setraw(0)
    if sys.argv[3]=='1': os.write(1,b'\x1b[?1003h\x1b[?1016h')
    before=query(); result['before']=before
    assert before['1002']==2 and before['1006']==2,before
    os.write(1,b'\x1b[?1002h\x1b[?1006h')
    enabled=query(); result['enabled']=enabled
    assert enabled['1002']==1 and enabled['1006']==1,enabled
    os.write(1,b'\x1b]52;c;'+base64.b64encode(payload.encode())+b'\x07')
    result['after_copy_barrier']=query()
    (root/'ready').touch()
    deadline=time.monotonic()+10
    while not (root/'finish').exists():
        assert time.monotonic()<deadline,'parent clipboard deadline'
        time.sleep(.01)
finally:
    for n,v in before.items():
        if v in (1,2): os.write(1,f'\x1b[?{n}l'.encode())
    for n,v in before.items():
        if v==1: os.write(1,f'\x1b[?{n}h'.encode())
    try: result['after']=query()
    finally: termios.tcsetattr(0,termios.TCSANOW,original)
    result['termios_restored']=termios.tcgetattr(0)==original
    (root/'result.json').write_text(json.dumps(result,indent=2)+'\n')
'''

def main(kitty):
    evidence=Path(os.environ['SODA_TEST_SCROLLBACK_PROBE_LOGDIR'])
    evidence.mkdir(parents=True,exist_ok=True)
    (evidence/'child.py').write_text(CHILD)
    payload='scrollback-probe-日本語-e\u0301-'+secrets.token_hex(8)
    denied=os.environ.get('SODA_TEST_SCROLLBACK_PROBE_DENY')=='1'
    seed='unchanged-clipboard-'+secrets.token_hex(8)
    expected=(seed if denied else payload).encode()
    with tempfile.TemporaryDirectory(prefix='soda-scrollback-probe-') as tmp, ExitStack() as stack:
        root=Path(tmp); display_root=root/'display'; display_root.mkdir()
        display=stack.enter_context(x11(display_root,screen='800x600x24'))
        env=terminal_environment(display,root,TMPDIR=str(root))
        if denied:
            subprocess.run(['xclip','-selection','clipboard','-in'],input=seed.encode(),env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=2,check=True)
        args=[str(kitty),'--config','NONE','-o','linux_display_server=x11','-o','confirm_os_window_close=0','-o',('clipboard_control=read-clipboard' if denied else 'clipboard_control=write-clipboard'),'--hold','/usr/bin/python3',str(evidence/'child.py'),str(root),payload,os.environ.get('SODA_TEST_SCROLLBACK_PROBE_SEED','0')]
        with (evidence/'kitty.log').open('wb') as log:
            proc=subprocess.Popen(args,cwd=root,env=env,stdout=log,stderr=log)
            stack.callback(terminate,proc)
            fixture.until(lambda:(root/'ready').exists(),timeout=10)
            copied=b''
            def clipboard_matches():
                nonlocal copied
                r=subprocess.run(['xclip','-selection','clipboard','-out'],env=env,capture_output=True,timeout=2)
                copied=r.stdout
                return r.returncode==0 and copied==expected
            fixture.until(clipboard_matches,timeout=5)
            (root/'finish').touch()
            fixture.until(lambda:(root/'result.json').exists(),timeout=5)
            result=json.loads((root/'result.json').read_text())
            result.update(copy_allowed=not denied,request_saved=copied==payload.encode(),clipboard_exact=copied==expected,payload_bytes=len(copied),scope='standalone Kitty on private Xvfb; no Sodashitsu process')
            (evidence/'observations.json').write_text(json.dumps(result,indent=2)+'\n')
            assert result['before']==result['after'],result
            assert result['termios_restored'],result
            print(json.dumps(result,indent=2),flush=True)

if __name__=='__main__':run_isolated_ime(main,1)
