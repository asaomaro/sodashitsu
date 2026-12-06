import {expect,it,vi} from 'vitest';
import {ref} from 'vue';
import {createNativePreviewPort} from './native-preview-port';
import type {Client,PreviewConnection} from '../src/client';
const workspace='10000000-0000-4000-8000-000000000001', pane='10000000-0000-4000-8000-000000000002',run='10000000-0000-4000-8000-000000000003';
function fixture(){
 let epoch=1;const statuses=new Map();const connection={epoch:1,binding:undefined} as PreviewConnection;
 const client={filesGeneration:1,connectionId:'physical',statuses,state:{snapshot:{workspaces:[{id:workspace,tabs:[{panes:[{id:pane,content:{kind:'terminal'}}]}]}]}},
  previewConnection:vi.fn((value:number)=>{if(value!==epoch)throw Error('stale');return connection;}),
  previewPaneStatus:vi.fn(async()=>({pane_id:pane,run_id:run,status:'running'}))} as unknown as Client;
 const stamp=ref(0),helper=vi.fn(()=>undefined),port=createNativePreviewPort(client,stamp,helper);
 return {client,stamp,port,statuses,rotate:()=>{epoch++;}};
}
it('captures a fresh runtime view for a real running terminal without a subscription status',async()=>{
 const f=fixture(),a=await f.port.capture(workspace,pane,()=>true),b=await f.port.capture(workspace,pane,()=>true);
 expect(a.target.view_id).not.toBe(b.target.view_id);expect(a.target.run_id).toBe(run);expect(a.current()).toBe(true);
 f.statuses.set(pane,{run_id:'different',status:'running'});expect(a.current()).toBe(false);
});
it('rejects a delayed status reply after physical connection or owner changes',async()=>{
 const f=fixture();let finish!:()=>void;vi.mocked(f.client.previewPaneStatus).mockImplementation(()=>new Promise(resolve=>{finish=()=>resolve({pane_id:pane,run_id:run,status:'running'} as Awaited<ReturnType<Client['previewPaneStatus']>>);}));
 const pending=f.port.capture(workspace,pane,()=>true);f.rotate();f.stamp.value++;finish();
 await expect(pending).rejects.toThrow('stale_view');
});
it('rejects a pane not in the current workspace before reading its status',async()=>{
 const f=fixture();await expect(f.port.capture('other',pane,()=>true)).rejects.toThrow('stale_view');expect(f.client.previewPaneStatus).not.toHaveBeenCalled();
});
it('invalidates active captures on changed owner, while ordinary observations preserve them',async()=>{
 const f=fixture(),a=await f.port.capture(workspace,pane,()=>true),before=f.stamp.value;
 f.port.refresh();expect(f.stamp.value).toBe(before);expect(a.current()).toBe(true);
 f.rotate();f.port.refresh();expect(f.stamp.value).toBe(before+1);expect(a.current()).toBe(false);a.release();
});
it('invalidates only the changed pane on ordinary status notification',async()=>{
 const f=fixture(),other='10000000-0000-4000-8000-000000000004',otherRun='10000000-0000-4000-8000-000000000005';
 const state=f.client.state!;state.snapshot.workspaces[0]!.tabs[0]!.panes.push({id:other,content:{kind:'terminal'}} as never);
 vi.mocked(f.client.previewPaneStatus).mockImplementation(async(_connection,p)=>({pane_id:p,run_id:p===pane?run:otherRun,status:'running'} as Awaited<ReturnType<Client['previewPaneStatus']>>));
 const a=await f.port.capture(workspace,pane,()=>true),b=await f.port.capture(workspace,other,()=>true);
 f.statuses.set(pane,{run_id:'new-run',status:'running'});f.port.refresh();
 expect(a.current()).toBe(false);expect(b.current()).toBe(true);a.release();b.release();
});
it('forced root authority change invalidates every captured owner and pending status',async()=>{
 const f=fixture(),a=await f.port.capture(workspace,pane,()=>true);let finish!:()=>void;
 vi.mocked(f.client.previewPaneStatus).mockImplementation(()=>new Promise(resolve=>{finish=()=>resolve({pane_id:pane,run_id:run,status:'running'} as Awaited<ReturnType<Client['previewPaneStatus']>>);}));
 const pending=f.port.capture(workspace,pane,()=>true);f.port.refresh(true);finish();
 expect(a.current()).toBe(false);await expect(pending).rejects.toThrow('stale_view');a.release();
});
it('does not cancel another pane status read merely because an ordinary notification invalidates one capture',async()=>{
 const f=fixture(),other='10000000-0000-4000-8000-000000000004',otherRun='10000000-0000-4000-8000-000000000005';
 f.client.state!.snapshot.workspaces[0]!.tabs[0]!.panes.push({id:other,content:{kind:'terminal'}} as never);
 const a=await f.port.capture(workspace,pane,()=>true);let finish!:()=>void;
 vi.mocked(f.client.previewPaneStatus).mockImplementation(()=>new Promise(resolve=>{finish=()=>resolve({pane_id:other,run_id:otherRun,status:'running'} as Awaited<ReturnType<Client['previewPaneStatus']>>);}));
 const pending=f.port.capture(workspace,other,()=>true);f.statuses.set(pane,{run_id:'new-run',status:'running'});f.port.refresh();finish();
 const b=await pending;expect(b.current()).toBe(true);expect(a.current()).toBe(false);a.release();b.release();
});
