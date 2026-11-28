"""Real GTK keyboard reply on an isolated server; invoked inside isolated X/DBus."""
from contextlib import ExitStack
from itertools import count
import ctypes as c
import json, os, shlex, subprocess, sys, tempfile, time
from pathlib import Path
from gi.repository import GLib
import smoke_machine_ssh as ssh
from desktop_accessibility import Screen, WINDOW
from smoke_agent_conversation import login
from smoke_agent_extra_detection import output, with_socket
from smoke_desktop_notices import assistant, relay, row
from smoke_terminal_clipboard import x11
from smoke_web_preview_registration import pane

import smoke_notification_work_fixture as work

def wait(fn, label, timeout=20):
    end=time.monotonic()+timeout
    while time.monotonic()<end:
        try:
            val=fn()
        except GLib.Error:
            # AT-SPI objects can disappear while a changing dialog is enumerated.
            time.sleep(.05)
            continue
        if val: return val
        time.sleep(.05)
    raise AssertionError('timeout '+label)

def tree(screen,pid):
    def walk(node):
        yield node
        for i in range(node.get_child_count()):
            yield from walk(node.get_child_at_index(i))
    try:
        return [n for n in walk(screen.atspi.get_desktop(0)) if n.get_process_id()==pid]
    except (RuntimeError,AttributeError,GLib.Error): return []

def find(screen,pid,name):
    return next((n for n in tree(screen,pid) if n.get_name()==name),None)

def key(window, syms):
    x=c.CDLL('libX11.so.6'); t=c.CDLL('libXtst.so.6')
    x.XOpenDisplay.argtypes=[c.c_char_p]; x.XOpenDisplay.restype=c.c_void_p
    x.XSetInputFocus.argtypes=[c.c_void_p,c.c_ulong,c.c_int,c.c_ulong]
    x.XKeysymToKeycode.argtypes=[c.c_void_p,c.c_ulong]; x.XKeysymToKeycode.restype=c.c_ubyte
    x.XSync.argtypes=[c.c_void_p,c.c_int]; x.XCloseDisplay.argtypes=[c.c_void_p]
    t.XTestFakeKeyEvent.argtypes=[c.c_void_p,c.c_uint,c.c_int,c.c_ulong]
    d=x.XOpenDisplay(None); assert d
    try:
        listing=subprocess.check_output(['xwininfo','-root','-tree'],text=True)
        wid=next(int(line.strip().split()[0],16) for line in listing.splitlines() if f'"{window}"' in line)
        x.XSetInputFocus(d,wid,1,0); x.XSync(d,0)
        for sym in syms:
            code=x.XKeysymToKeycode(d,sym); assert code
            t.XTestFakeKeyEvent(d,code,1,0); t.XTestFakeKeyEvent(d,code,0,0); x.XSync(d,0); time.sleep(.04)
    finally: x.XCloseDisplay(d)

def main(soda,cli,desktop):
    ssh.binary=str(soda)
    with tempfile.TemporaryDirectory(prefix='soda-gtk-reply-') as tmp, ExitStack() as stack:
        root=Path(tmp)
        home,project,foreground,models,display=(root/name for name in ('home','project','foreground','models','display'))
        for p in (home,project,foreground,models,display): p.mkdir(mode=0o700)
        records=home/'.claude/projects/fixture'; records.mkdir(mode=0o700,parents=True)
        (records/(work.SESSION+'.jsonl')).write_text(json.dumps({'sessionId':work.SESSION,'message':{'role':'user','content':work.SOURCE}})+'\n')
        work.cli_program(models)
        gui=stack.enter_context(x11(display)); os.environ.update(gui); os.environ.update({'GDK_BACKEND':'x11','NO_AT_BRIDGE':'0'})
        screen=Screen()
        env={'PATH':str(models)+':/usr/bin:/bin','HOME':str(home),'TMPDIR':str(root),'LANG':'C.UTF-8'}
        gui_env={**env,**gui,'DBUS_SESSION_BUS_ADDRESS':os.environ['DBUS_SESSION_BUS_ADDRESS'],'GDK_BACKEND':'x11','NO_AT_BRIDGE':'0'}
        _,url,token=stack.enter_context(ssh.server(root/'state',env,project))
        terminal,target=pane(stack,url,token,project); cookie=login(url,token)
        control=with_socket(url,cookie); stack.callback(control.socket.close); ids=count(100)
        work.settings(control,ids,None,False)
        tap=stack.enter_context(relay(url)); tap.allow_first.set()
        with assistant(desktop,gui_env,tap.url,target['workspace_id'],cookie) as child:
            screen.observe(child.pid,WINDOW,'入力待ち 0件')
            output(terminal,target,shlex.join(map(str,work.pane_fixture(foreground,cli)))+'\n')
            wait((foreground/'ready').exists,'foreground')
            notice=work.result(control,ids,'notification_current',target)['notice']; assert notice
            button=f"作業要約・返信 {target['pane_id'][:8]} {target['run_id'][:8]}"
            node=screen.observe(child.pid,'入力待ち 1件',row(target),button)[button]; assert node.do_action(0)
            heading=f"作業要約・返信  ペイン {target['pane_id'][:8]}  実行 {target['run_id'][:8]}"
            h=wait(lambda:find(screen,child.pid,heading),'detail heading')
            key('作業要約・返信',[])
            time.sleep(.3)
            print('heading focused:', h.get_state_set().contains(screen.atspi.StateType.FOCUSED), 'focused nodes:', [(n.get_name(),n.get_role_name()) for n in tree(screen,child.pid) if n.get_state_set().contains(screen.atspi.StateType.FOCUSED)], flush=True)
            wait(lambda: h.get_state_set().contains(screen.atspi.StateType.FOCUSED), 'initial heading focus', timeout=5)
            print('PASS initial heading focus', flush=True)
            expected=dict(target,notice_id=notice['notice_id'])
            wait(lambda:any(c.get('method')=='notification_summary' and all(c.get('params',{}).get(k)==v for k,v in expected.items()) for c in list(tap.commands)),'exact summary request')
            exp=wait(lambda:find(screen,child.pid,'原文・詳細'),'original'); assert exp.do_action(0); assert exp.do_action(0)
            editor=wait(lambda:find(screen,child.pid,'返信本文'),'editor'); assert editor.get_component_iface().grab_focus()
            key('作業要約・返信',[ord(c) for c in 'first']+[0xff0d]+[ord(c) for c in 'second']+[0xff8d]+[ord(c) for c in 'third'])
            expected_text='first\nsecond\nthird'
            wait(lambda:screen.atspi.Text.get_text(editor,0,-1)==expected_text,'physical multiline')
            time.sleep(.4)
            assert (foreground/'input').read_bytes()==b''
            assert not [c for c in tap.commands if c.get('method')=='notification_reply']
            print('TREE', [(n.get_name(), n.get_role_name()) for n in tree(screen,child.pid)], flush=True)
            send=wait(lambda:next((n for n in tree(screen,child.pid) if (n.get_name() or '').startswith('担当 ') and (n.get_name() or '').endswith(' に送信')),None),'send button')
            wait(lambda:send.get_state_set().contains(screen.atspi.StateType.SENSITIVE),'enabled send')
            assert send.do_action(0)
            commands=wait(lambda:[c for c in tap.commands if c.get('method')=='notification_reply'],'reply command')
            assert len(commands)==1 and all(commands[0]['params'].get(k)==v for k,v in expected.items()) and commands[0]['params']['text']==expected_text,commands
            data=b'\x1b[200~'+expected_text.encode()+b'\x1b[201~\r'
            wait(lambda:(foreground/'input').read_bytes()==data,'exact PTY input')
            wait(lambda:find(screen,child.pid,'端末に送信済み'),'written status')
            time.sleep(.5); assert (foreground/'input').read_bytes()==data
            assert len([c for c in tap.commands if c.get('method')=='notification_reply'])==1
            assert not (models/'runs.jsonl').exists()
            print('PASS disabled model; original toggled; physical Enter and KP Enter edit only; explicit send once to exact notice/run; exact bracketed multiline and Enter; GTK written status',flush=True)

if __name__ == '__main__':
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:4]]
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net', 'pid')]
    if len(sys.argv) == 8 and sys.argv[4] == '--isolated':
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[5:], strict=True))
        main(*paths)
    else:
        assert len(sys.argv) == 4
        with tempfile.TemporaryDirectory(prefix='soda-reply-gtk-session-') as session:
            bus_env = dict(os.environ)
            for variable in ('DISPLAY', 'WAYLAND_DISPLAY', 'XAUTHORITY', 'DBUS_SESSION_BUS_ADDRESS'):
                bus_env.pop(variable, None)
            for variable in ('HOME', 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'XDG_CACHE_HOME', 'XDG_RUNTIME_DIR'):
                path = Path(session) / variable
                path.mkdir(mode=0o700)
                bus_env[variable] = str(path)
            bus_env['DBUS_SYSTEM_BUS_ADDRESS'] = f'unix:path={session}/no-system-bus'
            subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
                            '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--',
                            sys.executable, str(Path(__file__).resolve()), *(str(path) for path in paths),
                            '--isolated', *namespaces], env=bus_env, check=True)
