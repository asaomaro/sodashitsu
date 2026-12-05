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
