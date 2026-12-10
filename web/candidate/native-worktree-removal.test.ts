import { describe, expect, it, vi } from 'vitest';
import { OperationError, type Client } from '../src/client';
import { domain, P, T, W } from '../tests/fixtures';
import { NativeWorktreeRemoval } from './native-worktree-removal';

function fixture() {
  const document = domain(), connection = { id: W, current: () => true };
  const worktree = vi.fn().mockResolvedValueOnce({status:'listed',workspace_id:W,worktree_root:'/tmp',repo_name:'repo',suggested_branch:'branch',entries:[{path:'/tmp',branch:'branch'}],revision:'evidence-1'});
  const client = {state:document,transferConnection:()=>connection,worktree,refreshState:vi.fn(async()=>{})} as unknown as Client;
  const selection = {workspaceId:W,tabId:T,paneId:P};
  let revision=0;
  const manager = new NativeWorktreeRemoval(client,()=>selection,()=>revision);
  return {document,connection,worktree,client,selection,manager,change:()=>{revision++;}};
}
describe('worktree removal confirmation', () => {
  it('holds the inventory proof across dirty and explicitly confirmed force once', async () => {
    const f=fixture();
    f.worktree.mockRejectedValueOnce(new OperationError('worktree_dirty')).mockResolvedValueOnce({status:'removed',workspace_id:W,closed_workspace_id:W});
    const prepared=await f.manager.prepare(W,'/tmp');
    expect(prepared.openWorkspaceId).toBe(W);
    await expect(f.manager.commit(prepared,true)).rejects.toMatchObject({code:'target_changed'});
    await expect(f.manager.commit(prepared,false)).rejects.toMatchObject({code:'worktree_dirty'});
    await f.manager.commit(prepared,true);
    expect(f.worktree).toHaveBeenCalledTimes(3);
    expect(f.worktree.mock.calls[2]?.[0]).toEqual({op:'remove',workspace_id:W,path:'/tmp',force:true,expected_revision:'evidence-1'});
    await expect(f.manager.commit(prepared,true)).rejects.toMatchObject({code:'target_changed'});
  });
  it('never retries an unknown removal result or a changed selection', async () => {
    const f=fixture();
    f.worktree.mockRejectedValueOnce(new OperationError('worktree_remove_outcome_unknown'));
    const prepared=await f.manager.prepare(W,'/tmp');
    await expect(f.manager.commit(prepared,false)).rejects.toMatchObject({code:'worktree_remove_outcome_unknown'});
    await expect(f.manager.commit(prepared,false)).rejects.toMatchObject({code:'target_changed'});
    const g=fixture(), stale=await g.manager.prepare(W,'/tmp');
    g.change();
    await expect(g.manager.commit(stale,false)).rejects.toMatchObject({code:'target_changed'});
    expect(g.worktree).toHaveBeenCalledTimes(1);
  });
  it('rejects a reply naming a different closed workspace', async () => {
    const f=fixture();
    f.worktree.mockResolvedValueOnce({status:'removed',workspace_id:W,closed_workspace_id:null});
    const prepared=await f.manager.prepare(W,'/tmp');
    await expect(f.manager.commit(prepared,false)).rejects.toMatchObject({code:'worktree_remove_outcome_unknown'});
    expect(f.client.refreshState).not.toHaveBeenCalled();
  });
});
