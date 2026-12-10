import { describe, expect, it } from 'vitest';
import { approvalHistory, candidate, catalog, change, extensionLog, isTerminal, operationRecord } from '../src/extensions';
import { ProtocolError } from '../src/protocol';
import { extensionCandidate, extensionRecord, extensionRow } from './extension-fixtures';
describe('current extension responses',()=>{
  it('preserves current managed references and rejects malformed package metadata',()=>{
    const reference={storage_version:1,install_id:'12345678-1234-4234-8234-123456789abc',digest:'a'.repeat(64),registration_digest:'b'.repeat(64)};
    const plain=extensionCandidate(),managed={...plain,entry:{...plain.entry,package:reference}};
    expect(candidate(managed)).toEqual(managed);expect(candidate(plain)).toEqual(plain);
    for(const bad of [null,{}, {...reference,storage_version:2},{...reference,install_id:'../escape'},{...reference,install_id:'00000000-0000-0000-0000-000000000000'},{...reference,digest:'A'.repeat(64)},{...reference,registration_digest:'x'}, {...reference,legacy:true}]){
      expect(()=>candidate({...managed,entry:{...managed.entry,package:bad}})).toThrow(ProtocolError);
    }
  });
  it('preserves every registration field and distinct configured/approval/user-disabled states',()=>{
    const c=extensionCandidate();expect(candidate(c)).toEqual(c);
    const row={...extensionRow(),configured_enabled:false,disabled_by_user:true,decision:'pending'};
    expect(catalog({ready:true,problem:null,sources:[{scope:'user',root:null,config_path:'/tmp/extensions.json'}],extensions:[row],problems:[],problems_omitted:0}).extensions[0]).toEqual(row);
    const project={...c,scope:'project',root:'/tmp/project',decision:'pending'};expect(candidate(project)).toEqual(project);
  });
  it('preserves unavailable and bounded live display counts',()=>{
    const row=extensionRow(),base={ready:true,problem:null,sources:[{scope:'user',root:null,config_path:'/tmp/extensions.json'}],extensions:[row],problems:[],problems_omitted:0};
    for(const display_count of [null,0,1,16])expect(catalog({...base,extensions:[{...row,display_count}]}).extensions[0]!.display_count).toBe(display_count);
    for(const display_count of [-1,17,1.5,'1'])expect(()=>catalog({...base,extensions:[{...row,display_count}]})).toThrow(ProtocolError);
  });
  it('rejects unknown envelopes, digest, malformed full registration and contradictory scope/root',()=>{
    const c=extensionCandidate();
    for(const bad of [{...c,other:1},{...c,digest:'A'.repeat(64)},{...c,root:'/tmp'},{...c,scope:'project'},
      {...c,entry:{...c.entry,execution:{kind:'native',program:'/tmp',args:[],node:null}}},
      {...c,entry:{...c.entry,allow:['unknown']}},{...c,entry:{...c.entry,views:[{id:'bad'}]}}])expect(()=>candidate(bad)).toThrow(ProtocolError);
    for(const bad of [{kind:'approve',extra:true},{kind:'enabled'},{kind:'revoke',enabled:false}])expect(()=>change(bad)).toThrow(ProtocolError);
  });
  it('accepts current Unicode scalar description/title limits including astral characters',()=>{
    const c=extensionCandidate();const view={title:'🦀'.repeat(80),display:'main',mobile_display:null,terminal_display:null,requires_project:false};
    const value={...c,entry:{...c.entry,description:'日'.repeat(200),main_view:view,views:[{id:'v',title:'日'.repeat(80),placements:['right'],targets:['pane'],assistant:false,requires_project:false,terminal:null}]}};
    expect(candidate(value)).toEqual(value);
    expect(()=>candidate({...value,entry:{...value.entry,description:'日'.repeat(201)}})).toThrow(ProtocolError);
    expect(()=>candidate({...value,entry:{...value.entry,main_view:{...view,title:'🦀'.repeat(81)}}})).toThrow(ProtocolError);
  });
  it('rejects duplicate permissions and empty or repeated view placements/targets',()=>{
    const c=extensionCandidate(),view={id:'v',title:'view',placements:['right'],targets:['pane'],assistant:false,requires_project:false,terminal:null};
    for(const entry of [{...c.entry,allow:['script-html','script-html']},...[
      {...view,placements:[]},{...view,targets:[]},{...view,placements:['right','right']},{...view,targets:['pane','pane']},
    ].map(v=>({...c.entry,views:[v]})),{...c.entry,views:[view,view]}])expect(()=>candidate({...c,entry})).toThrow(ProtocolError);
  });
  it('bounds total argument bytes separately from each argument',()=>{
    const c=extensionCandidate();
    const value={...c,entry:{...c.entry,execution:{...c.entry.execution,args:Array(4).fill('日'.repeat(2730))}}};
    expect(candidate(value)).toEqual(value);
    expect(()=>candidate({...c,entry:{...c.entry,execution:{...c.entry.execution,args:Array(5).fill('x'.repeat(8192))}}})).toThrow(ProtocolError);
  });
  it('bounds aggregate rows, rejects duplicate keys and validates last exit diagnostics',()=>{
    const row=extensionRow(),base={ready:true,problem:null,sources:[{scope:'user',root:null,config_path:'/tmp/extensions.json'}],extensions:[row],problems:[],problems_omitted:0};
    expect(()=>catalog({...base,extensions:[row,row]})).toThrow(ProtocolError);
    expect(()=>catalog({...base,extensions:Array.from({length:529},(_,i)=>({...row,key:`user:${i}`}))})).toThrow(ProtocolError);
    const last_exit={run_id:row.run_id,code:null,signal:9,at:100,reason:'stopped'};
    expect(catalog({...base,extensions:[{...row,last_exit}]}).extensions[0]!.last_exit).toEqual(last_exit);
    const maximum=Array.from({length:528},(_,i)=>({...row,key:`project:${String(i).padStart(8,'0')}:${'x'.repeat(620)}`,last_exit}));
    expect(catalog({...base,extensions:maximum}).extensions).toHaveLength(528);
  });
  it('accepts maximum bounded logs with multibyte text and rejects excess bytes or lines',()=>{
    const lines=Array.from({length:201},()=> '日'.repeat(1365)+'a');
    expect(extensionLog({key:'user:sample',lines,dropped:3}).lines).toHaveLength(201);
    expect(()=>extensionLog({key:'user:sample',lines:[...lines,'extra'],dropped:0})).toThrow(ProtocolError);
    expect(()=>extensionLog({key:'user:sample',lines:['日'.repeat(1366)],dropped:0})).toThrow(ProtocolError);
  });
  it('distinguishes queued, uncertain, completed and failed persistence outcomes',()=>{
    const r=extensionRecord();expect(isTerminal(operationRecord(r))).toBe(true);
    for(const status of ['queued','running','uncertain']){
      const value={...r,status,write_id:null,changed:null,effect:status==='queued'?'none':'unknown'};
      expect(isTerminal(operationRecord(value))).toBe(false);
    }
    expect(operationRecord({...r,status:'failed',changed:null,error:'persistence_failed',effect:'unknown',cleanup_incomplete:true}).cleanup_incomplete).toBe(true);
    expect(operationRecord({...r,status:'rejected',write_id:null,changed:null,error:'busy',effect:'none'}).error).toBe('busy');
    for(const bad of [{...r,write_id:null},{...r,effect:'unknown'},{...r,changed:null},{...r,status:'rejected'},
      {...r,status:'running',changed:null,error:'busy'}, {...r,status:'running',changed:null,effect:'none'},
      {...r,status:'cancelled',changed:null,error:'busy'}, {...r,status:'failed',changed:null,error:null}])expect(()=>operationRecord(bad)).toThrow(ProtocolError);
  });
});

it('retains bounded history and distinguishes unknown current approval from saved refusal',()=>{
  const record={key:'project:sample',root:'/project',id:'sample',state:'denied',at_ms:'18446744073709551615',digest:'a'.repeat(64),record_fingerprint:'b'.repeat(64),active:false};
  expect(approvalHistory({records:[record],problems:[]}).records[0]).toEqual(record);
  expect(()=>approvalHistory({records:[{...record,at_ms:'18446744073709551616'}],problems:[]})).toThrow();
  expect(()=>approvalHistory({records:[record,record],problems:[]})).toThrow();
  expect(change({kind:'revoke_record'})).toEqual({kind:'revoke_record'});
  expect(operationRecord({...extensionRecord(),change:{kind:'revoke_record'},status:'failed',changed:null,error:'approval_changed',effect:'none'}).error).toBe('approval_changed');
});
