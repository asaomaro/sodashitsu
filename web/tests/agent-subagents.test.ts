import { describe, expect, it } from 'vitest';
import { agentSubagents } from '../src/agent-subagents';
const target = { workspace_id:'11111111-1111-4111-8111-111111111111', pane_id:'22222222-2222-4222-8222-222222222222', run_id:'33333333-3333-4333-8333-333333333333' };
const row = { report_revision:'44444444-4444-4444-8444-444444444444', version:1, ...target, status:'reported', count:1, agents:[{agent_id:'a',agent_type:'Explore',started_at_ms:null}], list_truncated:false, count_incomplete:false };
describe('subagent snapshot decoder', () => {
  it('preserves missing time and incomplete count', () => {
    expect(agentSubagents({...row,count_incomplete:true},target)).toMatchObject({ count:1, count_incomplete:true, agents:[{started_at_ms:null}] });
    expect(agentSubagents({...row,status:'unreported',count:null,agents:[]},target).count).toBeNull();
  });
  it('rejects wrong ownership, duplicates, malformed time and inconsistent counts', () => {
    for (const bad of [ {...row,pane_id:target.run_id}, {...row,count:2,agents:[row.agents[0],row.agents[0]]},
      {...row,agents:[{...row.agents[0],started_at_ms:-1}]}, {...row,list_truncated:true}, {...row,agents:[]} ]) {
      expect(() => agentSubagents(bad,target)).toThrow();
    }
  });
  it('enforces the 64-byte UTF-8 kind limit', () => {
    const kind64 = 'あ'.repeat(21) + 'a';
    expect(agentSubagents({...row,agents:[{...row.agents[0],agent_type:kind64}]},target).agents[0]?.agent_type).toBe(kind64);
    expect(() => agentSubagents({...row,agents:[{...row.agents[0],agent_type:kind64 + 'a'}]},target)).toThrow();
  });
  it('requires the sampled parent revision for a reported count', () => {
    expect(() => agentSubagents({...row,report_revision:null},target)).toThrow();
    expect(agentSubagents({...row,status:'unreported',count:null,agents:[],report_revision:null},target).report_revision).toBeNull();
    expect(agentSubagents({...row,status:'unreported',count:null,agents:[]},target).report_revision).toBe(row.report_revision);
  });
});
