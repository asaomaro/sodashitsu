from pathlib import Path
import os,subprocess,sys,tempfile,time,json
R=Path('/workspaces/sodashiitsu-rust');P=R/'.git/aidev-notification-fixtures/live-portrait';G=P/'gui-root'
if '--isolated' not in sys.argv:
 with tempfile.TemporaryDirectory(prefix='soda-portrait-wm-') as td:
  env=dict(os.environ,PYTHONDONTWRITEBYTECODE='1',PYTHONPATH='/home/asaomaro/.local/lib/python3.12/site-packages')
  for k in ('DISPLAY','WAYLAND_DISPLAY','XAUTHORITY','DBUS_SESSION_BUS_ADDRESS','SODA_SESSION'):env.pop(k,None)
  for k in ('HOME','XDG_CONFIG_HOME','XDG_DATA_HOME','XDG_STATE_HOME','XDG_CACHE_HOME','XDG_RUNTIME_DIR'):
   d=Path(td)/k;d.mkdir(mode=0o700);env[k]=str(d)
  env['DBUS_SYSTEM_BUS_ADDRESS']='unix:path='+td+'/none'
  sys.exit(subprocess.run(['unshare','--user','--map-root-user','--mount','--propagation','private','--net','--pid','--fork','--kill-child','--mount-proc','dbus-run-session','--','/usr/bin/python3',str(Path(__file__).resolve()),'--isolated'],env=env).returncode)
sys.path.insert(0,str(R/'scripts'))
from smoke_terminal_clipboard import x11,terminate
import gi
gi.require_version('Gdk','3.0');from gi.repository import Gdk
with tempfile.TemporaryDirectory(prefix='soda-portrait-wm-x11-') as td:
 with x11(Path(td),executable=str(R/'.git/aidev-notification-fixtures/gui/usr/bin/Xvfb')) as display:
  os.environ.update(display);os.environ['GDK_BACKEND']='x11'
  env=dict(os.environ,LD_LIBRARY_PATH=str(G/'usr/lib/x86_64-linux-gnu'),XDG_DATA_DIRS=str(G/'usr/share')+':/usr/share')
  sys.path.insert(0,str(R/'scripts'))
  import desktop_accessibility as gui
  gui.WINDOW='操舵室の立ち絵'
  env.update({'GDK_BACKEND':'x11','NO_AT_BRIDGE':'0','LANG':'C.UTF-8'})
  with (P/'geometry-wm.log').open('w') as log:
   wm=subprocess.Popen([str(G/'usr/bin/openbox'),'--config-file',str(G/'etc/xdg/openbox/rc.xml')],env=env,stdout=log,stderr=log)
   comp=subprocess.Popen([str(G/'usr/bin/xcompmgr'),'-n'],env=env,stdout=log,stderr=log)
   child=None
   try:
    def ready():
     q=subprocess.run(['xprop','-root','_NET_SUPPORTING_WM_CHECK'],env=env,capture_output=True,text=True)
     return 'window id #' in q.stdout
    gui.until(ready)
    binary=os.environ['SODA_TEST_FIXED_DESKTOP']
    child=subprocess.Popen([binary,'portrait','--live','--url','http://127.0.0.1:1','--size','512'],env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    screen=gui.Screen();screen.observe(child.pid,gui.WINDOW,'移動','閉じる')
    def geometry():
     q=screen.observe(child.pid,gui.WINDOW)[gui.WINDOW].get_component_iface().get_extents(screen.atspi.CoordType.SCREEN)
     return (q.x,q.y,q.width,q.height)
    previous=None;stable=0
    for _ in range(100):
     now=geometry();stable=stable+1 if now==previous else 0;previous=now
     if stable>=10:break
     time.sleep(.02)
    start=geometry();print('START',start,flush=True)
    q=screen.observe(child.pid,'移動')['移動'];assert q.do_action(0)
    def showing():
     frame=screen.tree(child.pid)
     return all(name in frame and frame[name].get_state_set().contains(screen.atspi.StateType.SHOWING) for name in ['位置を確定','移動を取り消す','移動用ドラッグ領域'])
    try:gui.until(showing)
    except AssertionError as error:raise AssertionError('MOVE_CONTROLS_VISIBLE') from error
    print('MOVING',geometry(),flush=True)
    q=screen.observe(child.pid,'移動を取り消す')['移動を取り消す'];assert q.do_action(0)
    stable=0;previous=None
    for _ in range(100):
     now=geometry();stable=stable+1 if now==previous else 0;previous=now
     if stable>=10:break
     time.sleep(.02)
    def at_start():return geometry()[:2]==start[:2]
    try:gui.until(at_start)
    except AssertionError as error:raise AssertionError(f'MOVE_CANCEL_POSITION: {start} -> {geometry()}') from error
    end=geometry();print('CANCELLED',end,flush=True)
    assert end[:2]==start[:2],f'MOVE_CANCEL_POSITION: {start} -> {end}'
    screen.close(child)
    child=None
    print('ok real GTK move controls and cancellation',flush=True)
   finally:
    if child is not None:terminate(child)
    terminate(comp);terminate(wm)
