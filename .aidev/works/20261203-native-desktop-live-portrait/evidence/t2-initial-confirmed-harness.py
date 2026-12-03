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
    Gdk.init([]);display_gdk=Gdk.Display.get_default();monitor=display_gdk.get_primary_monitor() or display_gdk.get_monitor(0);work=monitor.get_workarea()
    expected=(work.x+max(0,work.width-start[2]-16),work.y+max(0,work.height-start[3]-16))
    print('WORKAREA',(work.x,work.y,work.width,work.height),'EXPECTED',expected,flush=True)
    def at_expected_position():
     current=geometry()
     wanted=(work.x+max(0,work.width-current[2]-16),work.y+max(0,work.height-current[3]-16))
     return current[:2]==wanted
    try:gui.until(at_expected_position)
    except AssertionError as error:raise AssertionError(f'INITIAL_PORTRAIT_POSITION: {geometry()}') from error
    print('CONFIRMED',geometry(),flush=True)
    screen.close(child)
    child=None
    print('ok real GTK initial corner position',flush=True)
   finally:
    if child is not None:terminate(child)
    terminate(comp);terminate(wm)
