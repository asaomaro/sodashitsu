import { expect,it,vi } from 'vitest';
import { startNameStatus,startParams,startReceipt } from '../src/native-agent-start';
import { ProtocolError } from '../src/protocol';
import { C,P,R,W } from '../tests/fixtures';
import { startNativeAgent } from './native-agent-start';
import type { Client } from '../src/client';

const target={workspace_id:W,pane_id:P,run_id:R};
const receipt={target,engine:'codex',operation_id:C,interrupt:{expected_bytes:1,write:{outcome:'written',bytes:1}},command:{expected_bytes:10,write:{outcome:'written',bytes:10}}};
it('strictly correlates both stage receipts and the named operation',()=>{
  expect(startParams(target,'codex','agent-1')).toMatchObject({argv:[],name_wait_ms:30000});
  expect(startReceipt(receipt,target,'codex').command.write.outcome).toBe('written');
  expect(()=>startReceipt({...receipt,target:{...target,run_id:C}},target,'codex')).toThrow(ProtocolError);
  expect(()=>startReceipt({...receipt,command:{expected_bytes:10,write:{outcome:'partial',bytes:10}}},target,'codex')).toThrow(ProtocolError);
  expect(()=>startReceipt({...receipt,interrupt:{expected_bytes:1,write:{outcome:'unwritten'}}},target,'codex')).toThrow(ProtocolError);
  expect(startNameStatus({target,operation_id:C,status:'pending'},target,C)).toEqual({status:'pending'});
  expect(()=>startNameStatus({target,operation_id:C,status:'bound',agent_id:P},target,C)).toThrow(ProtocolError);
});

it('requires a bound name and matching observed agent after the written command',async()=>{
  const agent='2b26770e-d8bc-4ae4-a8ee-7a6ce13b314a';
  const start=vi.fn(async()=>startReceipt(receipt,target,'codex'));
  const observe=vi.fn(async()=>({status:'observed',agent:{id:agent,kind:'codex'}}));
  const status=vi.fn(async()=>({status:'bound',agent_id:agent}));
  const client={connectionId:C,agentGeneration:1,state:{snapshot:{workspaces:[{id:W,tabs:[{panes:[{id:P,content:{kind:'terminal'}}]}]}]}},
    observeArrangementPaneStatus:async()=>({status:'running',run_id:R}),startAgent:start,agentObserve:observe,agentStartNameStatus:status} as unknown as Client;
  await startNativeAgent(client,P,'codex','agent-1');
  expect(start).toHaveBeenCalledOnce();expect(observe).toHaveBeenCalledWith(target);expect(status).toHaveBeenCalledOnce();
});

it('never retries a partial command write',async()=>{
  const partial={...receipt,command:{expected_bytes:10,write:{outcome:'partial',bytes:4}}};
  const start=vi.fn(async()=>startReceipt(partial,target,'codex'));
  const client={connectionId:C,agentGeneration:1,state:{snapshot:{workspaces:[{id:W,tabs:[{panes:[{id:P,content:{kind:'terminal'}}]}]}]}},
    observeArrangementPaneStatus:async()=>({status:'running',run_id:R}),startAgent:start} as unknown as Client;
  await expect(startNativeAgent(client,P,'codex','agent-1')).rejects.toMatchObject({code:'outcome_unknown'});
  expect(start).toHaveBeenCalledOnce();
});

it('treats only two confirmed untouched stages as a retryable busy shell',async()=>{
  const untouched={...receipt,interrupt:{expected_bytes:null,write:{outcome:'unwritten'}},command:{expected_bytes:null,write:{outcome:'unwritten'}}};
  const interrupted={...untouched,interrupt:{expected_bytes:1,write:{outcome:'written',bytes:1}}};
  const start=vi.fn().mockResolvedValueOnce(startReceipt(untouched,target,'codex')).mockResolvedValueOnce(startReceipt(interrupted,target,'codex'));
  const client={connectionId:C,agentGeneration:1,state:{snapshot:{workspaces:[{id:W,tabs:[{panes:[{id:P,content:{kind:'terminal'}}]}]}]}},
    observeArrangementPaneStatus:async()=>({status:'running',run_id:R}),startAgent:start} as unknown as Client;
  await expect(startNativeAgent(client,P,'codex','agent-1')).rejects.toMatchObject({code:'agent_pane_busy'});
  await expect(startNativeAgent(client,P,'codex','agent-1')).rejects.toMatchObject({code:'agent_start_unconfirmed'});
});
