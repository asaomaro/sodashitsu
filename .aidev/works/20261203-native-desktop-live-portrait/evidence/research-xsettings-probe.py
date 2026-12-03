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
gi.require_version('Gdk','3.0');gi.require_version('Gtk','3.0');from gi.repository import Gdk,Gtk,GLib
with tempfile.TemporaryDirectory(prefix='soda-portrait-wm-x11-') as td:
 with x11(Path(td),executable=str(R/'.git/aidev-notification-fixtures/gui/usr/bin/Xvfb')) as display:
  os.environ.update(display);os.environ['GDK_BACKEND']='x11'
  env=dict(os.environ,LD_LIBRARY_PATH=str(G/'usr/lib/x86_64-linux-gnu'),XDG_DATA_DIRS=str(G/'usr/share')+':/usr/share')
  import ctypes as c,signal
  conf=Path(td)/'xsettings.conf';conf.write_text('Gtk/EnableAnimations 1\n')
  x=c.CDLL('libX11.so.6');x.XOpenDisplay.argtypes=[c.c_char_p];x.XOpenDisplay.restype=c.c_void_p;x.XInternAtom.argtypes=[c.c_void_p,c.c_char_p,c.c_int];x.XInternAtom.restype=c.c_ulong;x.XGetSelectionOwner.argtypes=[c.c_void_p,c.c_ulong];x.XGetSelectionOwner.restype=c.c_ulong;x.XCloseDisplay.argtypes=[c.c_void_p]
  display=x.XOpenDisplay(None);assert display;atom=x.XInternAtom(display,b'_XSETTINGS_S0',0)
  with (P/'xsettings.log').open('w') as log:
   child=subprocess.Popen([str(G/'usr/bin/xsettingsd'),'-c',str(conf)],env=env,stdout=log,stderr=log)
   try:
    end=time.monotonic()+4
    while not x.XGetSelectionOwner(display,atom):
     assert time.monotonic()<end and child.poll() is None
     time.sleep(.02)
    Gtk.init([]);settings=Gtk.Settings.get_default();assert settings
    observed=[];settings.connect('notify::gtk-enable-animations',lambda s,p:observed.append(s.get_property('gtk-enable-animations')))
    context=GLib.MainContext.default()
    for value in [0,1]:
     conf.write_text(f'Gtk/EnableAnimations {value}\n');child.send_signal(signal.SIGHUP);end=time.monotonic()+4
     while settings.get_property('gtk-enable-animations')!=bool(value):
      while context.pending():context.iteration(False)
      assert time.monotonic()<end and child.poll() is None
      time.sleep(.02)
    assert observed==[False,True],observed
    receipt={'kind':'private isolated XSettings feasibility, not product acceptance','program':'xsettingsd1.0.2-1build1','selectionOwner':True,'gtkAnimationsNotifications':observed}
    (P/'xsettings-probe.json').write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt))
   finally:terminate(child);x.XCloseDisplay(display)
