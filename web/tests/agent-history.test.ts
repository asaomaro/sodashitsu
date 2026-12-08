import { expect, it } from 'vitest';
import { historyCatalogue, historyChild, historyQuery } from '../src/agent-history';
import { P, R, T, W } from './fixtures';

it('validates bounded current catalogue, query and child identity', () => {
  const row = {kind:'claude', session_id:'thread-1', title:'hello', cwd:null, updated_at:1};
  expect(historyCatalogue({sessions:[row], partial:false}).sessions[0]).toEqual(row);
  for (const invalid of [{...row, cwd:undefined}, {...row, session_id:'-flag'}, {...row, kind:'other'}])
    expect(() => historyCatalogue({sessions:[invalid], partial:false})).toThrow();
  expect(historyQuery({query:'\u0001'.repeat(200)}).query).toHaveLength(200);
  expect(() => historyQuery({query:'😀'.repeat(101)})).toThrow();
  const source = {workspace_id:W,pane_id:P,run_id:R};
  expect(() => historyChild({workspace_id:W,tab_id:T,pane_id:R,run_id:P}, source)).toThrow();
});

it('validates Copilot session IDs against their kind without changing the spelling', async () => {
  const { historyResumeParams } = await import('../src/agent-history');
  const id = 'F273B50F-F048-4947-81E0-68C86D4F239D';
  const copilot = {kind:'copilot',session_id:id,title:'Copilot',cwd:'/tmp/project',updated_at:1} as const;
  const claude = {kind:'claude',session_id:'thread_1',title:'Claude',cwd:null,updated_at:2} as const;
  expect(historyCatalogue({sessions:[claude,copilot],partial:false}).sessions).toEqual([claude,copilot]);
  expect(historyQuery({kind:'copilot',query:'project'})).toEqual({kind:'copilot',query:'project',limit:100});
  expect(historyResumeParams({workspace_id:W,pane_id:P,run_id:R},copilot).session_id).toBe(id);
  for (const bad of ['00000000-0000-0000-0000-000000000000','F273B50F','-flag','f273b50ff048494781e068c86d4f239d']) {
    expect(() => historyCatalogue({sessions:[{...copilot,session_id:bad}],partial:false})).toThrow();
    expect(() => historyResumeParams({workspace_id:W,pane_id:P,run_id:R},{...copilot,session_id:bad})).toThrow();
  }
  expect(historyResumeParams({workspace_id:W,pane_id:P,run_id:R},claude).session_id).toBe('thread_1');
});

it('validates AGY history and resume session identity',async()=>{const {historyResumeParams}=await import('../src/agent-history');const row={kind:'agy',session_id:'f273b50f-f048-4947-81e0-68c86d4f239d',title:'test',cwd:null,updated_at:1} as const;expect(historyCatalogue({sessions:[row],partial:false}).sessions).toEqual([row]);expect(historyQuery({kind:'agy'}).kind).toBe('agy');expect(historyResumeParams({workspace_id:W,pane_id:P,run_id:R},row).session_id).toBe(row.session_id);expect(()=>historyCatalogue({sessions:[{...row,session_id:'bad'}],partial:false})).toThrow();});

it('requires UUIDv7 for Muse history',()=>{const row={kind:'muse',session_id:'0194a84a-2940-7af2-8c9c-b12c8b7a1234',title:'Muse',cwd:null,updated_at:1};expect(historyCatalogue({sessions:[row],partial:false}).sessions[0]).toEqual(row);expect(historyQuery({kind:'muse'}).kind).toBe('muse');expect(()=>historyCatalogue({sessions:[{...row,session_id:'f273b50f-f048-4947-81e0-68c86d4f239d'}],partial:false})).toThrow();});
