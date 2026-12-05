import { expect, it } from 'vitest';
import { codexChildren, codexHistory } from '../src/codex-children';
const target={workspace_id:'11111111-1111-4111-8111-111111111111',pane_id:'22222222-2222-4222-8222-222222222222',run_id:'33333333-3333-4333-8333-333333333333'};
const source={kind:'codex',session_id:'session',report_revision:'44444444-4444-4444-8444-444444444444'} as const;
const row={version:1,...target,source,status:'ok',count:1,count_basis:'alive',agents:[{agent_id:'child:1',started_at_ms:null,agent_type:null,description:null,state:'unknown',model:null,model_basis:null,reasoning_effort:null,reasoning_effort_basis:null}],list_truncated:false,count_incomplete:false};
it('preserves Codex alive unknown and refuses wrong source and fabricated state',()=>{
  expect(codexChildren(row,target,source)).toMatchObject({count:1,count_basis:'alive',agents:[{agent_id:'child:1',state:'unknown',started_at_ms:null}]});
  expect(()=>codexChildren({...row,agents:[{...row.agents[0],state:'invented'}]},target,source)).toThrow();
  expect(()=>codexChildren({...row,source:{...source,session_id:'other'}},target,source)).toThrow();
  expect(codexChildren({...row,status:'pending',count:null,count_basis:null,agents:[]},target,source).count).toBeNull();
});
it('accepts only bounded formal terminal history for the exact parent',()=>{
  const item={entry_id:'55555555-5555-4555-8555-555555555555',agent_id:'child:1',terminal_status:'completed',started_at_ms:1,ended_at_ms:2,description:null,agent_type:null};
  const history={version:1,...target,source,status:'ok',items:[item],offset:1,revision:'66666666-6666-4666-8666-666666666666',reset:false,more:false,omitted_before:false,incomplete:true};
  expect(codexHistory(history,target,source)).toMatchObject({status:'ok',items:[{id:'child:1',terminalStatus:'completed'}],incomplete:true});
  expect(()=>codexHistory({...history,items:[{...item,terminal_status:'working'}]},target,source)).toThrow();
  expect(()=>codexHistory({...history,source:{...source,report_revision:'77777777-7777-4777-8777-777777777777'}},target,source)).toThrow();
  expect(()=>codexHistory({...history,items:[item,item]},target,source)).toThrow();
});

it('accepts only actual turn metadata and matching provenance',()=>{
  const actual={...row.agents[0],state:'working',model:'gpt-6.2-test',model_basis:'turn',reasoning_effort:'high',reasoning_effort_basis:'turn'};
  expect(codexChildren({...row,agents:[actual]},target,source).agents[0]).toMatchObject(actual);
  expect(()=>codexChildren({...row,agents:[{...actual,model_basis:null}]},target,source)).toThrow();
  expect(()=>codexChildren({...row,agents:[{...actual,reasoning_effort:'invented'}]},target,source)).toThrow();
  expect(()=>codexChildren({...row,agents:[{...actual,model:null}]},target,source)).toThrow();
  expect(codexChildren({...row,agents:[{...actual,model:'gpt:test[abc123]'}]},target,source).agents[0]?.model).toBe('gpt:test[abc123]');
  expect(()=>codexChildren({...row,agents:[{...actual,model:'x'.repeat(65)}]},target,source)).toThrow();
  expect(()=>codexChildren({...row,agents:[{...actual,model:'gpt[bad-flag]'}]},target,source)).toThrow();
});
