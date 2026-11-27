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
