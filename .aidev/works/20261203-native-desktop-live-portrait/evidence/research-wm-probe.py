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
  with (P/'wm.log').open('w') as log:
   wm=subprocess.Popen([str(G/'usr/bin/openbox'),'--config-file',str(G/'etc/xdg/openbox/rc.xml')],env=env,stdout=log,stderr=log)
   comp=subprocess.Popen([str(G/'usr/bin/xcompmgr'),'-n'],env=env,stdout=log,stderr=log)
   try:
    for _ in range(50):
     result=subprocess.run(['xprop','-root','_NET_SUPPORTING_WM_CHECK'],env=env,capture_output=True,text=True)
     Gdk.init([]);screen=Gdk.Screen.get_default()
     if result.returncode==0 and 'window id #' in result.stdout and screen and screen.is_composited():break
     time.sleep(.1)
    assert wm.poll() is None and comp.poll() is None
    assert 'window id #' in result.stdout,result.stdout
    assert screen and screen.is_composited()
    receipt={'kind':'private isolated X11/WM/compositor feasibility only, no product acceptance','wm':'openbox3.6.1-12build5','compositor':'xcompmgr1.1.8-1','wmProperty':result.stdout.strip(),'composited':True,'rgbaVisual':screen.get_rgba_visual() is not None}
    (P/'wm-probe.json').write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt))
   finally:terminate(comp);terminate(wm)
