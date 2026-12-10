import { describe, expect, it } from 'vitest';
import type { Document } from '../src/protocol';
import { projectNativeState } from './native-projection';

describe('native snapshot projection', () => {
  it('preserves native ordering, identities and split layout without inventing facts', () => {
    const document: Document = { schema_version: 1, snapshot: { saved_ms: 0,
      groups: [], focus: { workspace_id: 'w', tab_id: 't', pane_id: 'b' },
      workspaces: [{ id: 'w', label: 'work', cwd: '/work', project_dir: null, group_id: null,
        active_tab_id: 't', tabs: [{ id: 't', label: 'tab', focused_pane_id: 'b', zoomed_pane_id: null,
          layout: { kind: 'split', id: 's', direction: 'down', ratio: 0.4,
            first: { kind: 'pane', pane_id: 'a' }, second: { kind: 'pane', pane_id: 'b' } },
          panes: [{ id: 'a', label: null, content: { kind: 'terminal', cwd: '/work', shell: '/bin/sh' } },
            { id: 'b', label: null, content: { kind: 'terminal', cwd: '/work', shell: '/bin/sh' } }], views: [] }] }] } };
    const result = projectNativeState(document);
    expect(result.panes.map(({ tabId, pane }) => [tabId, pane.id])).toEqual([['t', 'a'], ['t', 'b']]);
    expect(result.tabs[0]?.layout).toEqual({ type: 'split', id: 's', dir: 'down', ratio: 0.4,
      a: { type: 'pane', paneId: 'a' }, b: { type: 'pane', paneId: 'b' } });
    expect(result.focus).toEqual(document.snapshot.focus);
    expect(result).not.toHaveProperty('host');
  });
});

it('projects only the reported session for the matching current run', async () => {
  const { projectSession } = await import('./native-projection');
  const document: Document = {schema_version:1,snapshot:{saved_ms:0,groups:[],focus:null,workspaces:[{id:'w',label:'w',cwd:'/tmp',project_dir:null,group_id:null,active_tab_id:'t',tabs:[{id:'t',label:'t',focused_pane_id:'p',zoomed_pane_id:null,layout:{kind:'pane',pane_id:'p'},panes:[{id:'p',label:null,content:{kind:'terminal',cwd:'/tmp',shell:'/bin/sh'}}],views:[]}]}]}};
  const status = {pane_id:'p',run_id:'run',status:'running',pid:null,exit:null,terminal:null,error:null} as const;
  const facts = {host:null,serverVersion:null,scrollbackLines:null,statuses:new Map([['p',status]]),frames:new Map(),reports:new Map([['p',{kind:'codex' as const,session_id:'real-session',run_id:'run',workspace_id:'w'}]])};
  const pane = projectSession(document,facts).panes[0]!;
  expect(pane.agent).toBeUndefined();
  expect(pane.agentSession).toEqual({kind:'codex',sessionId:'real-session'});
  facts.reports.set('p',{kind:'codex',session_id:'old',run_id:'old-run',workspace_id:'w'});
  expect(projectSession(document,facts).panes[0]!.agentSession).toBeUndefined();
  const observed = {workspace_id:'w',pane_id:'p',run_id:'run',status:'observed' as const,agent:{id:'agent',kind:'codex',state:'idle' as const,since_ms:100,completion_seq:2,seen_seq:1},observed_at_ms:200,expires_at_ms:5200};
  const withAgent = projectSession(document,{...facts,agentDisplay:new Map([['p',observed]])}).panes[0]!;
  expect(withAgent.agent).toMatchObject({instanceId:'agent',since:100,completionSeq:2,serverSeenSeq:1,verified:true});
  expect(projectSession(document,{...facts,agentDisplay:new Map([['p',{...observed,workspace_id:'other'}]])}).panes[0]!.agent).toBeUndefined();
  expect(projectSession(document,{...facts,agentDisplay:new Map([['p',{...observed,run_id:'old'}]])}).panes[0]!.agent).toBeUndefined();
  expect(projectSession(document,{...facts,statuses:new Map([['p',{...status,status:'exited' as const}]]),agentDisplay:new Map([['p',observed]])}).panes[0]!.agent).toBeUndefined();
  const absent = {workspace_id:'w',pane_id:'p',run_id:'run',status:'absent' as const,agent:null};
  expect(projectSession(document,{...facts,agentDisplay:new Map([['p',absent]])}).panes[0]!.agent).toBeNull();
});

it('uses known running or stopped status before a retained display run', async () => {
  const {currentAgentRun}=await import('./native-projection');
  const row={workspace_id:'w',pane_id:'p',run_id:'old',status:'unknown' as const,agent:null};
  const status={pane_id:'p',run_id:'new',status:'running' as const,pid:null,exit:null,terminal:null,error:null};
  expect(currentAgentRun(status,row,'w','p')).toBe('new');
  expect(currentAgentRun({...status,status:'exited'},row,'w','p')).toBeNull();
  expect(currentAgentRun(undefined,row,'w','p')).toBe('old');
  expect(currentAgentRun(undefined,row,'other','p')).toBeNull();
});

it('projects current Codex turn metadata without treating launch type as current model', async () => {
  const {projectSession}=await import('./native-projection');
  const document:Document={schema_version:1,snapshot:{saved_ms:0,groups:[],focus:null,workspaces:[{id:'w',label:'w',cwd:'/tmp',project_dir:null,group_id:null,active_tab_id:'t',tabs:[{id:'t',label:'t',focused_pane_id:'p',zoomed_pane_id:null,layout:{kind:'pane',pane_id:'p'},panes:[{id:'p',label:null,content:{kind:'terminal',cwd:'/tmp',shell:'/bin/sh'}}],views:[]}]}]}};
  const row={workspace_id:'w',pane_id:'p',run_id:'run',status:'observed' as const,agent:{id:'agent',kind:'codex',state:'idle' as const,since_ms:1,completion_seq:0,seen_seq:0},observed_at_ms:1,expires_at_ms:5001};
  const child={agent_id:'child',started_at_ms:10,agent_type:'launch-label',description:null,state:'working' as const,model:'gpt-6.2-test',model_basis:'turn' as const,reasoning_effort:'high',reasoning_effort_basis:'turn' as const};
  const snapshot={provider:'codex' as const,source:null,status:'ok' as const,count:1,count_basis:'alive' as const,agents:[child],list_truncated:false,count_incomplete:false};
  const facts={host:null,serverVersion:null,scrollbackLines:null,statuses:new Map(),frames:new Map(),agentDisplay:new Map([['p',row]]),subagents:new Map([['p',{instance:'agent',snapshot}]])};
  expect(projectSession(document,facts).panes[0]?.agent?.subagents?.items[0]).toMatchObject({type:'launch-label',state:'working',model:'gpt-6.2-test',modelBasis:'turn',reasoningEffort:'high',reasoningEffortBasis:'turn'});
  const missing={...snapshot,agents:[{...child,started_at_ms:20,state:'unknown' as const,model:null,model_basis:null,reasoning_effort:null,reasoning_effort_basis:null}]};
  const item=projectSession(document,{...facts,subagents:new Map([['p',{instance:'agent',snapshot:missing}]])}).panes[0]?.agent?.subagents?.items[0];
  expect(item).toMatchObject({type:'launch-label',state:'unknown',startedAt:20});expect(item?.model).toBeUndefined();expect(item?.reasoningEffort).toBeUndefined();
  expect(projectSession(document,{...facts,subagents:new Map([['p',{instance:'other',snapshot}]])}).panes[0]?.agent?.subagents).toBeUndefined();
});
it('projects an app anchor separately while preserving the worker and view identities',async()=>{
 const {projectSession}=await import('./native-projection');
 const document:Document={schema_version:1,snapshot:{saved_ms:0,groups:[],focus:null,workspaces:[{id:'w',label:'w',cwd:'/tmp',project_dir:null,group_id:null,active_tab_id:'t',tabs:[{id:'t',label:'t',app_perspective:'app',focused_pane_id:'worker',zoomed_pane_id:'worker',layout:{kind:'split',id:'split',direction:'right',ratio:0.5,first:{kind:'pane',pane_id:'anchor'},second:{kind:'pane',pane_id:'worker'}},panes:[{id:'anchor',label:null,content:{kind:'app',binding:{id:'instance',extension_key:'user:test'}}},{id:'worker',label:null,content:{kind:'terminal',cwd:'/tmp',shell:'/bin/sh'}}],views:[{id:'view-id',extension_key:'user:test',view_id:'v',target:'pane',pane_id:'worker',placement:'right'}]}]}]}};
 const result=projectSession(document,{host:null,serverVersion:null,scrollbackLines:null,statuses:new Map(),frames:new Map()});
 expect(result.tabs[0]).toMatchObject({nativeApp:{paneId:'anchor',instanceId:'instance',perspective:'app'},layout:{type:'pane',paneId:'worker'},focusedPaneId:'worker',zoomedPaneId:'worker',views:[{id:'view-id',paneId:'worker'}]});
 expect(result.panes.find(p=>p.id==='anchor')).toMatchObject({virtual:true});
});

it('projects provider child capabilities without inventing model or direct input',async()=>{
 const {projectSession}=await import('./native-projection');
 const document:Document={schema_version:1,snapshot:{saved_ms:0,groups:[],focus:null,workspaces:[{id:'w',label:'w',cwd:'/tmp',project_dir:null,group_id:null,active_tab_id:'t',tabs:[{id:'t',label:'t',focused_pane_id:'p',zoomed_pane_id:null,layout:{kind:'pane',pane_id:'p'},panes:[{id:'p',label:null,content:{kind:'terminal',cwd:'/tmp',shell:'/bin/sh'}}],views:[]}]}]}};
 const row={workspace_id:'w',pane_id:'p',run_id:'run',status:'observed' as const,agent:{id:'agent',kind:'muse',state:'idle' as const,since_ms:1,completion_seq:0,seen_seq:0},observed_at_ms:1,expires_at_ms:5001};
 const source={kind:'muse' as const,session_id:'01991c52-9c00-7000-8000-000000000001',report_revision:'rev'};
 const snapshot={provider:'muse' as const,source,history_available:true,status:'ok' as const,count:1,count_basis:'alive' as const,agents:[{agent_id:'child',started_at_ms:10,agent_type:null,description:null,state:'unknown' as const,transcript_available:false,usage_available:true,model:'muse-model',model_basis:'turn' as const,reasoning_effort:'high',reasoning_effort_basis:'session' as const}],list_truncated:false,count_incomplete:false};
 const facts={host:null,serverVersion:null,scrollbackLines:null,statuses:new Map(),frames:new Map(),agentDisplay:new Map([['p',row]]),subagents:new Map([['p',{instance:'agent',snapshot}]])};
 const subagents=projectSession(document,facts).panes[0]?.agent?.subagents;
 expect(subagents?.canRequestHistory).toBe(true);expect(subagents?.items[0]).toMatchObject({canRequestTranscript:false,canRequestUsage:true,reportRevision:'rev'});expect(subagents?.items[0]).toMatchObject({model:'muse-model',modelBasis:'turn',reasoningEffort:'high',reasoningEffortBasis:'session'});
 expect(projectSession(document,{...facts,subagents:new Map([['p',{instance:'other',snapshot}]])}).panes[0]?.agent?.subagents).toBeUndefined();
});
it('retains current provider history capability when active count is unknown',async()=>{
 const {projectSession}=await import('./native-projection');
 const document:Document={schema_version:1,snapshot:{saved_ms:0,groups:[],focus:null,workspaces:[{id:'w',label:'w',cwd:'/tmp',project_dir:null,group_id:null,active_tab_id:'t',tabs:[{id:'t',label:'t',focused_pane_id:'p',zoomed_pane_id:null,layout:{kind:'pane',pane_id:'p'},panes:[{id:'p',label:null,content:{kind:'terminal',cwd:'/tmp',shell:'/bin/sh'}}],views:[]}]}]}};
 const row={workspace_id:'w',pane_id:'p',run_id:'run',status:'observed' as const,agent:{id:'agent',kind:'muse',state:'idle' as const,since_ms:1,completion_seq:0,seen_seq:0},observed_at_ms:1,expires_at_ms:5001};
 const source={kind:'muse' as const,session_id:'01991c52-9c00-7000-8000-000000000001',report_revision:'rev'};
 const snapshot={provider:'muse' as const,source,history_available:true,status:'unavailable' as const,count:null,count_basis:null,agents:[],list_truncated:false,count_incomplete:true};
 const facts={host:null,serverVersion:null,scrollbackLines:null,statuses:new Map(),frames:new Map(),agentDisplay:new Map([['p',row]]),reports:new Map([['p',{kind:'muse' as const,session_id:source.session_id,workspace_id:'w',run_id:'run'}]]),subagents:new Map([['p',{instance:'agent',snapshot}]])};
 const agent=projectSession(document,facts).panes[0]?.agent;expect(agent?.canRequestChildHistory).toBe(true);expect(agent?.subagents).toBeUndefined();
 expect(projectSession(document,{...facts,reports:new Map([['p',{kind:'muse' as const,session_id:'other',workspace_id:'w',run_id:'run'}]])}).panes[0]?.agent?.canRequestChildHistory).toBeUndefined();
 expect(projectSession(document,{...facts,subagents:new Map([['p',{instance:'other',snapshot}]])}).panes[0]?.agent?.canRequestChildHistory).toBeUndefined();
});

it('projects the displayed Grok birth witness and observed model',async()=>{
 const {projectSession}=await import('./native-projection');
 const document:Document={schema_version:1,snapshot:{saved_ms:0,groups:[],focus:null,workspaces:[{id:'w',label:'w',cwd:'/tmp',project_dir:null,group_id:null,active_tab_id:'t',tabs:[{id:'t',label:'t',focused_pane_id:'p',zoomed_pane_id:null,layout:{kind:'pane',pane_id:'p'},panes:[{id:'p',label:null,content:{kind:'terminal',cwd:'/tmp',shell:'/bin/sh'}}],views:[]}]}]}};
 const row={workspace_id:'w',pane_id:'p',run_id:'run',status:'observed' as const,agent:{id:'agent',kind:'grok',state:'idle' as const,since_ms:1,completion_seq:0,seen_seq:0},observed_at_ms:1,expires_at_ms:5001};
 const source={kind:'grok' as const,session_id:'01991c52-9c00-7000-8000-000000000001',report_revision:'rev'};
 const snapshot={provider:'grok' as const,source,history_available:true,status:'ok' as const,count:1,count_basis:'alive' as const,agents:[{agent_id:'child',started_at_ms:10,agent_type:null,description:null,state:'unknown' as const,transcript_available:false,usage_available:true,birth_witness:'a'.repeat(64),model:'grok-model',model_basis:'creation' as const,reasoning_effort:'high',reasoning_effort_basis:'session' as const}],list_truncated:false,count_incomplete:false};
 const facts={host:null,serverVersion:null,scrollbackLines:null,statuses:new Map(),frames:new Map(),agentDisplay:new Map([['p',row]]),subagents:new Map([['p',{instance:'agent',snapshot}]])};
 const subagents=projectSession(document,facts).panes[0]?.agent?.subagents;
 expect(subagents?.items[0]?.birthWitness).toBe('a'.repeat(64));expect(subagents?.canRequestHistory).toBe(true);expect(subagents?.items[0]).toMatchObject({canRequestTranscript:false,canRequestUsage:true,reportRevision:'rev'});expect(subagents?.items[0]).toMatchObject({model:'grok-model',modelBasis:'creation',reasoningEffort:'high',reasoningEffortBasis:'session'});
 expect(projectSession(document,{...facts,subagents:new Map([['p',{instance:'other',snapshot}]])}).panes[0]?.agent?.subagents).toBeUndefined();
});
