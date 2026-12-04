from pathlib import Path
from contextlib import ExitStack
import json,sys
sys.path.insert(0,str(Path.cwd()/"scripts"))
import smoke_terminal_local_work as m
from smoke_terminal_local_work_helpers import work_session
soda,cli,output=map(Path,sys.argv[1:]);output.mkdir()
with work_session(soda,cli,output/"invalid-quit",True) as s:
 m.bind_work(s);payload,note=m.initial_memo(s)
 s.key(b"\x13","Ctrl+S","baseline-save")
 m.fixture.until(lambda:note.exists() and note.read_bytes()==payload,timeout=10)
 m.frame(s.tty,"Saved (same context checked)",s.log,"baseline-checked",predicate=lambda f:f["lines"][0]=="Local work")
 s.key(b"\x1b[200~-invalid-held\x1b[201~","first-invalid-held","dirty")
 before=s.receipt.read_bytes()
 s.key(b"\x12","write","held-records")
 s.key(b"\x1b[B","write","held-select-write")
 gate=s.tty.git_tap.hold_http_response('POST /api/v1/work/memory ')
 m.send(s.tty,b"r",s.log);assert gate.held.wait(6),'read reply not held'
 with ExitStack() as stack:
  control=m.setup_screen(stack,s.url,s.cookie)
  m.http_call(s.url,f"/api/v1/panes/{s.pane}/stop",cookie=s.cookie,method="POST",connection=control.connection,run=s.run)
  m.http_call(s.url,f"/api/v1/panes/{s.pane}/start",cookie=s.cookie,method="POST")
  new=m.pane_run(s.url,s.cookie,s.pane);assert new!=s.run
  gate.release.set()
  m.frame(s.tty,"Source or physical connection changed",s.log,"invalid",predicate=lambda f:f["lines"][0]=="Local work")
  shown=s.key(b"\x02q","Unsaved memo","invalid-quit-guard")
  assert any("r:"+s.run[:8] in row for row in shown["lines"])
  offset=len(s.tty.data);m.send(s.tty,b"\r",s.log)
  kept=m.frame(s.tty,"",s.log,"keep-default-no-authority",after=offset,predicate=lambda f:f['lines'][0]=='Local work' and any('Source or physical connection changed' in row or 'Read-only retained draft' in row for row in f['lines']))
  assert not any(row.startswith('Ctrl+S: save once') for row in kept['lines'])
  s.key(b"\x02q","Unsaved memo","invalid-quit-again")
  offset=len(s.tty.data);m.send(s.tty,b"d",s.log)
  m.frame(s.tty,"Ctrl+B Tab",s.log,"discard-restore-selection",after=offset)
  assert note.read_bytes()==payload and s.receipt.read_bytes()==before
  m.leave(s.tty,s.start,s.attrs)
 (s.log/"result.json").write_text(json.dumps({"passed":True,"case":"invalid-quit","old_run":s.run,"new_run":new})+"\n")
print("actual run loss, retired draft Quit confirmation, default Invalid return and explicit discard passed",flush=True)
