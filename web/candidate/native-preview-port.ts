import type { Ref } from 'vue';
import type { Client, PreviewConnection, PreviewController, PreviewViewerTarget } from '../src/client';
import { OperationError } from '../src/client';
import type { UUID } from '../src/protocol';

export interface NativePreviewCapture {
  readonly client: Client;
  readonly connection: PreviewConnection;
  readonly target: PreviewViewerTarget;
  readonly current: () => boolean;
  readonly captureController: (view:UUID)=>PreviewController|undefined;
  release():void;
}
export interface NativePreviewPort {
  /** Owner changes increment this synchronously before retiring grants/physical binding. */
  readonly stamp: Ref<number>;
  capture(workspace:UUID,pane:UUID,current:()=>boolean):Promise<NativePreviewCapture>;
  /** Recheck captured owners after observed state/status; force on root helper connection change. */
  refresh(force?:boolean):void;
}
export function createNativePreviewPort(client:Client,stamp:Ref<number>,
  captureController:(view:UUID,current:()=>boolean)=>PreviewController|undefined):NativePreviewPort {
  const guards=new Set<()=>boolean>();
  let authority=0;
  return {stamp,refresh(force=false){
    if(force)authority++;
    let invalid=false;for(const guard of guards)if(!guard()){guards.delete(guard);invalid=true;}
    if(force||invalid||!guards.size)stamp.value++;
  },async capture(workspace,pane,callerCurrent){
    const epoch=authority, connection=client.previewConnection(client.filesGeneration);
    const connectionCurrent=()=>{try {const now=client.previewConnection(connection.epoch);return now.binding===connection.binding;}catch{return false;}};
    const owner=()=>callerCurrent()&&authority===epoch&&connectionCurrent()&&
      client.state?.snapshot.workspaces.some(w=>w.id===workspace&&w.tabs.some(t=>t.panes.some(p=>p.id===pane&&p.content.kind==='terminal')))===true;
    if(!owner())throw new OperationError('stale_view');
    const status=await client.previewPaneStatus(connection,pane,owner);
    if(!owner()||status.status!=='running'||!status.run_id)throw new OperationError('stale_view');
    const run=status.run_id;
    const current=()=>owner() && (!client.statuses.has(pane) || (client.statuses.get(pane)?.run_id===run && client.statuses.get(pane)?.status==='running'));
    if(!current())throw new OperationError('stale_view');
    guards.add(current);
    return {client,connection,target:{workspace_id:workspace,pane_id:pane,run_id:run,view_id:crypto.randomUUID()},current,
      captureController:view=>captureController(view,current),release:()=>{guards.delete(current);}};
  }};
}
