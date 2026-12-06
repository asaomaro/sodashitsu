import {expect,it,vi} from 'vitest';
import {OperationError} from '../src/client';
import {domain,W} from '../tests/fixtures';
import type {NativeApps} from './native-apps';
import {setNativeProject} from './native-project-setting';

function fixture(){
 const state=domain(),client={connectionId:'connection',state,refreshState:vi.fn(async()=>{})};
 const owner={client,local:()=>true,requireCatalog:vi.fn(async()=>({source_revision:1})),submit:vi.fn(()=> 'operation'),wait:vi.fn(async()=>{})};
 return {state,client,owner:owner as unknown as NativeApps,mock:owner};
}
it('uses one owned change and verifies the published target',async()=>{
 const f=fixture();f.mock.wait.mockImplementation(async()=>{f.state.snapshot.workspaces[0]!.project_dir='/private/project';});
 await setNativeProject(f.owner,W,'/private/project',()=>true);
 expect(f.mock.submit).toHaveBeenCalledTimes(1);
 expect(f.mock.submit).toHaveBeenCalledWith({kind:'set_project',workspace_id:W,project_dir:'/private/project'},expect.any(Function));
 expect(f.client.refreshState).toHaveBeenCalledTimes(1);
 expect(f.mock.requireCatalog).toHaveBeenCalledTimes(2);
});
it('rejects stale input before dispatch and does not repeat an uncertain accepted operation',async()=>{
 const f=fixture();let current=true;
 f.mock.requireCatalog.mockImplementation(async()=>{current=false;return {source_revision:1};});
 await expect(setNativeProject(f.owner,W,'/private/project',()=>current)).rejects.toMatchObject({code:'stale_connection'});expect(f.mock.submit).not.toHaveBeenCalled();
 current=true;f.mock.requireCatalog.mockResolvedValue({source_revision:1});f.mock.wait.mockRejectedValue(new OperationError('outcome_unknown'));
 await expect(setNativeProject(f.owner,W,'/private/project',()=>current)).rejects.toMatchObject({code:'outcome_unknown'});
 expect(f.mock.submit).toHaveBeenCalledTimes(1);expect(f.client.refreshState).not.toHaveBeenCalled();
});
it('does not call an acknowledged change complete if readback lacks the requested project',async()=>{
 const f=fixture();await expect(setNativeProject(f.owner,W,'/private/project',()=>true)).rejects.toMatchObject({code:'committed_state_unavailable'});expect(f.mock.submit).toHaveBeenCalledTimes(1);
});
