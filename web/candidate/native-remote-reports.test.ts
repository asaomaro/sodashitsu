import {afterEach,expect,it,vi} from 'vitest';
afterEach(()=>vi.unstubAllGlobals());
import type {StoreAdapter} from '../adopted/packages/web/src/store/StoreAdapter';
import {NativeComposition} from './native-composition';
const state=vi.hoisted(()=>({hooks:null as null | {summarySourceChanged:(id:string)=>void},calls:[] as {id:string;finish:(value:unknown)=>void}[],unwatch:vi.fn(),reported:vi.fn()}));
vi.mock('../src/client',()=>({OperationError:class extends Error {},Client:class {
 phase='ready';connectionId:string|null='remote-connection';statuses=new Map();filesGeneration=1;
 constructor(hooks:{summarySourceChanged:(id:string)=>void}){state.hooks=hooks;}
 enableGraphLimitNotices(){}
 watchSummarySource(_target:unknown,id:string){return new Promise(resolve=>state.calls.push({id,finish:resolve}));}
 unwatchSummarySource(id:string){state.unwatch(id);return Promise.resolve();}
 reportedSession(){state.reported();return Promise.reject(Error('HTTP unavailable on remote'));}
}}));
const flush=()=>new Promise<void>(resolve=>setTimeout(resolve,0));
it('uses the scoped watch source once, updates on change and fences old remote replies',async()=>{
 vi.stubGlobal('document',{hidden:false});
 state.calls.length=0;state.unwatch.mockClear();state.reported.mockClear();
 const composition=new NativeComposition({} as StoreAdapter,()=>null,()=>({workspaceId:'w',tabId:'t',paneId:'p'}),undefined,()=>false);
 const internal=composition as unknown as {state:unknown;agentRun:(pane:string)=>string|null;publishPane:(id:string)=>void;reports:Map<string,unknown>};
 internal.state={snapshot:{workspaces:[{id:'w',tabs:[{id:'t',panes:[{id:'p',content:{kind:'terminal'}}]}]}]}};
 internal.agentRun=()=> 'run';internal.publishPane=vi.fn();
 composition.syncReportedPanes();expect(state.calls).toHaveLength(1);
 state.calls[0]!.finish(null);await flush();
 expect(state.reported).not.toHaveBeenCalled();expect(internal.reports.has('p')).toBe(false);
 composition.syncReportedPanes();composition.syncReportedPanes();expect(state.calls).toHaveLength(1);expect(state.unwatch).not.toHaveBeenCalled();
 state.hooks!.summarySourceChanged(state.calls[0]!.id);await flush();expect(state.calls).toHaveLength(2);
 state.calls[1]!.finish({kind:'copilot',session_id:'11111111-1111-4111-8111-111111111111'});await flush();
 expect(internal.reports.get('p')).toMatchObject({kind:'copilot',session_id:'11111111-1111-4111-8111-111111111111',run_id:'run',workspace_id:'w'});
 state.hooks!.summarySourceChanged(state.calls[1]!.id);await flush();expect(state.calls).toHaveLength(3);
 (composition.client as unknown as {connectionId:string|null}).connectionId=null;
 state.calls[2]!.finish({kind:'claude',session_id:'old'});await flush();expect(internal.reports.has('p')).toBe(false);
 expect(state.reported).not.toHaveBeenCalled();
});
