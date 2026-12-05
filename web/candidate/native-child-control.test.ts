import { expect, it, vi } from 'vitest';
import { NativeChildControl } from './native-child-control';
import type { NativeComposition } from './native-composition';
it('fences the exact parent report and current child before dispatch',async()=>{
  let parent=true,member=true;
  const owner={pane:{workspace_id:'w',pane_id:'p',run_id:'r'},source:{kind:'codex'},current:()=>parent};
  const preview=vi.fn(async(_p:unknown,_a:unknown,_r:unknown,before:()=>boolean)=>{if(!before())throw Error('stale');return {mode:'parent-draft',reason:'transport-unavailable'};});
  const send=vi.fn(async(_p:unknown,_a:unknown,_r:unknown,_l:unknown,_q:unknown,_t:unknown,before:()=>boolean)=>{if(!before())throw Error('stale');return {status:'accepted',reason:'accepted',turnId:'turn'};});
  const native={parentPromptTarget:()=>owner,childTranscriptTarget:()=>({before:()=>member}),client:{previewChildControl:preview,sendChildControl:send}} as unknown as NativeComposition;
  const port=new NativeChildControl(native,'p','a','r');await port.preview();member=false;
  await expect(port.send({leaseId:'l',requestId:'q',text:'hello'})).rejects.toThrow('stale');
  member=true;parent=false;await expect(port.preview()).rejects.toThrow('stale');
});
it('does not issue a native query for unsupported providers',async()=>{
  const query=vi.fn(),native={parentPromptTarget:()=>({source:{kind:'claude'}}),childTranscriptTarget:()=>({}),client:{previewChildControl:query}} as unknown as NativeComposition;
  expect(await new NativeChildControl(native,'p','a','r').preview()).toEqual({mode:'parent-draft',reason:'transport-not-connected'});expect(query).not.toHaveBeenCalled();
});

it('retires the captured report even if membership remains present',()=>{
  let reportCurrent=true,member=true;
  const native={parentPromptTarget:()=>({source:{kind:'codex'},current:()=>reportCurrent}),childTranscriptTarget:()=>({before:()=>member}),client:{}} as unknown as NativeComposition;
  const port=new NativeChildControl(native,'p','a','r');
  expect(port.current()).toBe(true);member=false;expect(port.current()).toBe(true);
  reportCurrent=false;expect(port.current()).toBe(false);
});
