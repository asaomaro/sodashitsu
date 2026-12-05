import { describe, expect, it } from 'vitest';
import { applied, begun, capture, captureClose, prepared, rejected, verified, type Screen } from '../src/pane-transfer';
import { domain, C, P, R, T, W } from './fixtures';
import { ProtocolError } from '../src/protocol';
const D='00000000-0000-4000-8000-000000000099', N='00000000-0000-4000-8000-000000000098';
const hash=Array(32).fill(3);
const screen:Screen={workspace_id:W,tab_id:T,selected_pane_id:P,layout_digest:hash,visible_runs:[{pane_id:P,run_id:R}],input:{pane_id:P,run_id:R},saved_focus:null};
const projection={workspace_id:W,tab_id:T,selected_pane_id:P,layout:{kind:'pane',pane_id:P},zoomed_pane_id:null,terminal_ids:[P],visible_runs:screen.visible_runs,input:screen.input,saved_focus:null};
const source={screen,edit_connection_id:C,digest:hash};
const dest={kind:'new_tab' as const,workspace_id:W};
const choice={destination:dest,tab_label:null,anchor_id:null,disabled:null,digest:hash};
const after={kind:'after' as const,screen:{...screen,tab_id:N},edit_connection_id:C,previous_workspace_id:W,previous_tab_id:T,digest:hash};
const plan={source,destination:dest,choice_digest:hash,scope_digest:hash,reserved_id:N,closes_tab:true,closes_workspace:false,after,digest:hash};
const targets=[{workspace_id:W,label:'test',choices:[choice]}];
describe('pane transfer wire',()=>{
 it('matches the complete observed projection and rejects stale runs, layouts, ids and unknown fields',()=>{
  const response={screen,layout:projection.layout,zoomed_pane_id:null,terminal_ids:[P]};
  expect(capture(response,projection)).toEqual(screen);
  for(const wrong of [{...response,extra:true},{...response,layout:{kind:'pane',pane_id:D}},{...response,terminal_ids:[P,P]},{...response,screen:{...screen,input:null}}])expect(()=>capture(wrong,projection)).toThrow(ProtocolError);
 });
 it('validates close runs against logical visibility without weakening movement run checks',()=>{
  const response={screen,layout:projection.layout,zoomed_pane_id:null,terminal_ids:[P]};
  expect(captureClose(response,projection)).toEqual(screen);
  const stopped={...response,screen:{...screen,visible_runs:[],input:null}};
  expect(captureClose(stopped,projection).visible_runs).toEqual([]);
  expect(()=>capture(stopped,projection)).toThrow(ProtocolError);
  expect(()=>captureClose({...response,screen:{...screen,visible_runs:[{pane_id:D,run_id:R}],input:null}},projection)).toThrow(ProtocolError);
  expect(()=>captureClose({...response,screen:{...screen,visible_runs:[{pane_id:P,run_id:R},{pane_id:P,run_id:R}]}},projection)).toThrow(ProtocolError);
 });
 it('checks ownership, destinations, plans and echoes',()=>{
  const document=domain();
  expect(begun({op:'begun',source,source_label:'',targets},screen,C,document).source).toEqual(source);
  expect(()=>begun({op:'begun',source,source_label:'',targets},screen,D,document)).toThrow();
  expect(()=>begun({op:'begun',source,source_label:'',targets:[{...targets[0],workspace_id:D}]},screen,C,document)).toThrow();
  expect(prepared({op:'prepared',plan},source,choice,document)).toEqual(plan);
  expect(()=>prepared({op:'prepared',plan:{...plan,after:{...after,previous_tab_id:D}}},source,choice,document)).toThrow();
  applied({op:'applied',after},plan);expect(()=>applied({op:'applied',after:{...after,digest:Array(32).fill(4)}},plan)).toThrow();
  verified({op:'verified'});expect(()=>verified({op:'verified',extra:true})).toThrow();
 });
 it('accepts only matching typed status and rejection',()=>{expect(rejected(409,{status:'rejected',code:'target_changed'})).toBe('target_changed');expect(rejected(400,{status:'rejected',code:'target_changed'})).toBeNull();expect(rejected(409,{status:'rejected',code:'target_changed',extra:true})).toBeNull();});
});
