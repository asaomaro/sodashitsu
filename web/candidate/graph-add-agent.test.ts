import { expect,it,vi } from 'vitest';
import { AddPaneError,addPane,type AddPaneDeps } from '../adopted/packages/web/src/components/graph/addPane';

it('retries only supervision after a confirmed start and does not start the agent twice',async()=>{
  const request=vi.fn(async (method:string)=>{if(method==='pane.split')return {pane:{id:'new'}};return {};});
  const updateGraph=vi.fn().mockResolvedValueOnce({ok:false,message:'rejected'}).mockResolvedValueOnce({ok:true});
  const panes=new Map([['source',{id:'source',tabId:'tab',cols:80,rows:24}],['new',{id:'new',tabId:'tab',cols:80,rows:24}]]);
  const deps={conn:{request},workspaces:new Map([['workspace',{id:'workspace',activeTabId:'tab',tabIds:['tab']}]]),
    tabs:new Map([['tab',{id:'tab',focusedPaneId:'source'}]]),panes,newCwdFor:()=>({policy:'current'}),hasNode:()=>true,
    updateGraph,agentNames:()=>new Set(),sleep:async()=>{}} as unknown as AddPaneDeps;
  const input={workspaceId:'workspace',kind:'codex',name:'agent-1',supervisorKey:'local:supervisor'};
  let pane:string|null=null,started=false;
  await expect(addPane(deps,input,{onPane:id=>{pane=id;},onStarted:()=>{started=true;}})).rejects.toBeInstanceOf(AddPaneError);
  expect(started).toBe(true);
  await addPane(deps,{...input,existingPaneId:pane,alreadyStarted:started});
  expect(request.mock.calls.filter(([method])=>method==='pane.split')).toHaveLength(1);
  expect(request.mock.calls.filter(([method])=>method==='agent.start')).toHaveLength(1);
  expect(updateGraph).toHaveBeenCalledTimes(2);
});

it('blocks a retry when agent start delivery is uncertain',async()=>{
  const error=Object.assign(new Error('unknown'),{code:'outcome_unknown'});
  const deps={conn:{request:async()=>{throw error;}},workspaces:new Map(),tabs:new Map(),panes:new Map([['new',{}]]),
    hasNode:()=>true,updateGraph:async()=>({ok:true}),agentNames:()=>new Set(),sleep:async()=>{}} as unknown as AddPaneDeps;
  try {await addPane(deps,{workspaceId:'workspace',kind:'codex',name:'agent-1',supervisorKey:null,existingPaneId:'new'});throw new Error('expected rejection');}
  catch(result){expect(result).toBeInstanceOf(AddPaneError);expect((result as AddPaneError).blocked).toBe(true);}
});
