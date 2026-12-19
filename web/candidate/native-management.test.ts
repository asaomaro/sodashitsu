import { describe, expect, it, vi } from 'vitest';
import { OperationError, type Client } from '../src/client';
import { domain, P, R, T, W } from '../tests/fixtures';
import { NativeManagement } from './native-management';
import { createPinia } from 'pinia';
import { useViewStore } from '../adopted/packages/web/src/store/view';
import { preserveClosePreparation } from '../adopted/packages/web/src/actions/closePreparation';

describe('native close preparation', () => {
  it('keeps the displayed workspace witness and sends it only once', async () => {
    const document = domain(), connection = { id: W, current: () => true }, proof = Array(32).fill(3);
    const focus = { workspace_id: W, tab_id: T, selected_pane_id: P, layout_digest: proof,
      visible_runs: [{ pane_id: P, run_id: R }], input: { pane_id: P, run_id: R }, saved_focus: document.snapshot.focus };
    const transferHttp = vi.fn(async () => ({ screen: focus, layout: document.snapshot.workspaces[0]!.tabs[0]!.layout,
      zoomed_pane_id: null, terminal_ids: [P] }));
    const managementHttp = vi.fn().mockResolvedValueOnce({ op: 'context', label: '', cwd: null, shell: null,
      tab_count: 1, pane_count: 1, last_workspace: true, digest: proof })
      .mockResolvedValueOnce({ op: 'linked_context', workspace_ids: [], digest: null })
      .mockResolvedValueOnce({ op: 'closed', was_focused: true, focus: null });
    const client = { state: document, connectionId: W, statuses: new Map([[P, { status: 'running', run_id: R }]]),
      canResize: () => true, transferConnection: () => connection, transferHttp, managementHttp,
      refreshState: vi.fn(async () => { document.snapshot.workspaces=[]; }) } as unknown as Client;
    const manager = new NativeManagement(client, () => ({ workspaceId: W, tabId: T, paneId: P }));
    const prepared = await manager.prepare('workspace', W);
    expect(prepared.impact).toContain('1 タブ');
    const view = useViewStore(createPinia());
    view.openDialogWithContext({ kind: 'confirmClose', targets: [{ type: 'workspace', id: W }], preparation: preserveClosePreparation(prepared) });
    const context = view.dialogContext;
    expect(context?.kind).toBe('confirmClose');
    if (context?.kind !== 'confirmClose' || !context.preparation) throw new Error('confirmation missing');
    await manager.commit(context.preparation, false);
    expect(managementHttp).toHaveBeenLastCalledWith('workspace', expect.objectContaining({ action: { op: 'close_confirmed', digest: proof } }), connection, expect.any(Function), true);
    await expect(manager.commit(prepared, false)).rejects.toMatchObject({ code: 'target_changed' });
  });

  it('rejects a changed selection and unsupported linked worktree closure', async () => {
    const document = domain(), connection = { id: W, current: () => true }, proof = Array(32).fill(3);
    const screen = { workspace_id: W, tab_id: T, selected_pane_id: P, layout_digest: proof,
      visible_runs: [{ pane_id: P, run_id: R }], input: { pane_id: P, run_id: R }, saved_focus: document.snapshot.focus };
    const client = { state: document, connectionId: W, statuses: new Map([[P, { status: 'running', run_id: R }]]), canResize: () => true,
      transferConnection: () => connection, transferHttp: vi.fn(async () => ({ screen, layout: document.snapshot.workspaces[0]!.tabs[0]!.layout,
        zoomed_pane_id: null, terminal_ids: [P] })), managementHttp: vi.fn() } as unknown as Client;
    let selected: string | null = P;
    const manager = new NativeManagement(client, () => ({ workspaceId: W, tabId: T, paneId: selected }));
    const prepared = await manager.prepare('tab', T);
    await expect(manager.commit(prepared, true)).rejects.toMatchObject({ code: 'target_changed' });
    selected = null;
    await expect(manager.commit(prepared, false)).rejects.toMatchObject({ code: 'target_changed' });
    expect(client.managementHttp).not.toHaveBeenCalled();
  });

  it('verifies a pane close with the original after witness after an unknown reply', async () => {
    const document = domain(), connection = { id: W, current: () => true }, hash = Array(32).fill(3);
    const base = { workspace_id: W, tab_id: T, pane_id: P }, runs = [{ pane_id: P, run_id: R }];
    const screen = { workspace_id: W, tab_id: T, selected_pane_id: P, layout_digest: hash,
      visible_runs: runs, input: runs[0], saved_focus: document.snapshot.focus };
    const witness = { source: base, destination: { workspace_id: W, tab_id: T, selected_pane_id: P, layout_digest: hash, runs },
      global_focus: base, workspace_count: 1, observed_scope_ids: [W], observed_digest: hash };
    const after = { source: base, destination: null, global_focus: null, workspace_count: 0, observed_scope_ids: [W], observed_digest: hash };
    const managementHttp = vi.fn().mockResolvedValueOnce({ op: 'context', target: base, label: null, digest: hash,
      before: witness, close: { impact: 'last_workspace', after } })
      .mockRejectedValueOnce(new OperationError('outcome_unknown')).mockResolvedValueOnce({ op: 'verified' });
    const client = { state: document, connectionId: W, statuses: new Map([[P, { status: 'running', run_id: R }]]), canResize: () => true,
      transferConnection: () => connection, transferHttp: vi.fn(async () => ({ screen, layout: document.snapshot.workspaces[0]!.tabs[0]!.layout,
        zoomed_pane_id: null, terminal_ids: [P] })), managementHttp, refreshState: vi.fn(async () => {}) } as unknown as Client;
    const manager = new NativeManagement(client, () => ({ workspaceId: W, tabId: T, paneId: P }));
    const prepared = await manager.prepare('pane', P);
    await manager.commit(prepared, false);
    expect(managementHttp).toHaveBeenLastCalledWith('pane', { action: { op: 'verify', witness: after, label: { op: 'absent' } } }, connection, expect.any(Function));
    expect(managementHttp).toHaveBeenCalledTimes(3);
  });
  it('freezes linked targets and accepts its own state change while sending only once', async () => {
    const document = domain(), connection = { id: W, current: () => true }, proof = Array(32).fill(3);
    const second = structuredClone(document.snapshot.workspaces[0]!);
    second.id = '55555555-5555-4555-8555-555555555555';
    document.snapshot.workspaces.push(second);
    const screen = { workspace_id: W, tab_id: T, selected_pane_id: P, layout_digest: proof,
      visible_runs: [{ pane_id: P, run_id: R }], input: { pane_id: P, run_id: R }, saved_focus: document.snapshot.focus };
    const client = { state: document, connectionId: W, statuses: new Map([[P, {status:'running',run_id:R}]]), canResize:()=>true,
      transferConnection:()=>connection, transferHttp:vi.fn(async()=>({screen,layout:document.snapshot.workspaces[0]!.tabs[0]!.layout,zoomed_pane_id:null,terminal_ids:[P]})),
      managementHttp:vi.fn(), refreshState:vi.fn(async()=>{}) } as unknown as Client;
    const http = vi.mocked(client.managementHttp);
    http.mockResolvedValueOnce({op:'context',label:'',cwd:null,shell:null,tab_count:1,pane_count:1,last_workspace:false,digest:proof})
      .mockResolvedValueOnce({op:'linked_context',workspace_ids:[W,second.id],digest:proof})
      .mockImplementationOnce(async()=>{ document.snapshot.workspaces=[]; return {op:'linked_closed',workspace_ids:[W,second.id],was_focused:true,focus:null}; });
    const manager = new NativeManagement(client, ()=>({workspaceId:W,tabId:T,paneId:P}));
    const preparation = await manager.prepare('workspace',W);
    expect(preparation.linkedWorkspaceIds).toEqual([W,second.id]);
    await manager.commit(preparation,true);
    expect(http).toHaveBeenLastCalledWith('workspace', expect.objectContaining({action:{op:'close_linked',digest:proof}}), connection, expect.any(Function), true);
    await expect(manager.commit(preparation,true)).rejects.toMatchObject({code:'target_changed'});
  });

  it('keeps single close available when strict linked inspection is unavailable', async () => {
    const document = domain(), connection = { id: W, current: () => true }, proof = Array(32).fill(3);
    const screen = {workspace_id:W,tab_id:T,selected_pane_id:P,layout_digest:proof,visible_runs:[{pane_id:P,run_id:R}],input:{pane_id:P,run_id:R},saved_focus:document.snapshot.focus};
    const managementHttp = vi.fn().mockResolvedValueOnce({op:'context',label:'',cwd:null,shell:null,tab_count:1,pane_count:1,last_workspace:true,digest:proof})
      .mockRejectedValueOnce(new OperationError('target_changed')).mockResolvedValueOnce({op:'closed',was_focused:true,focus:null});
    const client = {state:document,connectionId:W,statuses:new Map([[P,{status:'running',run_id:R}]]),canResize:()=>true,transferConnection:()=>connection,
      transferHttp:vi.fn(async()=>({screen,layout:document.snapshot.workspaces[0]!.tabs[0]!.layout,zoomed_pane_id:null,terminal_ids:[P]})),managementHttp,refreshState:vi.fn(async()=>{document.snapshot.workspaces=[];})} as unknown as Client;
    const manager = new NativeManagement(client,()=>({workspaceId:W,tabId:T,paneId:P}));
    const preparation=await manager.prepare('workspace',W);
    expect(preparation.linkedUnavailable).toBe(true);
    await expect(manager.commit(preparation,true)).rejects.toMatchObject({code:'target_changed'});
    await manager.commit(preparation,false);
  });

  it('closes a background workspace from server runs without selecting or painting it', async () => {
    const document=domain(), other=structuredClone(document.snapshot.workspaces[0]!);
    other.id='55555555-5555-4555-8555-555555555555'; other.active_tab_id='66666666-6666-4666-8666-666666666666';
    const tab=other.tabs[0]!; tab.id=other.active_tab_id; tab.focused_pane_id='77777777-7777-4777-8777-777777777777';
    tab.panes[0]!.id=tab.focused_pane_id; tab.panes[0]!.content={kind:'app',binding:{id:'88888888-8888-4888-8888-888888888888',extension_key:'user:fixture'}}; tab.layout={kind:'pane',pane_id:tab.focused_pane_id};
    document.snapshot.workspaces.push(other);
    const connection={id:W,current:()=>true}, hash=Array(32).fill(5), selection={workspaceId:W,tabId:T,paneId:P};
    const observed={workspace_id:other.id,tab_id:tab.id,selected_pane_id:tab.focused_pane_id,layout_digest:hash,
      visible_runs:[{pane_id:tab.focused_pane_id,run_id:R}],input:{pane_id:tab.focused_pane_id,run_id:R},saved_focus:document.snapshot.focus};
    const transferHttp=vi.fn(async()=>({screen:observed,layout:tab.layout,zoomed_pane_id:null,terminal_ids:[tab.focused_pane_id]}));
    const managementHttp=vi.fn().mockResolvedValueOnce({op:'context',label:'',cwd:null,shell:null,tab_count:1,pane_count:1,last_workspace:false,digest:hash})
      .mockResolvedValueOnce({op:'linked_context',workspace_ids:[],digest:null}).mockResolvedValueOnce({op:'closed',was_focused:false,focus:document.snapshot.focus});
    const canResize=vi.fn(()=>false);
    const client={state:document,transferConnection:()=>connection,transferHttp,managementHttp,canResize,refreshState:vi.fn(async()=>{document.snapshot.workspaces=document.snapshot.workspaces.filter(w=>w.id!==other.id);})} as unknown as Client;
    const manager=new NativeManagement(client,()=>selection);
    const preparation=await manager.prepare('workspace',other.id);
    await manager.commit(preparation,false);
    expect(selection).toEqual({workspaceId:W,tabId:T,paneId:P});
    expect(canResize).not.toHaveBeenCalled();
    expect(transferHttp).not.toHaveBeenCalled();
    expect(managementHttp).toHaveBeenLastCalledWith('workspace',expect.objectContaining({workspace_id:other.id,action:{op:'close_confirmed',digest:hash}}),connection,expect.any(Function),true);
  });

  it('requires confirmed workspace disappearance and never infers success from an unknown receipt', async () => {
    const document=domain(), connection={id:W,current:()=>true}, hash=Array(32).fill(5);
    const managementHttp=vi.fn().mockResolvedValueOnce({op:'context',label:'',cwd:null,shell:null,tab_count:1,pane_count:1,last_workspace:true,digest:hash})
      .mockResolvedValueOnce({op:'linked_context',workspace_ids:[],digest:null})
      .mockResolvedValueOnce({op:'closed',was_focused:true,focus:null});
    const refreshState=vi.fn(async()=>{});
    const client={state:document,transferConnection:()=>connection,managementHttp,refreshState} as unknown as Client;
    const manager=new NativeManagement(client,()=>({workspaceId:W,tabId:T,paneId:P}));
    const prepared=await manager.prepare('workspace',W);
    await expect(manager.commit(prepared,false)).rejects.toMatchObject({code:'committed_state_unavailable'});
    expect(refreshState).toHaveBeenCalledTimes(1);
    managementHttp.mockResolvedValueOnce({op:'context',label:'',cwd:null,shell:null,tab_count:1,pane_count:1,last_workspace:true,digest:hash})
      .mockResolvedValueOnce({op:'linked_context',workspace_ids:[],digest:null}).mockRejectedValueOnce(new OperationError('outcome_unknown'));
    const unknown=await manager.prepare('workspace',W);
    await expect(manager.commit(unknown,false)).rejects.toMatchObject({code:'outcome_unknown'});
    expect(refreshState).toHaveBeenCalledTimes(1);
    await expect(manager.commit(unknown,false)).rejects.toMatchObject({code:'target_changed'});
  });

  it('uses a fresh running anchor for a background tab when its saved pane has stopped', async () => {
    const document=domain(), workspace=document.snapshot.workspaces[0]!, tab=structuredClone(workspace.tabs[0]!);
    tab.id='66666666-6666-4666-8666-666666666666'; tab.focused_pane_id='77777777-7777-4777-8777-777777777777';
    const live='88888888-8888-4888-8888-888888888888'; tab.panes[0]!.id=tab.focused_pane_id;
    tab.panes.push({...tab.panes[0]!,id:live});
    tab.layout={kind:'split',id:'99999999-9999-4999-8999-999999999999',direction:'right',ratio:0.5,first:{kind:'pane',pane_id:tab.focused_pane_id},second:{kind:'pane',pane_id:live}};
    workspace.tabs.push(tab);
    const connection={id:W,current:()=>true}, hash=Array(32).fill(5), selection={workspaceId:W,tabId:T,paneId:P};
    const transferHttp=vi.fn(async (_path:string, body:{selected_pane_id:string})=>({screen:{workspace_id:W,tab_id:tab.id,selected_pane_id:body.selected_pane_id,layout_digest:hash,
      visible_runs:[{pane_id:live,run_id:R}],input:body.selected_pane_id===live?{pane_id:live,run_id:R}:null,saved_focus:document.snapshot.focus},
      layout:tab.layout,zoomed_pane_id:null,terminal_ids:[tab.focused_pane_id,live]}));
    const managementHttp=vi.fn().mockResolvedValueOnce({op:'closed',was_focused:false,focus:document.snapshot.focus});
    const client={state:document,transferConnection:()=>connection,transferHttp,managementHttp,refreshState:vi.fn(async()=>{})} as unknown as Client;
    const manager=new NativeManagement(client,()=>selection);
    const preparation=await manager.prepare('tab',tab.id);
    expect(transferHttp).toHaveBeenCalledTimes(2);
    await manager.commit(preparation,false);
    expect(managementHttp).toHaveBeenCalledWith('tab',expect.objectContaining({focus:expect.objectContaining({tab_id:tab.id,pane_id:live,runs:[{pane_id:live,run_id:R}]})}),connection,expect.any(Function),true);
    expect(selection).toEqual({workspaceId:W,tabId:T,paneId:P});
  });

  it('rejects a logically hidden pane and stale selection without sending an operation', async () => {
    const document=domain(), tab=document.snapshot.workspaces[0]!.tabs[0]!;
    const hidden='77777777-7777-4777-8777-777777777777'; tab.panes.push({...tab.panes[0]!,id:hidden}); tab.zoomed_pane_id=P;
    const connection={id:W,current:()=>true}, managementHttp=vi.fn();
    const client={state:document,transferConnection:()=>connection,managementHttp} as unknown as Client;
    const manager=new NativeManagement(client,()=>({workspaceId:W,tabId:T,paneId:P}));
    await expect(manager.prepare('pane',hidden)).rejects.toMatchObject({code:'close_pane_unavailable'});
    expect(managementHttp).not.toHaveBeenCalled();
  });

  it('uses an observed run for a visible nonfocused pane without changing focus', async () => {
    const document=domain(), tab=document.snapshot.workspaces[0]!.tabs[0]!;
    const other='77777777-7777-4777-8777-777777777777', otherRun='88888888-8888-4888-8888-888888888888';
    tab.panes.push({...tab.panes[0]!,id:other});
    tab.layout={kind:'split',id:'99999999-9999-4999-8999-999999999999',direction:'right',ratio:0.5,first:{kind:'pane',pane_id:P},second:{kind:'pane',pane_id:other}};
    const hash=Array(32).fill(5), connection={id:W,current:()=>true}, runs=[{pane_id:P,run_id:R},{pane_id:other,run_id:otherRun}];
    const target={workspace_id:W,tab_id:T,pane_id:other};
    const screen={workspace_id:W,tab_id:T,selected_pane_id:other,layout_digest:hash,visible_runs:runs,input:runs[1],saved_focus:document.snapshot.focus};
    const before={source:target,destination:{workspace_id:W,tab_id:T,selected_pane_id:other,layout_digest:hash,runs},global_focus:document.snapshot.focus,workspace_count:1,observed_scope_ids:[W],observed_digest:hash};
    const after={source:target,destination:null,global_focus:document.snapshot.focus,workspace_count:1,observed_scope_ids:[W],observed_digest:hash};
    const managementHttp=vi.fn().mockResolvedValueOnce({op:'context',target,label:null,digest:hash,before,close:{impact:'pane',after}})
      .mockResolvedValueOnce({op:'closed',target,close:{impact:'pane',after}});
    const client={state:document,transferConnection:()=>connection,transferHttp:vi.fn(async()=>({screen,layout:tab.layout,zoomed_pane_id:null,terminal_ids:[P,other]})),managementHttp,refreshState:vi.fn(async()=>{})} as unknown as Client;
    const selected={workspaceId:W,tabId:T,paneId:P}, manager=new NativeManagement(client,()=>selected);
    const preparation=await manager.prepare('pane',other);await manager.commit(preparation,false);
    expect(managementHttp).toHaveBeenLastCalledWith('pane',expect.objectContaining({focus:expect.objectContaining({pane_id:other,runs})}),connection,expect.any(Function),true);
    expect(selected.paneId).toBe(P);
  });

  it('closes a stopped visible pane while another visible run is active', async () => {
    const document=domain(), tab=document.snapshot.workspaces[0]!.tabs[0]!;
    const stopped='77777777-7777-4777-8777-777777777777';
    tab.panes.push({...tab.panes[0]!,id:stopped});
    tab.layout={kind:'split',id:'99999999-9999-4999-8999-999999999999',direction:'right',ratio:0.5,first:{kind:'pane',pane_id:P},second:{kind:'pane',pane_id:stopped}};
    const hash=Array(32).fill(1), connection={id:W,current:()=>true}, runs=[{pane_id:P,run_id:R}];
    const target={workspace_id:W,tab_id:T,pane_id:stopped};
    const screen={workspace_id:W,tab_id:T,selected_pane_id:stopped,layout_digest:hash,visible_runs:runs,input:null,saved_focus:document.snapshot.focus};
    const before={source:target,destination:{workspace_id:W,tab_id:T,selected_pane_id:stopped,layout_digest:hash,runs},global_focus:document.snapshot.focus,workspace_count:1,observed_scope_ids:[W],observed_digest:hash};
    const after={source:target,destination:null,global_focus:document.snapshot.focus,workspace_count:1,observed_scope_ids:[W],observed_digest:hash};
    const managementHttp=vi.fn().mockResolvedValueOnce({op:'context',target,label:null,digest:hash,before,close:{impact:'pane',after}})
      .mockResolvedValueOnce({op:'closed',target,close:{impact:'pane',after}});
    const client={state:document,transferConnection:()=>connection,
      transferHttp:vi.fn(async()=>({screen,layout:tab.layout,zoomed_pane_id:null,terminal_ids:[P,stopped]})),managementHttp,refreshState:vi.fn(async()=>{})} as unknown as Client;
    const manager=new NativeManagement(client,()=>({workspaceId:W,tabId:T,paneId:P}));
    const preparation=await manager.prepare('pane',stopped);
    await manager.commit(preparation,false);
    expect(managementHttp).toHaveBeenLastCalledWith('pane',expect.objectContaining({focus:expect.objectContaining({pane_id:stopped,runs})}),connection,expect.any(Function),true);
  });

});

it('closes an app tab through one protected app operation and verifies the published document',async()=>{
 const document=domain(),tab=document.snapshot.workspaces[0]!.tabs[0]!;
 tab.app_perspective='app';tab.panes.push({id:'55555555-5555-4555-8555-555555555555',label:null,content:{kind:'app',binding:{id:'66666666-6666-4666-8666-666666666666',extension_key:'user:sample'}}});
 const connection={id:W,current:()=>true},managementHttp=vi.fn();
 const client={state:document,connectionId:W,transferConnection:()=>connection,managementHttp,refreshState:vi.fn(async()=>{document.snapshot.workspaces[0]!.tabs=[];})} as unknown as Client;
 const submit=vi.fn((_change:unknown,_current:()=>boolean)=>W),wait=vi.fn(async()=>{}),catalog={catalog:{source_revision:1}};
 const apps={requireCatalog:vi.fn(async()=>({source_revision:1})),catalog,submit,wait} as unknown as import('./native-apps').NativeApps;
 const manager=new NativeManagement(client,()=>({workspaceId:W,tabId:T,paneId:P}),()=>0,apps);
 const prepared=await manager.prepare('tab',T);await manager.commit(prepared,false);
 expect(submit).toHaveBeenCalledOnce();expect(submit.mock.calls[0]![0]).toEqual({kind:'close_tab',tab_id:T});expect(wait).toHaveBeenCalledWith(W,expect.any(Function));
 expect(managementHttp).not.toHaveBeenCalled();await expect(manager.commit(prepared,false)).rejects.toMatchObject({code:'target_changed'});
});
