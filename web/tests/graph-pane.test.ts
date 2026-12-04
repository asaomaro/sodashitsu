import { describe, expect, it } from 'vitest';
import { paneAdd, paneOptions, paneReceipt, paneResultLabels, paneSettled } from '../src/graph-pane';

const id='00000000-0000-4000-8000-000000000001', other='00000000-0000-4000-8000-000000000002';
const request=paneAdd({boot_id:id,operation_id:other,workspace_id:id,tab_id:other,anchor_pane_id:id,target_stamp:'a'.repeat(64),name:'pane',kind:'claude',agent_name:null,supervisor:null});
const ready={boot_id:id,operation_id:other,attempt:1,phase:'ready',location:{workspace_id:id,tab_id:other,pane_id:id,run_id:other},reason:null,name_result:{status:'pending',name:'claude-1'}};
describe('graph pane current protocol',()=>{
  it('checks candidate kinds and closed shape',()=>{
    const value={boot_id:id,operation_id:other,anchor_pane_id:id,target_stamp:'a'.repeat(64),engines:['claude']};
    expect(paneOptions(value).engines).toEqual(['claude']);
    expect(()=>paneOptions({...value,engines:['claude','claude']})).toThrow();
    expect(()=>paneOptions({...value,extra:1})).toThrow();
  });
  it('requires nullable fields and correlates kind, target and names',()=>{
    expect(paneSettled(paneReceipt(ready,request))).toBe(false);
    expect(paneSettled(paneReceipt({...ready,name_result:{status:'bound',name:'claude-1',agent_id:id}},request))).toBe(true);
    expect(()=>paneReceipt({...ready,name_result:{status:'bound',name:'codex-1',agent_id:id}},request)).toThrow();
    expect(()=>paneReceipt({...ready,location:{...ready.location,workspace_id:other}},request)).toThrow();
    const {name_result:_,...missing}=ready;
    expect(()=>paneReceipt(missing,request)).toThrow();
    expect(()=>paneReceipt({...ready,name_result:null},request)).toThrow();
  });
  it('validates phase and name conflict combinations',()=>{
    expect(()=>paneReceipt({...ready,phase:'starting'},request)).toThrow();
    expect(()=>paneReceipt({...ready,phase:'rejected',location:null,reason:'name_conflict',name_result:{status:'failed',name:'claude-1',reason:'capacity'}},request)).toThrow();
    expect(()=>paneAdd({...request,name:'\n'})).toThrow();
    expect(()=>paneAdd({...request,agent_name:' '})).toThrow();
  });
  it('describes OS start, supervision and naming independently',()=>{
    const r=paneReceipt({...ready,phase:'unknown',reason:'outcome_unknown'},request);
    expect(paneResultLabels(r,id)).toMatchObject({creation:'保存済み',start:'OS 起動済み',supervision:'設定を確認できません',name:'確認中（claude-1）'});
    expect(paneResultLabels(paneReceipt({...ready,name_result:{status:'bound',name:'claude-1',agent_id:id}},request),null).name).toBe('確定: claude-1');
  });
});
