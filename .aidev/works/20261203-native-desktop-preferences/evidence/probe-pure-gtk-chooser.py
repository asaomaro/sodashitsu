"""Private pure GTK baseline for native chooser key warnings; no Sodashitsu child."""
from contextlib import ExitStack
import os
from pathlib import Path
import subprocess
import sys
import tempfile
sys.path.insert(0, '/workspaces/sodashiitsu-rust/scripts')
import smoke_desktop_preferences_races as common
import smoke_desktop_preferences_voice as voice
from smoke_desktop_live_portrait_gui import X11, xid
from smoke_desktop_live_portrait import tool
from smoke_terminal_clipboard import terminate
from smoke_desktop_reminders import press_key
PROGRAM = '''import gi\ngi.require_version('Gtk','3.0')\nfrom gi.repository import Gtk\nw=Gtk.Window(title='操舵室の設定')\nb=Gtk.Button(label='選ぶ…')\nw.add(b)\ndef choose(button):\n d=Gtk.FileChooserNative.new('音声プロファイルを選ぶ',w,Gtk.FileChooserAction.OPEN,'選ぶ','取消')\n d.set_local_only(True)\n d.set_modal(True)\n def response(dialog,result):\n  print('response',result,flush=True)\n  dialog.destroy()\n d.connect('response',response)\n button.dialog=d\n d.show()\nb.connect('clicked',choose)\nw.connect('destroy',Gtk.main_quit)\nw.show_all()\nGtk.main()\n'''
def main(unused):
 with tempfile.TemporaryDirectory(prefix='pure-gtk-chooser-') as temporary, ExitStack() as stack:
  root=Path(temporary); session_home=os.environ['HOME']
  screen,config,env=common.base(root,stack)
  os.environ['HOME']=session_home
  env['HOME']=session_home
  for name in ['XDG_RUNTIME_DIR','XDG_DATA_HOME','XDG_CACHE_HOME','XDG_STATE_HOME']:
   env[name]=os.environ[name]
  env.update(GIO_USE_VFS='local',GIO_USE_VOLUME_MONITOR='unix')
  wm_env=dict(os.environ)
  prefix=Path(os.environ['SODA_TEST_PORTRAIT_GUI_ROOT'])
  wm_env.update(LD_LIBRARY_PATH=str(prefix/'usr/lib/x86_64-linux-gnu'),XDG_DATA_DIRS=str(prefix/'usr/share')+':/usr/share')
  log=stack.enter_context((root/'wm.log').open('w'))
  wm=subprocess.Popen([tool('openbox')],env=wm_env,stdout=log,stderr=log)
  stack.callback(terminate,wm)
  x=X11();stack.callback(x.close)
  common.fixture.until(lambda:x.owner('WM_S0')!=0)
  child=subprocess.Popen([sys.executable,'-c',PROGRAM],env=env,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
  try:
   common.gui.WINDOW=voice.TITLE
   screen.observe(child.pid,voice.TITLE,'選ぶ…')
   voice.click(screen,child,voice.TITLE,'選ぶ…')
   voice.observe_chooser(screen,child)
   press_key(0xff1b)
   common.gui.WINDOW=voice.TITLE
   common.fixture.until(lambda:voice.node_state(screen,child,'選ぶ…',screen.atspi.StateType.FOCUSED,True))
   voice.click(screen,child,voice.TITLE,'選ぶ…')
   common.gui.WINDOW='音声プロファイルを選ぶ'
   chooser=voice.observe_chooser(screen,child)
   common.fixture.until(lambda:chooser.get_state_set().contains(screen.atspi.StateType.SHOWING))
   common.fixture.until(lambda:x.active()==xid(child.pid,common.gui.WINDOW) and x.focus_within(xid(child.pid,common.gui.WINDOW)))
   x.chord(0xffe3,ord('l'))
   entry=voice.chooser_location(screen,child)
   print('pure Gtk location visible:',entry.get_name(),flush=True)
   press_key(0xff1b)
   child.terminate()
   stdout,stderr=child.communicate(timeout=5)
   print('pure Gtk return:',child.returncode,'stdout:',repr(stdout),'stderr:',repr(stderr),flush=True)
   assert b'WIDGET_REALIZED_FOR_EVENT' in stderr, 'baseline did not reproduce the observed warning'
  finally:
   if child.poll() is None: child.terminate();child.wait(timeout=5)
if __name__=='__main__': common.isolated_main(main)
