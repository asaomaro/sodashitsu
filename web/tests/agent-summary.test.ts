import {describe,expect,it} from 'vitest';
import {conversationSource,conversationSummary,summarySettings,summarySubscription} from '../src/agent-summary';

const id='AB000000-0000-4000-8000-000000000001';
const source={kind:'copilot',session_id:id} as const;
const saved={source_kind:'copilot',source_session_id:id,kind:'claude',model:'fixture',effort:'medium',session_id:'runner_session',text:'saved',updated_at_ms:1,stale:false,partial:false};
describe('summary input source is independent of the runner',()=>{
 it('strictly checks Copilot IDs and retains source identity',()=>{
  expect(conversationSource(source)).toEqual(source);
  expect(summarySubscription({subscription_id:'20000000-0000-4000-8000-000000000001',source},'20000000-0000-4000-8000-000000000001')).toEqual(source);
  expect(conversationSummary(saved,source)).toMatchObject({source_kind:'copilot',source_session_id:id,kind:'claude',session_id:'runner_session'});
  for(const session_id of ['session','00000000-0000-0000-0000-000000000000','../record'])expect(()=>conversationSource({kind:'copilot',session_id})).toThrow();
  expect(()=>conversationSummary({...saved,source_session_id:'bad'},source)).toThrow();
  expect(()=>conversationSummary({...saved,source_session_id:'ab000000-0000-4000-8000-000000000002'},source)).toThrow();
  expect(()=>conversationSummary({...saved,source_kind:'codex'},source)).toThrow();
 });
 it('does not widen runner settings or its dedicated session ID',()=>{
  expect(()=>summarySettings({kind:'copilot',model:'fixture',effort:'medium'})).toThrow();
  expect(()=>conversationSummary({...saved,session_id:'../unsafe'},source)).toThrow();
 });
});
