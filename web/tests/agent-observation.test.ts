import {describe,it,expect} from 'vitest';
import {agentTarget,agentBody,agentJSON,agentSnapshot,correlatedAgent,agentErrorCode,agentKinds} from '../src/agent-observation';
import {ProtocolError} from '../src/protocol';
import {agentSnapshotFixture as snapshot,agentTargetFixture as target,OTHER} from './agent-fixtures';
import {P,R,W,T} from './fixtures';
import {A} from './agent-fixtures';
import {localGraph} from '../src/agent-graph';
const expected=['pi','claude','codex','gemini','cursor','devin','agy','cline','opencode','copilot','kimi','kiro','droid','amp','grok','hermes','kilo','qodercli','qwen','letta','maki','muse','bob','omp','mastracode'];
describe('readonly agent snapshot contract',()=>{
 it('accepts only the current target and freezes a correlated bounded snapshot',()=>{
  const input=target(),value=correlatedAgent(agentJSON(JSON.stringify(snapshot())),input);
  expect(JSON.parse(agentBody(input))).toEqual(input);expect(Object.keys(value)).toEqual(['version','workspace_id','pane_id','run_id','observed_at','expires_at','status','agent']);
  expect(value.agent?.state).toBe('idle');expect(Object.isFrozen(value)).toBe(true);expect(Object.isFrozen(value.agent)).toBe(true);
 });
 it.each(['workspace_id','pane_id','run_id'] as const)('rejects another %s and noncanonical target',field=>{
  expect(()=>correlatedAgent({...snapshot(),[field]:OTHER},target())).toThrow(ProtocolError);
  for(const bad of ['old-1','00000000-0000-0000-0000-000000000000','ABCDEF12-1234-4234-8234-123456789ABC',null,4])expect(()=>agentTarget({...target(),[field]:bad})).toThrow(ProtocolError);
 });
 it('rejects target equality, aliases, additions, and raw duplicate/escaped duplicate keys',()=>{
  expect(()=>agentTarget({...target(),run_id:P})).toThrow(ProtocolError);
  expect(()=>agentTarget({...target(),pid:1})).toThrow(ProtocolError);
  expect(()=>agentTarget({workspaceId:target().workspace_id,pane_id:P,run_id:target().run_id})).toThrow(ProtocolError);
  for(const raw of ['{"version":1,"version":1}','{"version":1,"\\u0076ersion":1}','{"agent":{"kind":"codex","kind":"claude"}}'])expect(()=>agentJSON(raw)).toThrow(ProtocolError);
 });
 it('rejects private material, unknown/missing keys and root shapes',()=>{
  for(const value of [null,[],1,{...snapshot(),pid:1},{...snapshot(),path:'/private'},{...snapshot(),ready:true},{...snapshot(),agent:{...snapshot().agent,screen:'private'}},{...snapshot(),agent:{...snapshot().agent,argv:[]}},Object.fromEntries(Object.entries(snapshot()).filter(([key])=>key!=='agent'))])expect(()=>agentSnapshot(value)).toThrow(ProtocolError);
 });
 it('enforces version, safe times and exact five-second interval',()=>{
  for(const change of [{version:2},{observed_at:0},{observed_at:-0},{observed_at:1.5},{observed_at:Number.MAX_SAFE_INTEGER},{observed_at:NaN},{expires_at:6001},{expires_at:Infinity},{expires_at:500}])expect(()=>agentSnapshot({...snapshot(),...change})).toThrow(ProtocolError);
  expect(agentSnapshot(snapshot(Number.MAX_SAFE_INTEGER-5000)).expires_at).toBe(Number.MAX_SAFE_INTEGER);
 });
 it('does not invent an agent for unknown/unrecognized/stale/stopped/unsupported',()=>{
  for(const status of ['unrecognized','unknown','not_running','stale','unsupported']){
   expect(agentSnapshot({...snapshot(),status,agent:null}).agent).toBeNull();expect(()=>agentSnapshot({...snapshot(),status})).toThrow(ProtocolError);
  }
  expect(()=>agentSnapshot({...snapshot(),agent:null})).toThrow(ProtocolError);expect(()=>agentSnapshot({...snapshot(),status:'ready'})).toThrow(ProtocolError);
 });
 it('requires matching evidence and state for each known engine',()=>{
  expect(agentKinds).toEqual(expected);
  for(const [evidence,state] of [['screen_idle','idle'],['screen_working','working'],['screen_blocked','blocked'],['none','unknown']] as const){
   for(const kind of expected){
    expect(agentSnapshot({...snapshot(),agent:{...snapshot().agent,kind,state,evidence}}).agent?.state).toBe(state);
   }
  }
  for(const change of [{state:'ready'},{evidence:'hook_idle'},{state:'working'},{id:P},{kind:'node'}])expect(()=>agentSnapshot({...snapshot(),agent:{...snapshot().agent,...change}})).toThrow(ProtocolError);
 });
 it('accepts all observed kinds in named graph agents but keeps report kinds separate',()=>{
  const graph=(kind:string,agent:unknown=null)=>({workspaces:[{workspace_id:W,label:'workspace',group_id:null,tabs:[{tab_id:T,label:'tab',panes:[{pane_id:P,label:null,kind:'terminal',run_id:R,agent,subagents:null,named_agent:{id:A,kind,name:'worker',expires_at:6000,fresh_for_ms:1000}}]}]}]});
  for(const kind of expected) expect(localGraph(graph(kind),100)[0]!.tabs[0]!.panes[0]!.named_agent?.kind).toBe(kind);
  expect(()=>localGraph(graph('unknown'))).toThrow(ProtocolError);
  expect(()=>localGraph(graph('qwen','qwen'))).toThrow(ProtocolError);
  for(const reported of ['claude','codex','copilot','agy','muse']) expect(localGraph(graph('qwen',reported))[0]!.tabs[0]!.panes[0]!.agent).toBe(reported);
  const agy=graph('agy','agy');agy.workspaces[0]!.tabs[0]!.panes[0]!.subagents={count:0,count_incomplete:false} as never;
  expect(()=>localGraph(agy)).toThrow(ProtocolError);
 });
 it('accepts only a valid optional current name',()=>{
  expect(agentSnapshot({...snapshot(),agent:{...snapshot().agent,name:'worker_1'}}).agent?.name).toBe('worker_1');
  for(const name of [null,'','Upper','a'.repeat(33),'a.b',1]) expect(()=>agentSnapshot({...snapshot(),agent:{...snapshot().agent,name}})).toThrow(ProtocolError);
 });
 it('bounds actual raw UTF8 bytes, nesting and node count',()=>{
  expect(()=>agentJSON(' '.repeat(4097))).toThrow(ProtocolError);
  expect(()=>agentJSON(JSON.stringify('日'.repeat(1400)))).toThrow(ProtocolError);
  expect(()=>agentJSON('[[[[[0]]]]]')).toThrow(ProtocolError);
  expect(()=>agentJSON(JSON.stringify(Array(49).fill(0)))).toThrow(ProtocolError);
  expect(()=>agentJSON('null{}')).toThrow(ProtocolError);expect(()=>agentJSON('"\\ud800"')).toThrow(ProtocolError);
 });
 it('bounds fixed error bytes independently of snapshot size',()=>{
  const raw=JSON.stringify({error:{code:'agent_internal'}});
  expect(agentErrorCode(503,raw+' '.repeat(512-raw.length))).toBe('agent_internal');
  expect(()=>agentErrorCode(503,raw+' '.repeat(513-raw.length))).toThrow(ProtocolError);
 });
 it('accepts only fixed error envelopes matched to HTTP status',()=>{
  for(const [status,code,out] of [[400,'agent_invalid','agent_invalid'],[401,'authentication_required','unauthorized'],[403,'origin_or_host_rejected','forbidden'],[404,'agent_not_found','agent_not_found'],[405,'method_not_allowed','method_not_allowed'],[409,'agent_changed','agent_changed'],[413,'input_limit','observation_limit'],[429,'agent_busy','agent_busy'],[503,'agent_cancelled','agent_cancelled'],[503,'agent_internal','agent_internal'],[503,'unavailable','unavailable'],[504,'deadline','deadline']] as const)expect(agentErrorCode(status,JSON.stringify({error:{code}}))).toBe(out);
  for(const [status,value] of [[200,{error:{code:'agent_changed'}}],[400,{error:{code:'agent_changed'}}],[503,{error:{code:'private OS exception'}}],[409,{error:{code:'agent_changed',path:'/private'}}],[409,{error:{code:'agent_changed'},pid:1}]] as const)expect(()=>agentErrorCode(status,JSON.stringify(value))).toThrow(ProtocolError);
 });
});
