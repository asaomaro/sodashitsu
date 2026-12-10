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

it('requires provider proof flags and matches the current parent',()=>{
 const agy={kind:'agy',session_id:'11111111-1111-4111-8111-111111111111',report_revision:source.report_revision} as const;
 const agent={...row.agents[0],transcript_available:true,usage_available:false};
 const value={...row,source:agy,history_available:true,agents:[agent]};
 expect(codexChildren(value,target,agy)).toMatchObject({provider:'agy',history_available:true,agents:[{transcript_available:true,usage_available:false}]});
 expect(()=>codexChildren({...value,source:{...agy,session_id:'22222222-2222-4222-8222-222222222222'}},target,agy)).toThrow();
 const {usage_available: _usage,...missing}=agent;
 expect(()=>codexChildren({...value,agents:[missing]},target,agy)).toThrow();
 expect(()=>codexChildren({...value,history_available:'yes'},target,agy)).toThrow();
 const copilot={...agy,kind:'copilot'} as const;
 expect(()=>codexChildren({...value,source:copilot,agents:[agent]},target,copilot)).toThrow();
 expect(codexChildren({...value,source:copilot,agents:[{...agent,transcript_available:false}]},target,copilot).agents[0]?.usage_available).toBe(false);
});
it('preserves history transcript and usage independently',()=>{
 const muse={kind:'muse',session_id:'01991c52-9c00-7000-8000-000000000001',report_revision:source.report_revision} as const;
 const item={entry_id:'55555555-5555-4555-8555-555555555555',agent_id:'child:1',terminal_status:'completed',started_at_ms:1,ended_at_ms:2,description:null,agent_type:null,transcript_available:true,usage_available:false};
 const history={version:1,...target,source:muse,status:'ok',items:[item],offset:1,revision:'66666666-6666-4666-8666-666666666666',reset:false,more:false,omitted_before:false,incomplete:false};
 expect(codexHistory(history,target,muse).items[0]).toMatchObject({canRequestTranscript:true,canRequestUsage:false});
 expect(codexHistory({...history,items:[{...item,terminal_status:'error'}]},target,muse).items[0]?.terminalStatus).toBe('error');
 expect(()=>codexHistory({...history,items:[{...item,usage_available:null}]},target,muse)).toThrow();
 expect(()=>codexHistory({...history,source:{...muse,report_revision:'77777777-7777-4777-8777-777777777777'}},target,muse)).toThrow();
});

it('does not admit Copilot active reading or terminal usage',()=>{
 const copilot={kind:'copilot',session_id:'11111111-1111-4111-8111-111111111111',report_revision:source.report_revision} as const;
 const agent={...row.agents[0],transcript_available:false,usage_available:false};
 const active={...row,source:copilot,history_available:true,agents:[agent]};
 expect(codexChildren(active,target,copilot).agents[0]).toMatchObject({transcript_available:false,usage_available:false});
 expect(()=>codexChildren({...active,agents:[{...agent,usage_available:true}]},target,copilot)).toThrow();
 const item={entry_id:'55555555-5555-4555-8555-555555555555',agent_id:'child:1',terminal_status:'completed',started_at_ms:1,ended_at_ms:2,description:null,agent_type:null,transcript_available:true,usage_available:false};
 const history={version:1,...target,source:copilot,status:'ok',items:[item],offset:1,revision:'66666666-6666-4666-8666-666666666666',reset:false,more:false,omitted_before:false,incomplete:false};
 expect(codexHistory(history,target,copilot).items[0]).toMatchObject({canRequestTranscript:true,canRequestUsage:false});
 expect(()=>codexHistory({...history,items:[{...item,usage_available:true}]},target,copilot)).toThrow();
});

it('accepts only Muse current child model turn and effort session provenance',()=>{
 const muse={kind:'muse',session_id:'01991c52-9c00-7000-8000-000000000001',report_revision:source.report_revision} as const;
 const child={...row.agents[0],transcript_available:true,usage_available:true,model:'muse-model',model_basis:'turn',reasoning_effort:'high',reasoning_effort_basis:'session'};
 const value={...row,source:muse,history_available:true,agents:[child]};
 expect(codexChildren(value,target,muse).agents[0]).toMatchObject({model:'muse-model',model_basis:'turn',reasoning_effort:'high',reasoning_effort_basis:'session'});
 for(const bad of [{...child,model_basis:'session'},{...child,model:null},{...child,reasoning_effort_basis:'turn'},{...child,reasoning_effort:'invented'},{...child,model:'x'.repeat(65)}])expect(()=>codexChildren({...value,agents:[bad]},target,muse)).toThrow();
 const agy={...muse,kind:'agy',session_id:'11111111-1111-4111-8111-111111111111'} as const;
 expect(()=>codexChildren({...value,source:agy},target,agy)).toThrow();
});
it('binds Grok active usage to its displayed birth witness',()=>{
 const grok={kind:'grok',session_id:'11111111-1111-4111-8111-111111111111',report_revision:source.report_revision} as const;
 const agent={...row.agents[0],transcript_available:false,usage_available:true,birth_witness:'ab'.repeat(32),model:'grok model',model_basis:'creation',reasoning_effort:null,reasoning_effort_basis:null};
 const value={...row,source:grok,history_available:true,agents:[agent]};
 expect(codexChildren(value,target,grok).agents[0]).toMatchObject({birth_witness:agent.birth_witness,model:'grok model'});
 const {birth_witness:_w,...missing}=agent;
 expect(()=>codexChildren({...value,agents:[missing]},target,grok)).toThrow();
 expect(codexChildren({...value,agents:[{...missing,usage_available:false}]},target,grok).agents[0]?.usage_available).toBe(false);
 expect(()=>codexChildren({...value,agents:[{...agent,birth_witness:'AB'.repeat(32)}]},target,grok)).toThrow();
});
it('accepts Cursor formal history availability without active child rows',()=>{
 const cursor={kind:'cursor',session_id:'11111111-1111-4111-8111-111111111111',report_revision:source.report_revision} as const;
 const listed={...row,source:cursor,status:'unavailable',history_available:true,count:null,count_basis:null,agents:[],list_truncated:false,count_incomplete:true};
 expect(codexChildren(listed,target,cursor)).toMatchObject({provider:'cursor',status:'unavailable',history_available:true,count:null});
 const history={version:1,workspace_id:target.workspace_id,pane_id:target.pane_id,run_id:target.run_id,source:cursor,status:'ok',items:[{entry_id:source.report_revision,agent_id:'22222222-2222-4222-8222-222222222222',terminal_status:'completed',started_at_ms:10,ended_at_ms:null,description:null,agent_type:'explore',transcript_available:true,usage_available:true,model:'claude-4-sonnet',model_basis:'session',reasoning_effort:'high',reasoning_effort_basis:'session'}],offset:1,revision:source.report_revision,reset:false,more:false,omitted_before:true,incomplete:true};
 expect(codexHistory(history,target,cursor).items[0]).toMatchObject({model:'claude-4-sonnet',modelBasis:'session',reasoningEffort:'high',reasoningEffortBasis:'session',canRequestTranscript:true,canRequestUsage:true});
});
