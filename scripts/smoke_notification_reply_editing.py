"""Actual GTK reply editing, generated-draft replacement, and close confirmation."""
from contextlib import ExitStack
from itertools import count
import json
import os
from pathlib import Path
import shlex
import site
import subprocess
import sys
import tempfile
import time

import smoke_machine_ssh as ssh
import smoke_notification_work_fixture as work
from desktop_accessibility import Screen, WINDOW
from smoke_agent_conversation import login
from smoke_agent_extra_detection import output, with_socket
from smoke_desktop_notices import assistant, relay, row
from smoke_notification_reply_gtk import find, key, tree, wait
from smoke_terminal_clipboard import x11
from smoke_terminal_viewer import FrameGate
from smoke_web_preview_registration import pane


def action_with_confirm(screen, pid, node, message, accept):
    # Trigger with a physical key so the modal GTK event loop remains observable.
    key('作業要約・返信', [])
    assert node.get_component_iface().grab_focus()
    key('作業要約・返信', [0x20])
    wait(lambda: find(screen, pid, message), 'confirmation '+message)
    names = [(n.get_name(), n.get_role_name()) for n in tree(screen, pid)]
    candidates = ('Yes', 'はい', '_Yes', 'はい(_Y)') if accept else ('No', 'いいえ', '_No', 'いいえ(_N)')
    button = next((n for n in tree(screen, pid) if n.get_name() in candidates and n.get_role_name() == 'push button'), None)
    assert button, names
    assert button.do_action(0)
    wait(lambda: not find(screen, pid, message), 'confirmation closed')


def main(soda, cli, desktop):
    ssh.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix='soda-gtk-editing-') as tmp, ExitStack() as stack:
        root = Path(tmp)
        home, project, foreground, models, display = (root/name for name in ('home','project','foreground','models','display'))
        for p in (home, project, foreground, models, display): p.mkdir(mode=0o700)
        records = home/'.claude/projects/fixture'; records.mkdir(mode=0o700, parents=True)
        (records/(work.SESSION+'.jsonl')).write_text(json.dumps({'sessionId':work.SESSION,'message':{'role':'user','content':work.SOURCE}})+'\n')
        work.cli_program(models)
        model = models/'claude'
        source = model.read_text().replace("'reply_draft':'このまま続けてください。'", "'reply_draft':'draft '+str(len((folder / 'runs.jsonl').read_text().splitlines()))")
        model.write_text(source); model.chmod(0o700)
        (models/'hold').touch()
        gui = stack.enter_context(x11(display)); os.environ.update(gui); os.environ.update({'GDK_BACKEND':'x11','NO_AT_BRIDGE':'0'})
        screen = Screen()
        env = {'PATH':str(models)+':/usr/bin:/bin','HOME':str(home),'TMPDIR':str(root),'LANG':'C.UTF-8'}
        gui_env = {**env, **gui, 'DBUS_SESSION_BUS_ADDRESS':os.environ['DBUS_SESSION_BUS_ADDRESS'], 'GDK_BACKEND':'x11','NO_AT_BRIDGE':'0'}
        _,url,token = stack.enter_context(ssh.server(root/'state', env, project))
        terminal,target = pane(stack,url,token,project); cookie=login(url,token)
        control=with_socket(url,cookie); stack.callback(control.socket.close); ids=count(100)
        work.settings(control,ids,None,True)
        tap=stack.enter_context(relay(url)); tap.allow_first.set()
        with assistant(desktop,gui_env,tap.url,target['workspace_id'],cookie) as child:
            screen.observe(child.pid,WINDOW,'入力待ち 0件')
            output(terminal,target,shlex.join(map(str,work.pane_fixture(foreground,cli)))+'\n')
            wait((foreground/'ready').exists,'foreground')
            notice=work.result(control,ids,'notification_current',target)['notice']; assert notice
            button=f"作業要約・返信 {target['pane_id'][:8]} {target['run_id'][:8]}"
            assert screen.observe(child.pid,'入力待ち 1件',row(target),button)[button].do_action(0)
            editor=wait(lambda:find(screen,child.pid,'返信本文'),'editor')
            get=lambda:screen.atspi.Text.get_text(editor,0,-1)
            assert editor.get_component_iface().grab_focus()
            key('作業要約・返信', [ord(c) for c in 'myedit'])
            wait(lambda:get()=='myedit','initial edit')
            wait((models/'processes').exists,'held initial model'); (models/'release').touch()
            wait(lambda:find(screen,child.pid,'返信案\ndraft 1'),'first generated draft')
            assert get()=='myedit',get()
            use=wait(lambda:find(screen,child.pid,'返信案を使う'),'use draft')
            action_with_confirm(screen,child.pid,use,'編集欄を返信案で置き換えますか？',False)
            assert get()=='myedit',get()
            action_with_confirm(screen,child.pid,use,'編集欄を返信案で置き換えますか？',True)
            wait(lambda:get()=='draft 1','explicit replacement')
            assert editor.get_component_iface().grab_focus(); key('作業要約・返信',[ord(c) for c in 'x'])
            wait(lambda:get()=='draft 1x','edit draft')
            refresh=wait(lambda:find(screen,child.pid,'再生成'),'refresh'); assert refresh.do_action(0)
            wait(lambda:find(screen,child.pid,'返信案\ndraft 2'),'regenerated draft')
            assert get()=='draft 1x',get()
            action_with_confirm(screen,child.pid,use,'編集欄を返信案で置き換えますか？',False)
            assert get()=='draft 1x',get()
            action_with_confirm(screen,child.pid,use,'編集欄を返信案で置き換えますか？',True)
            wait(lambda:get()=='draft 2','explicit regenerated replacement')
            assert (foreground/'input').read_bytes()==b''
            assert not [c for c in tap.commands if c.get('method')=='notification_reply']
            detail=wait(lambda:find(screen,child.pid,'作業要約・返信'),'detail window')
            closes=[n for n in tree(screen,child.pid) if n.get_name()=='閉じる' and n.get_role_name()=='push button']
            assert len(closes)==2
            action_with_confirm(screen,child.pid,closes[-1],'下書きを破棄して閉じますか？',False)
            assert get()=='draft 2' and find(screen,child.pid,'返信本文')
            action_with_confirm(screen,child.pid,closes[-1],'下書きを破棄して閉じますか？',True)
            wait(lambda:not find(screen,child.pid,'返信本文'),'detail closed')
            key(WINDOW,[])
            rowbutton=wait(lambda:find(screen,child.pid,button),'original row')
            wait(lambda:rowbutton.get_state_set().contains(screen.atspi.StateType.FOCUSED),'return focus to original row',timeout=5)
            # Reopen the original row, edit, then retire the notification before closing.
            assert rowbutton.do_action(0)
            editor=wait(lambda:find(screen,child.pid,'返信本文'),'reopened editor')
            assert editor.get_component_iface().grab_focus()
            key('作業要約・返信',[ord(c) for c in 'retired'])
            wait(lambda:screen.atspi.Text.get_text(editor,0,-1)=='retired','retired case edit')
            decision=work.result(control,ids,'notification_update',dict(target,notice_id=notice['notice_id'],status='resolved'))
            assert decision['record']['status']=='resolved',decision
            wait(lambda:not find(screen,child.pid,button),'retired row removed')
            closes=[n for n in tree(screen,child.pid) if n.get_name()=='閉じる' and n.get_role_name()=='push button']
            assert len(closes)==2
            action_with_confirm(screen,child.pid,closes[-1],'下書きを破棄して閉じますか？',True)
            wait(lambda:not find(screen,child.pid,'返信本文'),'retired detail closed')
            key(WINDOW,[])
            heading=wait(lambda:find(screen,child.pid,'入力待ち 0件'),'list heading')
            wait(lambda:heading.get_state_set().contains(screen.atspi.StateType.FOCUSED),'retired row fallback focus',timeout=5)
            assert (foreground/'input').read_bytes()==b''
            assert not [c for c in tap.commands if c.get('method')=='notification_reply']
            print('PASS late draft and regenerated draft preserve edits; replacement cancel/accept; close cancel/accept and return focus with live/retired row; PTY and reply WS remain empty',flush=True)


def partial(soda, cli, desktop):
    ssh.binary=str(soda)
    with tempfile.TemporaryDirectory(prefix='soda-gtk-partial-') as tmp, ExitStack() as stack:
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
            command=work.pane_fixture(foreground,cli)
            script=command[1]; src=script.read_text()
            src=src.replace('        received.write(data)', '        received.write(data)\n        os.write(1, b"\\x1b[2J\\x1b[HBusy working")')
            script.write_text(src)
            output(terminal,target,shlex.join(map(str,command))+'\n')
            wait((foreground/'ready').exists,'foreground')
            notice=work.result(control,ids,'notification_current',target)['notice']; assert notice
            button=f"作業要約・返信 {target['pane_id'][:8]} {target['run_id'][:8]}"
            assert screen.observe(child.pid,'入力待ち 1件',row(target),button)[button].do_action(0)
            editor=wait(lambda:find(screen,child.pid,'返信本文'),'editor')
            assert editor.get_component_iface().grab_focus()
            key('作業要約・返信',[ord(c) for c in 'partial'])
            wait(lambda:screen.atspi.Text.get_text(editor,0,-1)=='partial','edited text')
            send=wait(lambda:next((n for n in tree(screen,child.pid) if (n.get_name() or '').startswith('担当 ') and (n.get_name() or '').endswith(' に送信')),None),'send')
            wait(lambda:send.get_state_set().contains(screen.atspi.StateType.SENSITIVE),'send enabled')
            assert (foreground/'input').read_bytes()==b''
            assert send.do_action(0)
            reply=wait(lambda:[c for c in tap.commands if c.get('method')=='notification_reply'],'reply request')
            expected=dict(target,notice_id=notice['notice_id'])
            assert len(reply)==1 and all(reply[0]['params'].get(k)==v for k,v in expected.items())
            body=b'\x1b[200~partial\x1b[201~'
            wait(lambda:(foreground/'input').read_bytes()==body,'partial body without enter')
            label=f'一部送信（端末への書込み {len(body)} バイト）。対象端末を確認してください。'
            wait(lambda:find(screen,child.pid,label),'partial UI')
            time.sleep(.5)
            assert (foreground/'input').read_bytes()==body
            assert len([c for c in tap.commands if c.get('method')=='notification_reply'])==1
            assert not send.get_state_set().contains(screen.atspi.StateType.SENSITIVE)
            print(f'PASS GTK partial {len(body)} bytes, exact original notice/run, no Enter and no resend',flush=True)


class ReplyGate(FrameGate):
    block_following = False
    def __init__(self, commands, method):
        super().__init__(cut=True, suppress_following=False)
        self.commands=commands
        self.method=method
        self.start=len(commands)
    def takes(self, packet):
        return any(c.get('method')==self.method and c.get('id')==packet.get('id')
                   for c in self.commands[self.start:])

def unknown(soda, cli, desktop):
    ssh.binary=str(soda)
    with tempfile.TemporaryDirectory(prefix='soda-gtk-unknown-') as tmp, ExitStack() as stack:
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
            command=work.pane_fixture(foreground,cli)
            output(terminal,target,shlex.join(map(str,command))+'\n')
            wait((foreground/'ready').exists,'foreground')
            notice=work.result(control,ids,'notification_current',target)['notice']; assert notice
            button=f"作業要約・返信 {target['pane_id'][:8]} {target['run_id'][:8]}"
            assert screen.observe(child.pid,'入力待ち 1件',row(target),button)[button].do_action(0)
            editor=wait(lambda:find(screen,child.pid,'返信本文'),'editor')
            assert editor.get_component_iface().grab_focus()
            key('作業要約・返信',[ord(c) for c in 'partial'])
            wait(lambda:screen.atspi.Text.get_text(editor,0,-1)=='partial','edited text')
            send=wait(lambda:next((n for n in tree(screen,child.pid) if (n.get_name() or '').startswith('担当 ') and (n.get_name() or '').endswith(' に送信')),None),'send')
            wait(lambda:send.get_state_set().contains(screen.atspi.StateType.SENSITIVE),'send enabled')
            assert (foreground/'input').read_bytes()==b''
            gate=ReplyGate(tap.commands, 'notification_reply')
            tap.gate=gate
            assert send.do_action(0)
            reply=wait(lambda:[c for c in tap.commands if c.get('method')=='notification_reply'],'reply request')
            expected=dict(target,notice_id=notice['notice_id'])
            assert len(reply)==1 and all(reply[0]['params'].get(k)==v for k,v in expected.items())
            body=b'\x1b[200~partial\x1b[201~\r'
            assert gate.held.wait(5), 'original reply response not intercepted'
            wait(lambda:(foreground/'input').read_bytes()==body,'real full input before dropping response')
            status_gate=ReplyGate(tap.commands,'notification_reply_status')
            tap.gate=status_gate
            gate.release.set()
            wait(lambda:find(screen,child.pid,'結果不明。対象端末を確認してください。'),'unknown UI')
            assert screen.atspi.Text.get_text(editor,0,-1)=='partial'
            assert not send.get_state_set().contains(screen.atspi.StateType.SENSITIVE)
            # Drop the first automatic status response on the replacement socket too.
            assert status_gate.held.wait(15), 'status response not intercepted'
            statuses=[c for c in tap.commands if c.get('method')=='notification_reply_status']
            attempt=reply[0]['params']
            fields=('workspace_id','pane_id','run_id','notice_id','agent_id','attempt_id')
            assert all(statuses[-1]['params'].get(k)==attempt.get(k) for k in fields),statuses
            next_gate=ReplyGate(tap.commands,'notification_reply_status')
            tap.gate=next_gate
            status_gate.release.set()
            wait(lambda:find(screen,child.pid,'結果不明。対象端末を確認してください。'),'unknown after status loss')
            # Opening must query this exact attempt; cut its response as well.
            open_run=wait(lambda:find(screen,child.pid,'元の端末を確認'),'open original run')
            assert open_run.do_action(0)
            assert next_gate.held.wait(15), 'open/status response not intercepted'
            next_gate.release.set()
            wait(lambda:find(screen,child.pid,'元の端末を確認できません。結果は不明のままです。'),'open refused without status')
            statuses=[c for c in tap.commands if c.get('method')=='notification_reply_status']
            assert all(all(c['params'].get(k)==attempt.get(k) for k in fields) for c in statuses),statuses
            assert screen.atspi.Text.get_text(editor,0,-1)=='partial'
            assert (foreground/'input').read_bytes()==body
            assert len([c for c in tap.commands if c.get('method')=='notification_reply'])==1
            # Restore the relay: the periodic status query must recover the actual receipt.
            wait(lambda:find(screen,child.pid,'端末に送信済み'),'same-attempt written recovery',timeout=25)
            assert (foreground/'input').read_bytes()==body
            assert len([c for c in tap.commands if c.get('method')=='notification_reply'])==1
            print('PASS lost reply and status: unknown, text retained, open refused, exact attempt and no resend; recovered actual written receipt',flush=True)


if __name__ == '__main__':
    paths=[Path(value).resolve(strict=True) for value in sys.argv[1:4]]
    namespaces=[os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt','net','pid')]
    if len(sys.argv)==8 and sys.argv[4]=='--isolated':
        assert all(a!=b for a,b in zip(namespaces,sys.argv[5:],strict=True))
        (unknown if os.environ.get('SODA_GTK_UNKNOWN') else partial if os.environ.get('SODA_GTK_PARTIAL') else main)(*paths)
    else:
        assert len(sys.argv)==4
        with tempfile.TemporaryDirectory(prefix='soda-gtk-editing-session-') as session:
            env=dict(os.environ)
            env['PYTHONPATH']=os.pathsep.join(filter(None, (env.get('PYTHONPATH'), site.getusersitepackages())))
            for k in ('DISPLAY','WAYLAND_DISPLAY','XAUTHORITY','DBUS_SESSION_BUS_ADDRESS'): env.pop(k,None)
            for k in ('HOME','XDG_CONFIG_HOME','XDG_DATA_HOME','XDG_STATE_HOME','XDG_CACHE_HOME','XDG_RUNTIME_DIR'):
                path=Path(session)/k; path.mkdir(mode=0o700); env[k]=str(path)
            env['DBUS_SYSTEM_BUS_ADDRESS']=f'unix:path={session}/no-system-bus'
            subprocess.run(['unshare','--user','--map-root-user','--mount','--propagation','private','--net','--pid','--fork','--kill-child','--mount-proc','sh','-c','ip link set lo up && exec dbus-run-session -- "$@"','sh',sys.executable,str(Path(__file__).resolve()),*(str(p) for p in paths),'--isolated',*namespaces],env=env,check=True)
