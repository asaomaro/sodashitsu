"""Real TUI smoke for local-work binding and memory. Supply built soda and sodactl binaries."""
from pathlib import Path
from contextlib import ExitStack
import json
import select
import socket
import sys
import time
from smoke_operator_requests import call as http_call, setup_screen
from smoke_terminal_tab_management import pane_run, receipt_for
from smoke_terminal_agent_fork import displayed_on
from smoke_terminal_viewer import resize, screen as parse_screen
from smoke_terminal_workspace_management import fixture, snapshot, send, frame, normal, fence, leave, one_outer_read
from smoke_terminal_local_work_helpers import work_session, bind_work, initial_memo

def case_basic(s):
    root, project, url, cookie, pane, run = s.root, s.project, s.url, s.cookie, s.pane, s.run
    tty, attrs, start, receipt, call, key, log, explicit = s.tty, s.attrs, s.start, s.receipt, s.call, s.key, s.log, s.explicit
    bind_work(s)
    payload, note = initial_memo(s)
    key(b'\x13','Ctrl+S','save-submitted')
    fixture.until(lambda:note.exists() and note.read_bytes()==payload,timeout=10)
    frame(tty,'Saved (same context checked)',log,'checked-save',predicate=lambda f:f['lines'][0]=='Local work')
    key(b'\x12','write','records')
    key(b'\x1b[B','write','select-write-record')
    key(b'r','explicitly adopt','observed')
    key(b'a','Ctrl+S','adopted')
    # New editor at byte zero; End targets first line, CRLF is preserved.
    key(b'\x1b[F','Ctrl+S','line-end')
    key(b'\x1b[200~-updated\x1b[201~','-updated','updated')
    key(b'\x13','Ctrl+S','update-submitted')
    fixture.until(lambda:note.read_bytes()=='日本語-updated\r\n\tfirst'.encode(),timeout=10)
    frame(tty,'Saved (same context checked)',log,'checked-update',predicate=lambda f:f['lines'][0]=='Local work')
    key(b'\x1b','explicitly adopt','back-read')
    key(b'\x1b','n new','back-list')
    key(b'\x1b','b bind','back-status')
    key(b'c','Separate y','clear-prepared')
    key(b'y','Ctrl+R','clear-submitted')
    fixture.until(lambda:call(['binding','status'])['result']['status']=='unbound',timeout=10)
    key(b'r','unbound','clear-observed')
    offset=len(tty.data);send(tty,b'\x1b',log);normal(tty,pane,log,'returned',after=offset)
    fence(tty,receipt,log,'return-ready')
    before=receipt.read_bytes();send(tty,b'AFTER_MEMO',log);fixture.until(lambda:b'AFTER_MEMO' in receipt.read_bytes()[len(before):],timeout=5)
    assert payload not in receipt.read_bytes() and b'\x13' not in receipt.read_bytes()
    assert b'first' not in receipt.read_bytes() and b'-updated' not in receipt.read_bytes()
    leave(tty,start,attrs)
    (log/'result.json').write_text(json.dumps({'passed':True,'explicit':explicit,'pane':pane,'run':run,'paths':['bind prepare/confirm','Enter/paste/same-read refusal','new memo/raw UTF8/CRLF/TAB','save+same-context check','record observe/adopt','versioned update','clear','same PTY paint/ACK/input']},indent=2)+'\n')

def case_edges(s):
    root, project, url, cookie, pane, run = s.root, s.project, s.url, s.cookie, s.pane, s.run
    tty, attrs, start, receipt, call, key, log, explicit = s.tty, s.attrs, s.start, s.receipt, s.call, s.key, s.log, s.explicit
    bind_work(s)
    payload, note = initial_memo(s)
    gate=tty.git_tap.hold_http_response('POST /api/v1/work/memory ')
    send(tty,b'\x13',log);assert gate.held.wait(6), 'write reply not held'
    fixture.until(lambda:note.exists() and note.read_bytes()==payload,timeout=10)
    key(b'\x12','Draft','pending-records')
    # The proxy closes the held response after 8s; accepted data remains.
    frame(tty,'Unknown',log,'write-unknown',predicate=lambda f:f['lines'][0]=='Local work')
    key(b'\x1b','Ctrl+S','unknown-editor')
    key(b'\x12','write','records')
    key(b'\x1b[B','write','select-write-record')
    key(b'r','explicitly adopt','observed')
    key(b'a','Replace the existing','replace-dirty')
    key(b'\r','explicitly adopt','keep-old-by-default')
    key(b'a','Replace the existing','replace-again')
    key(b'y','Ctrl+S','adopted')
    # New editor at byte zero; End targets first line, CRLF is preserved.
    key(b'\x1b[F','Ctrl+S','line-end')
    key(b'\x1b[200~-updated\x1b[201~','-updated','updated')
    key(b'\x13','Ctrl+S','update-submitted')
    fixture.until(lambda:note.read_bytes()=='日本語-updated\r\n\tfirst'.encode(),timeout=10)
    frame(tty,'Saved (same context checked)',log,'checked-update',predicate=lambda f:f['lines'][0]=='Local work')
    key(b'\x1b','explicitly adopt','back-read')
    key(b'\x1b','n new','back-list')
    key(b'\x1b','b bind','back-status')
    key(b'c','Separate y','clear-prepared')
    key(b'y','Ctrl+R','clear-submitted')
    fixture.until(lambda:call(['binding','status'])['result']['status']=='unbound',timeout=10)
    key(b'r','unbound','clear-observed')
    offset=len(tty.data);send(tty,b'\x1b',log);normal(tty,pane,log,'returned',after=offset)
    fence(tty,receipt,log,'return-ready')
    before=receipt.read_bytes();send(tty,b'AFTER_MEMO',log);fixture.until(lambda:b'AFTER_MEMO' in receipt.read_bytes()[len(before):],timeout=5)
    assert payload not in receipt.read_bytes() and b'\x13' not in receipt.read_bytes()
    assert b'first' not in receipt.read_bytes() and b'-updated' not in receipt.read_bytes()
    assert len([line for line in tty.git_tap.starts if line.startswith(b'POST /api/v1/work/memory ')])==4, 'unexpected memory resend'
    leave(tty,start,attrs)
    (log/'result.json').write_text(json.dumps({'passed':True,'explicit':explicit,'pane':pane,'run':run,'paths':['bind prepare/confirm','Enter/paste/same-read refusal','new memo/raw UTF8/CRLF/TAB','save+same-context check','record observe/adopt','versioned update','clear','same PTY paint/ACK/input']},indent=2)+'\n')

def case_run_loss(s):
    root, project, url, cookie, pane, run = s.root, s.project, s.url, s.cookie, s.pane, s.run
    tty, attrs, start, receipt, call, key, log, explicit = s.tty, s.attrs, s.start, s.receipt, s.call, s.key, s.log, s.explicit
    bind_work(s)
    payload, note = initial_memo(s)
    key(b'\x13','Ctrl+S','save-submitted')
    fixture.until(lambda:note.exists() and note.read_bytes()==payload,timeout=10)
    frame(tty,'Saved (same context checked)',log,'checked-save',predicate=lambda f:f['lines'][0]=='Local work')
    with ExitStack() as stack:
        control=setup_screen(stack,url,cookie)
        key(b'\x12','write','records')
        key(b'\x1b[B','write','select-write-record')
        gate=tty.git_tap.hold_http_response('POST /api/v1/work/memory ')
        send(tty,b'r',log);assert gate.held.wait(6), 'read reply not held'
        offset=len(tty.data)
        http_call(url,f'/api/v1/panes/{pane}/stop',cookie=cookie,method='POST',connection=control.connection,run=run)
        http_call(url,f'/api/v1/panes/{pane}/start',cookie=cookie,method='POST')
        new=pane_run(url,cookie,pane);assert new!=run
        gate.release.set()
        shown=frame(tty,'Source or physical connection changed',log,'run-invalid',after=offset)
        assert not any('first' in line for line in shown['lines']), 'old read body became current after run replacement'
        offset=len(tty.data);send(tty,b'\x1b',log)
        frame(tty,'Ctrl+B Tab',log,'choose-current',after=offset)
        before=receipt.read_bytes()
        one_outer_read(tty,b'GHOST_UNSELECTED',root,log,'unselected-input')
        deadline=time.monotonic()+8
        while True:
            assert time.monotonic()<deadline, 'new run never became selectable'
            offset=len(tty.data);send(tty,b'\x02\t',log)
            until=min(deadline,time.monotonic()+.3)
            while time.monotonic()<until:
                if select.select([tty.fd],[],[],min(.05,max(0,until-time.monotonic())))[0]:tty.receive(.1,b'new run selection')
                shown=parse_screen(tty.data,(132,43))
                if len(tty.data)>offset and 'input '+pane[:8] in shown['lines'][0]:break
            if 'input '+pane[:8] in shown['lines'][0]:break
        fixture.until(lambda:any(row.get('method')=='pane_ack' and row.get('params',{}).get('run_id')==new for row in tty.git_tap.commands),timeout=5)
        fresh=receipt_for(tty,root,log,'new-run-child');assert fresh!=receipt
        fence(tty,fresh,log,'new-run-ready')
        assert receipt.read_bytes()==before and b'GHOST_UNSELECTED' not in fresh.read_bytes()
        leave(tty,start,attrs)
        (log/'result.json').write_text(json.dumps({'passed':True,'old_run':run,'new_run':new})+'\n')

def case_connection(s):
    root, project, url, cookie, pane, run = s.root, s.project, s.url, s.cookie, s.pane, s.run
    tty, attrs, start, receipt, call, key, log, explicit = s.tty, s.attrs, s.start, s.receipt, s.call, s.key, s.log, s.explicit
    bind_work(s)
    payload, note = initial_memo(s)
    key(b'\x13','Ctrl+S','save-submitted')
    fixture.until(lambda:note.exists() and note.read_bytes()==payload,timeout=10)
    frame(tty,'Saved (same context checked)',log,'checked-save',predicate=lambda f:f['lines'][0]=='Local work')
    peer=displayed_on(tty.git_tap,pane)
    old_connections=set(tty.git_tap.connections)
    offset=len(tty.data);tty.git_tap.connections[peer].shutdown(socket.SHUT_RDWR)
    normal(tty,pane,log,'recovered-normal',after=offset)
    fence(tty,receipt,log,'recovered-ready')
    assert any(owner not in old_connections and row.get('method')=='pane_ack' and row.get('params',{}).get('run_id')==run for owner,row in tty.git_tap.physical_commands)
    key(b'\x02b','bound','reopened')
    key(b'\x12','write','old-records')
    key(b'v','Read-only retained draft','retained')
    before=note.read_bytes();count=len([line for line in tty.git_tap.starts if line.startswith(b'POST /api/v1/work/memory ')])
    key(b'\x13','Read-only retained draft','retained-save-ignored')
    assert note.read_bytes()==before
    assert len([line for line in tty.git_tap.starts if line.startswith(b'POST /api/v1/work/memory ')])==count
    key(b'\x1b','Enter: details','back-records')
    key(b'\x1b[B','write','select-old-write')
    key(b'r','explicitly adopt','new-observation')
    key(b'a','Replace the existing','replace-retired')
    key(b'y','Ctrl+S','new-draft')
    key(b'\x1b[F','Ctrl+S','line-end')
    key(b'\x1b[200~-after-reconnect\x1b[201~','-after-reconnect','edited-new')
    key(b'\x13','Ctrl+S','save-new')
    fixture.until(lambda:note.read_bytes()=='日本語-after-reconnect\r\n\tfirst'.encode(),timeout=10)
    frame(tty,'Saved (same context checked)',log,'new-save-checked',predicate=lambda f:f['lines'][0]=='Local work')
    key(b'\x1b','explicitly adopt','back-read')
    key(b'\x1b','n new','back-list')
    key(b'\x1b','b bind','back-status')
    offset=len(tty.data);send(tty,b'\x1b',log);normal(tty,pane,log,'returned',after=offset)
    fence(tty,receipt,log,'final-ready')
    assert b'after-reconnect' not in receipt.read_bytes()
    leave(tty,start,attrs)
    (log/'result.json').write_text(json.dumps({'passed':True,'run':run,'old_peer':peer,'restored_same_run':True,'retained_readonly':True,'fresh_adoption':True})+'\n')

def case_narrow(s):
    root, project, url, cookie, pane, run = s.root, s.project, s.url, s.cookie, s.pane, s.run
    tty, attrs, start, receipt, call, key, log, explicit = s.tty, s.attrs, s.start, s.receipt, s.call, s.key, s.log, s.explicit
    one_outer_read(tty,b'\x02bGHOST_OPEN\x1b[200~GHOST_PASTE\x1b[201~\x1b[<64;3;3M',root,log,'open-tail')
    shown=frame(tty,'unbound',log,'status',predicate=lambda f:f['lines'][0]=='Local work')
    assert not any('GHOST' in row for row in shown['lines'])
    def sized(dims,text,name,after):
        deadline=time.monotonic()+10
        while True:
            shown=parse_screen(tty.data,dims)
            if len(tty.data)>after and text in '\n'.join(shown['lines']):
                (log/(name+'.screen.json')).write_text(json.dumps(shown,ensure_ascii=False)+'\n');return shown
            remaining=deadline-time.monotonic();assert remaining>0,(name,shown['lines'])
            if select.select([tty.fd],[],[],min(.1,remaining))[0]:tty.receive(remaining,b'narrow work frame')
    key(b'b',str(project),'candidates')
    key(b'\r','Separate y','prepared')
    offset=len(tty.data);resize(tty.fd,48,5);sized((48,5),'Resize:','narrow-confirm',offset)
    offset=len(tty.data);send(tty,b'y',log);sized((48,5),'Resize:','narrow-confirm-denied',offset)
    assert call(['binding','status'])['result']['status']=='unbound'
    offset=len(tty.data);resize(tty.fd,132,43);frame(tty,'Separate y',log,'confirm-resized',after=offset)
    key(b'\r','Separate y','enter-not-confirmed')
    assert call(['binding','status'])['result']['status']=='unbound'
    key(b'\x1b[200~y\x1b[201~','Separate y','paste-not-confirmed')
    assert call(['binding','status'])['result']['status']=='unbound'
    if explicit:
        one_outer_read(tty,b'yy',root,log,'same-read-yy')
        assert call(['binding','status'])['result']['status']=='unbound'
    key(b'y','Ctrl+R','submitted')
    fixture.until(lambda:call(['binding','status'])['result']['status']=='bound',timeout=10)
    key(b'r','bound','bound')
    key(b'm','n new','memo-list')
    key(b'n','Name:','memo-name')
    key(b'\x1b[200~MEMORY.md\x1b[201~','MEMORY.md','name-entered')
    key(b'\r','Ctrl+S','editor')
    payload='日本語\r\n\tfirst'.encode()
    one_outer_read(tty,b'\x1b[200~'+payload[:1],root,log,'split-paste-prefix')
    key(payload[1:]+b'\x1b[201~','first','edited')
    note=project/'.soda/agent-memory'/pane/'MEMORY.md'
    offset=len(tty.data);resize(tty.fd,48,5);sized((48,5),'Resize:','narrow-editor',offset)
    offset=len(tty.data);send(tty,b'\x13',log);sized((48,5),'Resize:','narrow-save-denied',offset)
    assert not note.exists()
    offset=len(tty.data);resize(tty.fd,132,43);frame(tty,'first',log,'editor-resized',after=offset)
    key(b'\x13','Ctrl+S','save-submitted')
    fixture.until(lambda:note.exists() and note.read_bytes()==payload,timeout=10)
    frame(tty,'Saved (same context checked)',log,'checked-save',predicate=lambda f:f['lines'][0]=='Local work')
    key(b'\x12','write','records')
    key(b'\x1b[B','write','select-write-record')
    key(b'r','explicitly adopt','observed')
    key(b'a','Ctrl+S','adopted')
    # New editor at byte zero; End targets first line, CRLF is preserved.
    key(b'\x1b[F','Ctrl+S','line-end')
    key(b'\x1b[200~-updated\x1b[201~','-updated','updated')
    key(b'\x13','Ctrl+S','update-submitted')
    fixture.until(lambda:note.read_bytes()=='日本語-updated\r\n\tfirst'.encode(),timeout=10)
    frame(tty,'Saved (same context checked)',log,'checked-update',predicate=lambda f:f['lines'][0]=='Local work')
    key(b'\x1b','explicitly adopt','back-read')
    key(b'\x1b','n new','back-list')
    key(b'\x1b','b bind','back-status')
    key(b'c','Separate y','clear-prepared')
    key(b'y','Ctrl+R','clear-submitted')
    fixture.until(lambda:call(['binding','status'])['result']['status']=='unbound',timeout=10)
    key(b'r','unbound','clear-observed')
    offset=len(tty.data);send(tty,b'\x1b',log);normal(tty,pane,log,'returned',after=offset)
    fence(tty,receipt,log,'return-ready')
    before=receipt.read_bytes();send(tty,b'AFTER_MEMO',log);fixture.until(lambda:b'AFTER_MEMO' in receipt.read_bytes()[len(before):],timeout=5)
    assert payload not in receipt.read_bytes() and b'\x13' not in receipt.read_bytes()
    assert b'first' not in receipt.read_bytes() and b'-updated' not in receipt.read_bytes() and b'GHOST' not in receipt.read_bytes()
    leave(tty,start,attrs)
    (log/'result.json').write_text(json.dumps({'passed':True,'explicit':explicit,'pane':pane,'run':run,'paths':['bind prepare/confirm','Enter/paste/same-read refusal','new memo/raw UTF8/CRLF/TAB','save+same-context check','record observe/adopt','versioned update','clear','same PTY paint/ACK/input']},indent=2)+'\n')

def case_dirty_draft(s):
    tty, log, pane, receipt = s.tty, s.log, s.pane, s.receipt
    key = s.key
    bind_work(s)
    payload, note = initial_memo(s)
    key(b'\x13', 'Ctrl+S', 'dirty-baseline-save')
    fixture.until(lambda: note.exists() and note.read_bytes() == payload, timeout=10)
    frame(tty, 'Saved (same context checked)', log, 'dirty-baseline-checked', predicate=lambda f: f['lines'][0] == 'Local work')
    key(b'\x1b[200~-held\x1b[201~', 'first-held', 'dirty-edit')
    key(b'\x1b', 'Unsaved memo', 'dirty-prompt')
    key(b'\r', 'first-held', 'dirty-default-keeps-editor')
    assert note.read_bytes() == payload
    key(b'\x1b', 'Unsaved memo', 'dirty-prompt-again')
    offset = len(tty.data)
    send(tty, b'h', log)
    normal(tty, pane, log, 'dirty-retained-close', after=offset)
    fence(tty, receipt, log, 'dirty-retained-ready')
    assert note.read_bytes() == payload
    key(b'\x02b', 'bound', 'dirty-reopen')
    key(b'\x12', 'Draft', 'dirty-records-first')
    key(b'\x12', 'Draft', 'dirty-records-repeat')
    key(b'\x1b', 'b bind', 'dirty-records-back-to-status')
    key(b'\x12', 'Draft', 'dirty-records-reopen')
    retained = key(b'v', 'Read-only retained draft', 'dirty-retained-view')
    assert any('first-held' in line for line in retained['lines'])
    key(b'\x13', 'Read-only retained draft', 'dirty-retained-save-ignored')
    assert note.read_bytes() == payload
    key(b'\x1b', 'Draft', 'dirty-records-from-view')
    key(b'\x1b[B', 'Draft', 'dirty-select-write')
    key(b'\x1b[B', 'Draft', 'dirty-select-draft')
    key(b'd', 'Separate y: discard', 'dirty-discard-prompt')
    retained_records = key(b'\r', 'Draft', 'dirty-discard-default-retains')
    assert any('Draft MEMORY.md' in line for line in retained_records['lines'])
    key(b'\x1b[B', 'Draft', 'dirty-reselect-write')
    key(b'\x1b[B', 'Draft', 'dirty-reselect-draft')
    key(b'd', 'Separate y: discard', 'dirty-discard-again')
    records = key(b'y', 'write', 'dirty-discard-confirmed')
    assert not any('Draft MEMORY.md' in line for line in records['lines'])
    assert any('write' in line for line in records['lines'])
    assert any('set' in line for line in records['lines'])
    assert note.read_bytes() == payload
    key(b'\x1b', 'b bind', 'dirty-status-after-discard')
    key(b'm', 'MEMORY.md', 'dirty-list-fresh')
    observed = key(b'\r', 'explicitly adopt', 'dirty-read-fresh')
    assert any('first' in line for line in observed['lines'])
    assert not any('first-held' in line for line in observed['lines'])
    fresh = key(b'e', 'Ctrl+S', 'dirty-edit-fresh')
    assert any('first' in line for line in fresh['lines'])
    assert not any('first-held' in line for line in fresh['lines'])
    key(b'\x1b', 'explicitly adopt', 'dirty-close-clean-editor')
    key(b'\x1b', 'n new', 'dirty-close-read')
    key(b'\x1b', 'b bind', 'dirty-close-list')
    offset = len(tty.data)
    send(tty, b'\x1b', log)
    normal(tty, pane, log, 'dirty-returned', after=offset)
    fence(tty, receipt, log, 'dirty-final-ready')
    assert note.read_bytes() == payload
    assert b'-held' not in receipt.read_bytes() and payload not in receipt.read_bytes()
    leave(tty, s.start, s.attrs)
    (log / 'result.json').write_text(json.dumps({'passed': True, 'case': 'dirty-draft', 'pane': pane, 'run': s.run}) + '\n')

def case_dirty_detour(s):
    tty, log, pane, receipt, key = s.tty, s.log, s.pane, s.receipt, s.key
    bind_work(s)
    payload, note = initial_memo(s)
    key(b'\x13', 'Ctrl+S', 'detour-baseline-save')
    fixture.until(lambda: note.exists() and note.read_bytes() == payload, timeout=10)
    frame(tty, 'Saved (same context checked)', log, 'detour-baseline-checked', predicate=lambda f: f['lines'][0] == 'Local work')
    baseline_binding = s.call(['binding', 'status'])['result']
    key(b'\x1b[200~-detour-held\x1b[201~', 'first-detour-held', 'detour-edit')
    for trigger, label in [(b'\x1b', 'close'), (b'b', 'bind'), (b'c', 'clear')]:
        key(b'\x12', 'write', label + '-records')
        key(b'\x1b[B', 'write', label + '-select-write')
        key(b'r', 'explicitly adopt', label + '-observe')
        key(b'\x1b', 'n new', label + '-list')
        key(b'\x1b', 'b bind', label + '-status')
        key(trigger, 'Unsaved memo', label + '-guard')
        key(b'\r', 'first-detour-held', label + '-default-edit')
        assert note.read_bytes() == payload
        assert s.call(['binding', 'status'])['result'] == baseline_binding
    key(b'\x1b', 'Unsaved memo', 'detour-retain-prompt')
    offset = len(tty.data)
    send(tty, b'h', log)
    normal(tty, pane, log, 'detour-retained-close', after=offset)
    fence(tty, receipt, log, 'detour-return-ready')
    assert note.read_bytes() == payload
    assert s.call(['binding', 'status'])['result'] == baseline_binding
    assert b'-detour-held' not in receipt.read_bytes() and payload not in receipt.read_bytes()
    before = receipt.read_bytes()
    send(tty, b'AFTER_DETOUR', log)
    fixture.until(lambda: b'AFTER_DETOUR' in receipt.read_bytes()[len(before):], timeout=5)
    leave(tty, s.start, s.attrs)
    (log / 'result.json').write_text(json.dumps({'passed': True, 'case': 'dirty-detour', 'pane': pane, 'run': s.run}) + '\n')

def case_dirty_retired_quit(s):
    tty, log, pane, receipt, key = s.tty, s.log, s.pane, s.receipt, s.key
    bind_work(s)
    payload, note = initial_memo(s)
    key(b'\x13', 'Ctrl+S', 'retired-quit-save')
    fixture.until(lambda: note.exists() and note.read_bytes() == payload, timeout=10)
    frame(tty, 'Saved (same context checked)', log, 'retired-quit-checked', predicate=lambda f: f['lines'][0] == 'Local work')
    binding = s.call(['binding', 'status'])['result']
    key(b'\x1b[200~-retired-held\x1b[201~', 'first-retired-held', 'retired-quit-edit')
    key(b'\x1b', 'Unsaved memo', 'retired-quit-retain-prompt')
    offset = len(tty.data)
    send(tty, b'h', log)
    normal(tty, pane, log, 'retired-quit-first-close', after=offset)
    fence(tty, receipt, log, 'retired-quit-first-ready')
    key(b'\x02b', 'bound', 'retired-quit-reopen')
    shown = key(b'\x02q', 'Unsaved memo', 'retired-quit-prompt')
    assert any('p:' + pane[:8] in line for line in shown['lines'])
    retained = key(b'\r', 'Read-only retained draft', 'retired-quit-default-retained')
    assert any('first-retired-held' in line for line in retained['lines'])
    writes = len([line for line in tty.git_tap.starts if line.startswith(b'POST /api/v1/work/memory ')])
    key(b'\x13', 'Read-only retained draft', 'retired-quit-save-denied')
    assert len([line for line in tty.git_tap.starts if line.startswith(b'POST /api/v1/work/memory ')]) == writes
    assert note.read_bytes() == payload and s.call(['binding', 'status'])['result'] == binding
    key(b'\x02q', 'Unsaved memo', 'retired-quit-again')
    offset = len(tty.data)
    send(tty, b'h', log)
    normal(tty, pane, log, 'retired-quit-final-close', after=offset)
    fence(tty, receipt, log, 'retired-quit-final-ready')
    assert note.read_bytes() == payload and s.call(['binding', 'status'])['result'] == binding
    assert b'-retired-held' not in receipt.read_bytes() and payload not in receipt.read_bytes()
    before = receipt.read_bytes()
    send(tty, b'AFTER_RETIRED', log)
    fixture.until(lambda: b'AFTER_RETIRED' in receipt.read_bytes()[len(before):], timeout=5)
    leave(tty, s.start, s.attrs)
    (log / 'result.json').write_text(json.dumps({'passed': True, 'case': 'dirty-retired-quit', 'pane': pane, 'run': s.run}) + '\n')

def case_cross_project(s):
    case_basic(s)
    workspaces = {item['id']: item for item in snapshot(s.url, s.cookie)['workspaces']}
    assert workspaces[s.workspace]['project_dir'] is None
    assert workspaces[s.target_workspace]['project_dir'] == str(s.project)
    memory = s.project / '.soda' / 'agent-memory'
    assert (memory / s.pane / 'MEMORY.md').read_bytes() == '日本語-updated\r\n\tfirst'.encode()
    assert not (memory / s.target_pane).exists()
    assert not (s.root / '.soda' / 'agent-memory').exists()
    result=json.loads((s.log/'result.json').read_text())
    result.update(case='cross-project',source_workspace=s.workspace,target_workspace=s.target_workspace,target_pane=s.target_pane)
    (s.log/'result.json').write_text(json.dumps(result,indent=2)+'\n')

CASES = {'basic': case_basic, 'edges': case_edges, 'run-loss': case_run_loss, 'connection': case_connection, 'narrow': case_narrow, 'cross-project': case_cross_project, 'dirty-draft': case_dirty_draft, 'dirty-detour': case_dirty_detour, 'dirty-retired-quit': case_dirty_retired_quit}

def main():
    if len(sys.argv) < 4:
        raise SystemExit('usage: smoke_terminal_local_work.py SODA SODACTL NEW_LOGDIR [CASE ...]')
    soda, cli = (Path(arg).resolve(strict=True) for arg in sys.argv[1:3])
    output = Path(sys.argv[3]).resolve()
    selected = sys.argv[4:] or list(CASES)
    if any(name not in CASES for name in selected) or len(set(selected)) != len(selected):
        raise SystemExit('unknown or repeated case; choose: ' + ', '.join(CASES))
    assert not output.exists()
    output.mkdir()
    for name in selected:
        for explicit in ((True, False) if name == 'basic' else (True,)):
            log = output / name / ('explicit' if explicit else 'default')
            log.parent.mkdir(parents=True, exist_ok=True)
            with work_session(soda, cli, log, explicit, cross_project=(name == 'cross-project')) as session:
                CASES[name](session)
            print(f'{name} {"explicit" if explicit else "default"}: passed', flush=True)

if __name__ == '__main__':
    main()
