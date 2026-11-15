import { describe, expect, it } from 'vitest';
import { registrationBody, registrationEdit, registrationRecord, registrationSource, registrationTarget, sameRegistrationTarget, matchesRegistration,registrationTerminal } from '../src/registrations';
import { operationRecord } from '../src/extensions';
import { ProtocolError } from '../src/protocol';
import { extensionEntry, extensionRecord } from './extension-fixtures';
import { registrationRecordFixture, registrationSourceFixture } from './registration-fixtures';
import { P, W } from './fixtures';
const user={scope:'user'} as const;
describe('current registration wire and raw entry ownership',()=>{
  it('reads complete current native and Node sources, missing sources and fixed diagnostics',()=>{
    const source=registrationSourceFixture();expect(registrationSource(source)).toEqual(source);
    const missing={...source,exists:false,document:{schema_version:1,extensions:[]}};expect(registrationSource(missing)).toEqual(missing);
    const project={...source,target:{scope:'project',workspace_id:W},root:'/tmp/project',document:{schema_version:1,extensions:[{...extensionEntry(),execution:{kind:'javascript',script:'/tmp/peer.mjs',args:[],node:null}}]}};
    expect(registrationSource(project)).toEqual(project);
    for(const status of ['invalid','unreadable','unsafe']){
      const diagnostic={...source,status,exists:null,version:null,document:null,problem:`configuration_${status}`};expect(registrationSource(diagnostic)).toEqual(diagnostic);
    }
  });
  it('rejects noncanonical targets and source envelopes, contradictory diagnostic fields and duplicate entries',()=>{
    for(const target of [{scope:'user',root:'/tmp'},{scope:'project',workspace_id:W.replaceAll('-','')},{scope:'project',workspace_id:W.toUpperCase().replace('3333','ABCD')},{scope:'project',workspace_id:'00000000-0000-0000-0000-000000000000'},{scope:'project',workspace_id:W,path:'/tmp'}])expect(()=>registrationTarget(target)).toThrow(ProtocolError);
    const s=registrationSourceFixture();
    for(const value of [{...s,extra:1},{...s,root:'/tmp'},{...s,version:'A'.repeat(64)},{...s,exists:null},{...s,exists:false},{...s,problem:'bad'},
      {...s,status:'unsafe',document:null,version:null,exists:null,problem:'configuration_invalid'},
      {...s,document:{schema_version:2,extensions:[]}},{...s,document:{schema_version:1,extensions:[extensionEntry(),extensionEntry()]}},
      {...s,document:{schema_version:1,extensions:[{...extensionEntry(),command:'/old'}]}},
      {...s,target:{scope:'project',workspace_id:W},root:'/tmp',document:{schema_version:1,extensions:[{...extensionEntry(),cwd:'/tmp'}]}}])expect(()=>registrationSource(value)).toThrow(ProtocolError);
    expect(sameRegistrationTarget(user,{scope:'project',workspace_id:W})).toBe(false);
  });
  it('bounds complete canonical document bytes and entries without a 64KiB read envelope assumption',()=>{
    const source=registrationSourceFixture();
    const entries=Array.from({length:16},(_,i)=>({...extensionEntry(),id:`e${i}`,execution:{kind:'native',program:'/tmp/peer',args:['日'.repeat(1200)]}}));
    expect(registrationSource({...source,document:{schema_version:1,extensions:entries}}).document!.extensions).toHaveLength(16);
    expect(()=>registrationSource({...source,document:{schema_version:1,extensions:[...entries,{...extensionEntry(),id:'extra'}]}})).toThrow(ProtocolError);
    const oversized=entries.map(e=>({...e,execution:{...e.execution,args:['日'.repeat(1600)]}}));
    expect(()=>registrationSource({...source,document:{schema_version:1,extensions:oversized}})).toThrow(ProtocolError);
  });
  it('preserves exact duplicate keys, numeric overflow and escapes for native server rejection',()=>{
    for(const raw of [' { "id":"sample", "enabled":false, "enabled":true }\n','{"id":"sample","execution":{"args":[1e400]}}','{"id":"sample","description":"\\ud800"}','{"id":"sample","description":"\\u65e5本🦀"}']){
      const body=registrationBody(P,user,'a'.repeat(64),{kind:'replace',id:'sample',raw});
      expect(body).toContain('"entry":'+raw+'}}');expect(body).toContain('"version":"'+'a'.repeat(64)+'"');
    }
  });
  it('rejects mismatched immutable IDs, malformed raw roots, literal invalid scalars and byte overflow before send',()=>{
    for(const raw of ['{"id":"other"}','[]','null','{"id":"sample",}','{"id":"sample","description":"'+String.fromCharCode(0xd800)+'"}','{"id":"sample","description":"'+'日'.repeat(22000)+'"}'])expect(()=>registrationEdit({kind:'replace',id:'sample',raw})).toThrow(ProtocolError);
    expect(()=>registrationEdit({kind:'remove',id:'sample',raw:'{}'})).toThrow(ProtocolError);
    expect(JSON.parse(registrationBody(P,user,'a'.repeat(64),{kind:'remove',id:'sample'})).edit).toEqual({kind:'remove',id:'sample'});
  });
  it('keeps the new operation domain separate and checks metadata, effects and completion',()=>{
    const r=registrationRecordFixture();expect(registrationRecord(r)).toEqual(r);expect(()=>operationRecord(r)).toThrow(ProtocolError);expect(()=>registrationRecord(extensionRecord())).toThrow(ProtocolError);
    for(const status of ['queued','running','uncertain'])expect(registrationRecord({...r,status,write_id:null,changed:null,effect:status==='queued'?'none':'unknown'}).status).toBe(status);
    const noop={...r,changed:false,effect:'none'};expect(registrationRecord(noop).changed).toBe(false);
    expect(registrationRecord({...r,status:'failed',changed:null,error:'configuration_changed',effect:'unknown',cleanup_incomplete:true}).cleanup_incomplete).toBe(true);
    for(const bad of [{...r,key:'registration:user:other'},{...r,change:{...r.change,may_stop_run:false}},{...r,change:{...r.change,target:{scope:'project',workspace_id:W}}},{...r,write_id:null},{...r,effect:'unknown'},{...r,cleanup_incomplete:true},{...r,status:'queued',changed:null,write_id:null,effect:'unknown'},{...r,status:'failed',changed:null,error:'old_alias'}])expect(()=>registrationRecord(bad)).toThrow(ProtocolError);
    expect(matchesRegistration(registrationRecord(r),user,'a'.repeat(64),{kind:'replace',id:'sample'})).toBe(true);
    expect(matchesRegistration(registrationRecord(r),user,'b'.repeat(64),{kind:'replace',id:'sample'})).toBe(false);
  });
  it('retains file effect and cleanup on settled cancellation or timeout without claiming an unchanged file',()=>{
    const r=registrationRecordFixture();
    for(const status of ['cancelled','timed_out'])for(const effect of ['none','unknown','replaced']){
      const value={...r,status,error:status,changed:null,effect,cleanup_incomplete:true};
      const record=registrationRecord(value);expect(record.effect).toBe(effect);expect(record.cleanup_incomplete).toBe(true);expect(registrationTerminal(record)).toBe(true);
      expect(()=>registrationRecord({...value,changed:false})).toThrow(ProtocolError);
      expect(()=>registrationRecord({...value,error:'busy'})).toThrow(ProtocolError);
    }
    expect(registrationRecord({...r,status:'rejected',write_id:null,changed:null,error:'unavailable',effect:'none'}).error).toBe('unavailable');
  });
});
