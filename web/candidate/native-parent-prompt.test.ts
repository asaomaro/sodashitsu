import { expect, it } from 'vitest';
import { NativeComposition } from './native-composition';
it('keeps the chosen report revision when the same run clears to another conversation',()=>{
  let live=true;
  const owner={pane:{workspace_id:'w',pane_id:'p',run_id:'r'},instance:'agent',source:{kind:'codex',session_id:'same-session'},current:()=>live};
  const source={...owner.source,report_revision:'first'};
  const subagents=new Map([['p',{instance:'agent',snapshot:{provider:'codex',source}}]]);
  const fake={subagentTarget:()=>owner,subagents};
  const capture=()=>NativeComposition.prototype.parentPromptTarget.call(fake as unknown as NativeComposition,'p','first');
  const selected=capture();expect(selected?.source).toEqual(source);expect(selected?.current()).toBe(true);
  subagents.set('p',{instance:'agent',snapshot:{provider:'codex',source:{...source,report_revision:'second'}}});
  expect(selected?.current()).toBe(false);expect(capture()).toBeNull();
  live=false;expect(selected?.current()).toBe(false);
});

it('keeps provider transcript and usage independent without enabling parent prompt',()=>{
 const source={kind:'muse',session_id:'01991c52-9c00-7000-8000-000000000001',report_revision:'first'} as const;
 const owner={pane:{workspace_id:'w',pane_id:'p',run_id:'r'},instance:'agent',source,current:()=>true};
 const child={agent_id:'child',started_at_ms:10,transcript_available:true,usage_available:false};
 const snapshot={provider:'muse',source,agents:[child]};
 const subagents=new Map([['p',{instance:'agent',snapshot}]]);
 const fake={subagentTarget:()=>owner,subagents,childSelectionTarget:(NativeComposition.prototype as any).childSelectionTarget};
 const t=NativeComposition.prototype.childTranscriptTarget.call(fake as unknown as NativeComposition,'p','child','first');
 expect(t?.before()).toBe(true);expect(NativeComposition.prototype.childUsageTarget.call(fake as unknown as NativeComposition,'p','child','first',10)).toBeNull();
 expect(NativeComposition.prototype.parentPromptTarget.call(fake as unknown as NativeComposition,'p','first')).toBeNull();
 child.transcript_available=false;expect(t?.before()).toBe(false);
});

it('keeps history target for a current unavailable active count and retires it with the source',()=>{
 const source={kind:'muse',session_id:'01991c52-9c00-7000-8000-000000000001',report_revision:'first'} as const;
 const owner={pane:{workspace_id:'w',pane_id:'p',run_id:'r'},instance:'agent',source,current:()=>true};
 const snapshot={provider:'muse',source,history_available:true,status:'unavailable',count:null};
 const subagents=new Map([['p',{instance:'agent',snapshot}]]);
 const fake={subagentTarget:()=>owner,subagents};
 const selected=NativeComposition.prototype.codexHistoryTarget.call(fake as unknown as NativeComposition,'p');expect(selected?.current()).toBe(true);
 subagents.set('p',{instance:'agent',snapshot:{...snapshot,history_available:false}});expect(selected?.current()).toBe(false);
});

it('keeps Grok usage bound to the displayed attempt before the first open',()=>{
 const source={kind:'grok',session_id:'parent',report_revision:'first'} as const;
 const owner={pane:{workspace_id:'w',pane_id:'p',run_id:'r'},instance:'agent',source,current:()=>true};
 const child={agent_id:'same',started_at_ms:10,transcript_available:false,usage_available:true,birth_witness:'a'.repeat(64)};
 const snapshot={provider:'grok',source,agents:[child]};
 const subagents=new Map([['p',{instance:'agent',snapshot}]]);
 const fake={subagentTarget:()=>owner,subagents,childSelectionTarget:(NativeComposition.prototype as any).childSelectionTarget};
 const selected=NativeComposition.prototype.childUsageTarget.call(fake as unknown as NativeComposition,'p','same','first',10,undefined,child.birth_witness);
 expect(selected?.before()).toBe(true);
 child.birth_witness='b'.repeat(64);
 expect(selected?.before()).toBe(false);
 expect(NativeComposition.prototype.childUsageTarget.call(fake as unknown as NativeComposition,'p','same','first',10,undefined,'a'.repeat(64))).toBeNull();
 expect(NativeComposition.prototype.childTranscriptTarget.call(fake as unknown as NativeComposition,'p','same','first')).toBeNull();
});
