import {OperationError} from '../src/client';
import type {NativeApps} from './native-apps';

/** One confirmed project change; after sending, only its owned receipt is observed. */
export async function setNativeProject(owner:NativeApps,workspace:string,project:string|null,before:()=>boolean):Promise<void>{
 const connection=owner.client.connectionId;
 if(!connection || !before())throw new OperationError('stale_connection');
 const physical=()=>owner.client.connectionId===connection&&owner.local();
 await owner.requireCatalog(workspace,()=>physical()&&before());
 if(!physical()||!before())throw new OperationError('stale_connection');
 const id=owner.submit({kind:'set_project',workspace_id:workspace,project_dir:project},()=>physical()&&before());
 await owner.wait(id,physical);
 try {await owner.client.refreshState(physical);}catch{throw new OperationError('committed_state_unavailable');}
 // NativeApps settles and refreshes its catalogue independently of the receipt.
 // Keep this dialog until that owner has retired the old source revision.
 await owner.requireCatalog(workspace,physical);
 if(!physical()||owner.client.state?.snapshot.workspaces.find(w=>w.id===workspace)?.project_dir!==project)
  throw new OperationError('committed_state_unavailable');
}
