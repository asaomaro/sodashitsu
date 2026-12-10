import { expect, it } from 'vitest';
import { graphHistory, graphHistoryAll, graphReasonLabels, graphRunPacket } from '../src/graph-history';
import { ProtocolError } from '../src/protocol';

const id=(n:number)=>`11111111-1111-4111-8111-${n.toString(16).padStart(12,'0')}`;
const row=(link:number,at=100)=>({link_id:id(link),at_ms:at,result:'sent',text:'ok'});
it('keeps 6400 global results including same-time entries and enforces both limits',()=>{
  const runs=Array.from({length:6400},(_,index)=>row(Math.floor(index/50)+1));
  const result=graphHistoryAll({runs});
  expect(result).toHaveLength(6400);
  expect(result[0]).toEqual(result[1]);
  expect(()=>graphHistoryAll({runs:[...runs,row(129)]})).toThrow(ProtocolError);
  expect(()=>graphHistoryAll({runs:Array.from({length:51},()=>row(1))})).toThrow(ProtocolError);
});
it('rejects out-of-order timestamps, invalid UUIDs and unknown reasons',()=>{
  for(const runs of [
    [row(1,99),row(2,100)],
    [{...row(1),link_id:'not-a-uuid'}],
    [{link_id:id(1),at_ms:100,result:'failed',reason:'unrecognized'}],
  ]) expect(()=>graphHistoryAll({runs})).toThrow(ProtocolError);
});

it('accepts machine unavailability in history and fired events',()=>{
  const raw={link_id:id(1),at_ms:100,result:'skipped',reason:'machine_unavailable'};
  const run={atMs:100,result:'skipped',reason:'machine_unavailable'};
  expect(graphReasonLabels.machine_unavailable).toBe('別のマシンに接続できません');
  expect(graphHistory({runs:[raw]},id(1))).toEqual([run]);
  expect(graphHistoryAll({runs:[raw]})).toEqual([{link:id(1),run}]);
  expect(graphRunPacket({event:'graph_fired',subscription_id:id(2),sequence:'1',run:raw},200))
    .toEqual({kind:'fired',subscription:id(2),sequence:1n,link:id(1),run});
});
